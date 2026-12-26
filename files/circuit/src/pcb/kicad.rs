use super::sexpr::{Sexpr, parse_sexpr};
use super::{
    PcbEdge, PcbError, PcbKeepout, PcbMountHole, PcbPort, PcbSide, PcbSpec, PcbThermalZone,
    compute_tallest,
};

const DEF_THICK: f64 = 1.6;
const DEF_HEIGHT: f64 = 2.5;
const EDGE_BAND_MM: f64 = 6.0;

#[derive(Clone, Copy)]
struct Bounds2 {
    range: Option<[f64; 4]>,
}

impl Bounds2 {
    const EMPTY: Self = Self { range: None };

    fn add(&mut self, x: f64, y: f64) {
        if !x.is_finite() || !y.is_finite() {
            return;
        }
        self.range = Some(match self.range {
            Some([x0, y0, x1, y1]) => [x0.min(x), y0.min(y), x1.max(x), y1.max(y)],
            None => [x, y, x, y],
        });
    }
}

#[derive(Clone, Copy)]
struct Pose2 {
    x: f64,
    y: f64,
    sin: f64,
    cos: f64,
}

impl Pose2 {
    const ID: Self = Self {
        x: 0.0,
        y: 0.0,
        sin: 0.0,
        cos: 1.0,
    };

    fn from_node(node: &Sexpr) -> Self {
        let Some(at) = node.child("at") else {
            return Self::ID;
        };
        let x = at
            .get(1)
            .and_then(Sexpr::as_atom)
            .and_then(|s| s.parse::<f64>().ok())
            .unwrap_or(0.0);
        let y = at
            .get(2)
            .and_then(Sexpr::as_atom)
            .and_then(|s| s.parse::<f64>().ok())
            .unwrap_or(0.0);
        let deg = at
            .get(3)
            .and_then(Sexpr::as_atom)
            .and_then(|s| s.parse::<f64>().ok())
            .unwrap_or(0.0);
        let (sin, cos) = deg.to_radians().sin_cos();
        Self { x, y, sin, cos }
    }

    fn apply(self, lx: f64, ly: f64) -> (f64, f64) {
        (
            self.x + lx * self.cos - ly * self.sin,
            self.y + lx * self.sin + ly * self.cos,
        )
    }
}

fn layer_of(node: &Sexpr) -> Option<&str> {
    node.child("layer")?.get(1)?.as_atom()
}

fn point_of(node: &Sexpr, key: &str, pose: Pose2) -> Option<(f64, f64)> {
    let items = node.child(key)?;
    let x = items.get(1)?.as_atom()?.parse::<f64>().ok()?;
    let y = items.get(2)?.as_atom()?.parse::<f64>().ok()?;
    Some(pose.apply(x, y))
}

fn include_graphic(bounds: &mut Bounds2, node: &Sexpr, pose: Pose2) {
    let Some(tag) = node.tag() else {
        return;
    };
    match tag {
        "gr_circle" | "fp_circle" => {
            if let (Some((cx, cy)), Some((ex, ey))) =
                (point_of(node, "center", pose), point_of(node, "end", pose))
            {
                let r = (ex - cx).hypot(ey - cy);
                if r.is_finite() {
                    bounds.add(cx - r, cy - r);
                    bounds.add(cx + r, cy + r);
                }
            }
        }
        "gr_poly" | "fp_poly" => {
            if let Some(pts) = node.child("pts") {
                for pt in pts.iter().skip(1) {
                    if pt.tag() == Some("xy")
                        && let (Some(x), Some(y)) = (pt.f64_at(1), pt.f64_at(2))
                    {
                        let (wx, wy) = pose.apply(x, y);
                        bounds.add(wx, wy);
                    }
                }
            }
        }
        _ => {
            for key in ["start", "mid", "end"] {
                if let Some((x, y)) = point_of(node, key, pose) {
                    bounds.add(x, y);
                }
            }
        }
    }
}

fn parse_pad_hole(pad: &Sexpr, parent: Pose2, label: Option<String>) -> Option<PcbMountHole> {
    let items = pad.as_list()?;
    let pad_type = items.get(2)?.as_atom()?;
    if !matches!(pad_type, "np_thru_hole" | "thru_hole") {
        return None;
    }
    let drill_node = pad.child("drill")?;
    let drill_mm = if drill_node.get(1).and_then(Sexpr::as_atom) == Some("oval") {
        let a = drill_node.get(2)?.as_atom()?.parse::<f64>().ok()?;
        let b = drill_node
            .get(3)
            .and_then(Sexpr::as_atom)
            .and_then(|s| s.parse::<f64>().ok())
            .unwrap_or(a);
        a.max(b)
    } else {
        drill_node
            .get(1)
            .and_then(Sexpr::as_atom)
            .and_then(|s| s.parse::<f64>().ok())?
    };
    if !drill_mm.is_finite() || drill_mm <= 0.0 {
        return None;
    }
    let pad_mm = pad.child("size").and_then(|sz| {
        let a = sz.get(1)?.as_atom()?.parse::<f64>().ok()?;
        let b = sz
            .get(2)
            .and_then(Sexpr::as_atom)
            .and_then(|s| s.parse::<f64>().ok())
            .unwrap_or(a);
        Some(a.max(b))
    });
    let lp = Pose2::from_node(pad);
    let (x_mm, y_mm) = parent.apply(lp.x, lp.y);
    Some(PcbMountHole {
        x_mm,
        y_mm,
        drill_mm,
        pad_mm,
        label,
    })
}

fn detect_port_kind(
    fp_name: &str,
    reference: &str,
    value: &str,
    prop_kind: Option<&str>,
) -> Option<(String, f64)> {
    if let Some(kind) = prop_kind {
        let k = kind.to_ascii_lowercase();
        let h = match k.as_str() {
            "usb_c" | "usbc" => 3.5,
            "rj45" | "ethernet" => 13.5,
            "hdmi" => 6.0,
            "header" | "pin_header" => 8.5,
            "barrel_jack" | "dc_jack" => 11.0,
            "sd_card" => 3.0,
            _ => 5.0,
        };
        return Some((k, h));
    }
    let combined = format!("{fp_name} {reference} {value}").to_ascii_lowercase();
    if combined.contains("usb_c") || combined.contains("usbc") || combined.contains("usb-c") {
        return Some(("usb_c".to_owned(), 3.5));
    }
    if combined.contains("usb") {
        return Some(("usb".to_owned(), 4.5));
    }
    if combined.contains("rj45") || combined.contains("ethernet") {
        return Some(("rj45".to_owned(), 13.5));
    }
    if combined.contains("hdmi") {
        return Some(("hdmi".to_owned(), 6.0));
    }
    if combined.contains("pinheader") || combined.contains("header") {
        return Some(("header".to_owned(), 8.5));
    }
    if combined.contains("barrel")
        || combined.contains("dc_jack")
        || combined.contains("power_jack")
    {
        return Some(("barrel_jack".to_owned(), 11.0));
    }
    if combined.contains("sd_card") || combined.contains("microsd") {
        return Some(("sd_card".to_owned(), 3.0));
    }
    if combined.contains("conn_") || combined.contains("connector") {
        return Some(("connector".to_owned(), 6.0));
    }
    None
}

fn nearest_edge(cx: f64, cy: f64, [bx0, by0, bx1, by1]: [f64; 4]) -> Option<(PcbEdge, f64)> {
    let d_west = (cx - bx0).abs();
    let d_east = (bx1 - cx).abs();
    let d_south = (cy - by0).abs();
    let d_north = (by1 - cy).abs();
    let best = [
        (PcbEdge::West, d_west, cy - by0),
        (PcbEdge::East, d_east, cy - by0),
        (PcbEdge::South, d_south, cx - bx0),
        (PcbEdge::North, d_north, cx - bx0),
    ]
    .into_iter()
    .min_by(|a, b| a.1.total_cmp(&b.1))?;
    (best.1 <= EDGE_BAND_MM).then_some((best.0, best.2))
}

struct FootprintInfo {
    name: String,
    reference: String,
    value: String,
    port_kind_prop: Option<String>,
    height_mm: Option<f64>,
    power_w: Option<f64>,
    max_temp_c: Option<f64>,
    side: PcbSide,
    bounds: Option<[f64; 4]>,
    center: (f64, f64),
    is_mount_fp: bool,
}

fn read_footprint(fp: &Sexpr, idx: usize, holes: &mut Vec<PcbMountHole>) -> FootprintInfo {
    let items = fp.as_list().unwrap_or(&[]);
    let fp_name = items
        .get(1)
        .and_then(Sexpr::as_atom)
        .unwrap_or("")
        .to_owned();
    let is_mount_fp = fp_name.to_ascii_lowercase().contains("mountinghole")
        || fp_name.to_ascii_lowercase().contains("mount");
    let pose = Pose2::from_node(fp);
    let side = if layer_of(fp).is_some_and(|l| l.starts_with("B.")) {
        PcbSide::Bottom
    } else {
        PcbSide::Top
    };

    let mut reference = String::new();
    let mut value = String::new();
    let mut port_kind_prop = None;
    let mut height_mm = None;
    let mut power_w = None;
    let mut max_temp_c = None;
    let mut crtyd = Bounds2::EMPTY;
    let mut fallback = Bounds2::EMPTY;

    for child in items.iter().skip(2) {
        let Some(tag) = child.tag() else {
            continue;
        };
        match tag {
            "property" | "fp_text" => {
                let k = child
                    .as_list()
                    .and_then(|v| v.get(1))
                    .and_then(Sexpr::as_atom)
                    .unwrap_or("");
                let v = child
                    .as_list()
                    .and_then(|v| v.get(2))
                    .and_then(Sexpr::as_atom)
                    .unwrap_or("");
                match k.to_ascii_lowercase().as_str() {
                    "reference" if reference.is_empty() => v.clone_into(&mut reference),
                    "value" if value.is_empty() => v.clone_into(&mut value),
                    "height_mm" | "height" => {
                        height_mm = v.parse::<f64>().ok().filter(|n| n.is_finite() && *n > 0.0);
                    }
                    "port_kind" | "port" => port_kind_prop = Some(v.to_owned()),
                    "power_w" | "thermal_w" => {
                        power_w = v.parse::<f64>().ok().filter(|n| n.is_finite() && *n > 0.0);
                    }
                    "max_temp_c" => {
                        max_temp_c = v.parse::<f64>().ok().filter(|n| n.is_finite() && *n > 0.0);
                    }
                    _ => {}
                }
            }
            "height_mm" | "height" => {
                height_mm = child.f64_at(1).filter(|n| *n > 0.0);
            }
            "pad" => {
                let lbl = if reference.is_empty() {
                    Some(fp_name.clone())
                } else {
                    Some(reference.clone())
                };
                if let Some(h) = parse_pad_hole(child, pose, lbl)
                    && (is_mount_fp || h.drill_mm >= 2.0)
                {
                    holes.push(h);
                }
                let lp = Pose2::from_node(child);
                let (wx, wy) = pose.apply(lp.x, lp.y);
                fallback.add(wx, wy);
            }
            "fp_rect" | "fp_line" | "fp_arc" | "fp_circle" | "fp_poly" => {
                let is_cy = layer_of(child).is_some_and(|l| l.ends_with("CrtYd"));
                include_graphic(if is_cy { &mut crtyd } else { &mut fallback }, child, pose);
            }
            _ => {}
        }
    }

    let bounds = crtyd.range.or(fallback.range);
    let name = if !reference.is_empty() {
        reference.clone()
    } else if !fp_name.is_empty() {
        fp_name
    } else {
        format!("u_{idx}")
    };
    FootprintInfo {
        name,
        reference,
        value,
        port_kind_prop,
        height_mm,
        power_w,
        max_temp_c,
        side,
        bounds,
        center: (pose.x, pose.y),
        is_mount_fp,
    }
}

fn classify_footprint(
    info: FootprintInfo,
    board_box: [f64; 4],
    ports: &mut Vec<PcbPort>,
    keepouts: &mut Vec<PcbKeepout>,
    thermal_zones: &mut Vec<PcbThermalZone>,
) {
    let [bx0, by0, _, _] = board_box;
    let [x0, y0, x1, y1] = info.bounds.unwrap_or([
        info.center.0 - 2.0,
        info.center.1 - 2.0,
        info.center.0 + 2.0,
        info.center.1 + 2.0,
    ]);
    let w = (x1 - x0).max(1.0);
    let h = (y1 - y0).max(1.0);
    let cx = 0.5 * (x0 + x1);
    let cy = 0.5 * (y0 + y1);

    let detected_port = detect_port_kind(
        &info.name,
        &info.reference,
        &info.value,
        info.port_kind_prop.as_deref(),
    );
    let comp_h = info
        .height_mm
        .or_else(|| detected_port.as_ref().map(|(_, ph)| *ph))
        .unwrap_or(DEF_HEIGHT);

    if let Some((kind, default_h)) = detected_port
        && let Some((edge, offset_mm)) = nearest_edge(cx, cy, board_box)
    {
        let span_mm = match edge {
            PcbEdge::North | PcbEdge::South => w,
            PcbEdge::East | PcbEdge::West => h,
        };
        ports.push(PcbPort {
            name: info.name.clone(),
            kind,
            edge,
            offset_mm,
            width_mm: span_mm,
            height_mm: info.height_mm.unwrap_or(default_h),
            z_offset_mm: 0.0,
        });
    }

    if let Some(power_w) = info.power_w {
        thermal_zones.push(PcbThermalZone {
            name: info.name.clone(),
            x_mm: cx - bx0,
            y_mm: cy - by0,
            width_mm: w,
            height_mm: h,
            power_w,
            max_temp_c: info.max_temp_c.unwrap_or(85.0),
        });
    }

    if !info.is_mount_fp {
        keepouts.push(PcbKeepout {
            name: info.name,
            x_mm: cx - bx0,
            y_mm: cy - by0,
            width_mm: w,
            height_mm: h,
            z_height_mm: comp_h,
            side: info.side,
        });
    }
}

pub fn parse_kicad_pcb(src: &str, name_hint: &str) -> Result<PcbSpec, PcbError> {
    let root = parse_sexpr(src)?;
    if root.tag() != Some("kicad_pcb") {
        return Err(PcbError::Parse(format!(
            "expected kicad_pcb root, got {:?}",
            root.tag()
        )));
    }
    let thickness_mm = root
        .child("general")
        .and_then(|g| {
            g.iter()
                .skip(1)
                .find(|c| c.tag() == Some("thickness"))
                .and_then(|t| t.f64_at(1))
        })
        .filter(|&v| v > 0.0)
        .unwrap_or(DEF_THICK);

    let items = root.as_list().unwrap_or(&[]);
    let mut outline = Bounds2::EMPTY;
    let mut mounting_holes = Vec::new();
    let mut fp_infos = Vec::new();
    let mut fp_idx = 0usize;

    for item in items.iter().skip(1) {
        let Some(tag) = item.tag() else {
            continue;
        };
        match tag {
            "gr_rect" | "gr_line" | "gr_arc" | "gr_circle" | "gr_poly"
                if layer_of(item) == Some("Edge.Cuts") =>
            {
                include_graphic(&mut outline, item, Pose2::ID);
            }
            "pad" => {
                if let Some(h) = parse_pad_hole(item, Pose2::ID, None) {
                    mounting_holes.push(h);
                }
            }
            "footprint" | "module" => {
                fp_infos.push(read_footprint(item, fp_idx, &mut mounting_holes));
                fp_idx += 1;
            }
            _ => {}
        }
    }

    let board_box = outline
        .range
        .ok_or_else(|| PcbError::Parse("missing Edge.Cuts board outline".to_owned()))?;
    let [bx0, by0, bx1, by1] = board_box;
    let width_mm = bx1 - bx0;
    let height_mm = by1 - by0;
    if width_mm <= 0.0 || height_mm <= 0.0 {
        return Err(PcbError::Parse("degenerate board outline".to_owned()));
    }

    let mut ports = Vec::new();
    let mut keepouts = Vec::new();
    let mut thermal_zones = Vec::new();
    for info in fp_infos {
        classify_footprint(
            info,
            board_box,
            &mut ports,
            &mut keepouts,
            &mut thermal_zones,
        );
    }

    let tallest_component_mm = compute_tallest(&keepouts, &ports);
    Ok(PcbSpec {
        name: name_hint.to_owned(),
        width_mm,
        height_mm,
        thickness_mm,
        origin_mm: [bx0, by0],
        mounting_holes,
        ports,
        keepouts,
        thermal_zones,
        tallest_component_mm,
    })
}
