use std::collections::HashMap;
use std::f64::consts::TAU;
use std::io::Cursor;
use std::path::Path;

use acadrust::entities::{BoundaryEdge, Dimension, EntityType};
use acadrust::tables::BlockRecord;
use acadrust::types::{Transform, Vector3};
use acadrust::{CadDocument, DxfReader};
use arc_cad::{
    Anchor, DEFAULT_PICK_LIMIT, DEFAULT_PICK_RADIUS_MM, Dim, Drawing, Hatch, Ink, Item, Lead,
    MAX_PICK_LIMIT, P2, Path2, PickOptions, PickReport, Sheet, Sign, Stroke, Tag, Words,
    pick_sheet,
};
use arc_syntax::Lines as _;
use clap::Args as Group;

use crate::Outcome;
use crate::folder::find;

const MAX_OUT_BYTES: usize = 2048;
const MAX_INSERT_DEPTH: usize = 6;
const TINY: f64 = 1e-6;

#[derive(Group)]
pub(super) struct Args {
    #[arg(help = "Path to a .arcl or .dxf file")]
    pub(super) file: String,
    #[arg(
        long,
        value_name = "X,Y",
        allow_hyphen_values = true,
        help = "Target coordinates in sheet mm, or [0..1] image coords with --norm"
    )]
    pub(super) at: String,
    #[arg(long, default_value_t = DEFAULT_PICK_RADIUS_MM, value_name = "MM", help = "Hit-test search radius in mm (default: 8.0)")]
    pub(super) radius: f64,
    #[arg(
        long,
        help = "Interpret --at as normalized [0..1] image coords (top-left origin)"
    )]
    pub(super) norm: bool,
    #[arg(long, default_value_t = DEFAULT_PICK_LIMIT, value_name = "N", help = "Maximum hits to return (default: 5, max: 16)")]
    pub(super) limit: usize,
    #[arg(
        long,
        help = "Return nearest hit(s) even when nothing falls inside --radius"
    )]
    pub(super) nearest: bool,
    #[arg(long, help = "Print compact JSON output (<= 2 KB)")]
    pub(super) json: bool,
}

fn parse_at(raw: &str) -> Result<(f64, f64), String> {
    let mut parts = raw.split(',');
    let (Some(xs), Some(ys), None) = (parts.next(), parts.next(), parts.next()) else {
        return Err(format!(
            "`{raw}` is not an X,Y pair\n    fix: pass --at 120,85 or --at 0.5,0.5 --norm\n"
        ));
    };
    let x: f64 = xs
        .trim()
        .parse()
        .map_err(|err| format!("invalid X `{}` in --at `{raw}`: {err}\n", xs.trim()))?;
    let y: f64 = ys
        .trim()
        .parse()
        .map_err(|err| format!("invalid Y `{}` in --at `{raw}`: {err}\n", ys.trim()))?;
    if !x.is_finite() || !y.is_finite() {
        return Err(format!("--at coordinates must be finite: `{raw}`\n"));
    }
    Ok((x, y))
}

fn plain_text(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next() {
                Some('P' | 'p') => out.push(' '),
                Some('S' | 'H' | 'C' | 'F' | 'f' | 'W' | 'Q' | 'T' | 'A') => {
                    for next in chars.by_ref() {
                        if next == ';' {
                            break;
                        }
                    }
                }
                Some(other) => out.push(other),
                None => {}
            },
            '{' | '}' => {}
            _ => out.push(c),
        }
    }
    out.trim().to_owned()
}

fn spot(go: &Transform, p: Vector3) -> P2 {
    let p = go.apply(p);
    P2::new(p.x, p.y)
}

fn flat(go: &Transform, x: f64, y: f64) -> P2 {
    spot(go, Vector3::new(x, y, 0.0))
}

fn expand(bounds: &mut Option<(P2, P2)>, p: P2) {
    if !p.x.is_finite() || !p.y.is_finite() {
        return;
    }
    *bounds = Some(match *bounds {
        Some((lo, hi)) => (
            P2::new(lo.x.min(p.x), lo.y.min(p.y)),
            P2::new(hi.x.max(p.x), hi.y.max(p.y)),
        ),
        None => (p, p),
    });
}

fn round_path(go: &Transform, center: P2, r: f64, from: f64, sweep: f64) -> Path2 {
    let place = |ang: f64| {
        let p = center.polar(r, ang);
        flat(go, p.x, p.y)
    };
    let (mid, start, one, two) = (
        flat(go, center.x, center.y),
        place(from),
        place(0.0),
        place(TAU / 4.0),
    );
    let turn = (one.x - mid.x).mul_add(two.y - mid.y, -((one.y - mid.y) * (two.x - mid.x)));
    Path2::Arc {
        center: mid,
        radius: mid.to(start),
        from: (start.y - mid.y).atan2(start.x - mid.x),
        sweep: if turn < 0.0 { -sweep } else { sweep },
    }
}

fn is_center_layer(layer: &str) -> bool {
    let lower = layer.to_ascii_lowercase();
    lower.contains("center") || lower.contains("centre") || lower.contains("axis")
}

fn sign_name(block_name: &str) -> &'static str {
    let u = block_name.to_ascii_uppercase();
    for name in [
        "ARC_PART",
        "ARC_TITLE",
        "ARC_TABLE",
        "ARC_FRAME",
        "ARC_DATUM",
        "ARC_FINISH",
        "ARC_WELD",
    ] {
        if u.starts_with(name) {
            return name;
        }
    }
    "DXF_INSERT"
}

fn collect_dim(
    dim: &Dimension,
    layer: &str,
    go: &Transform,
    sheet: &mut Sheet,
    bounds: &mut Option<(P2, P2)>,
) {
    let base = dim.base();
    let (a, b, value, prefix) = match dim {
        Dimension::Linear(d) => (
            spot(go, d.first_point),
            spot(go, d.second_point),
            d.measurement(),
            "",
        ),
        Dimension::Aligned(d) => (
            spot(go, d.first_point),
            spot(go, d.second_point),
            d.measurement(),
            "",
        ),
        Dimension::Radius(d) => (
            spot(go, d.angle_vertex),
            spot(go, d.definition_point),
            d.measurement(),
            "R",
        ),
        Dimension::Diameter(d) => (
            spot(go, d.angle_vertex),
            spot(go, d.definition_point),
            d.measurement(),
            "\u{2300}",
        ),
        Dimension::Angular2Ln(d) => (
            spot(go, d.second_point),
            spot(go, d.definition_point),
            d.measurement_degrees(),
            "",
        ),
        Dimension::Angular3Pt(d) => (
            spot(go, d.first_point),
            spot(go, d.second_point),
            d.measurement_degrees(),
            "",
        ),
        Dimension::Arc(d) => (
            spot(go, d.first_extension_point),
            spot(go, d.second_extension_point),
            d.measurement(),
            "\u{2312}",
        ),
        _ => return,
    };
    let line = spot(go, base.text_middle_point);
    for p in [a, b, line] {
        expand(bounds, p);
    }
    let shown = format!("{value:.2}");
    let shown = shown.trim_end_matches('0').trim_end_matches('.');
    let label = match base.text_override() {
        None | Some("") => format!("{prefix}{shown}"),
        Some(raw) => plain_text(&raw.replace("<>", shown)),
    };
    sheet.items.push(Item::Dim(Dim {
        a,
        b,
        line,
        turn: (b.y - a.y).atan2(b.x - a.x),
        label,
        value,
        bare: false,
        slide: 0.0,
        spot: None,
        layer: Some(layer.to_owned()),
    }));
}

fn collect_hatch(
    hatch: &acadrust::entities::Hatch,
    go: &Transform,
    sheet: &mut Sheet,
    bounds: &mut Option<(P2, P2)>,
) {
    let mut loops = Vec::new();
    for path in &hatch.paths {
        let mut ring: Vec<(P2, f64)> = Vec::new();
        for edge in &path.edges {
            match edge {
                BoundaryEdge::Line(l) => {
                    let (a, b) = (flat(go, l.start.x, l.start.y), flat(go, l.end.x, l.end.y));
                    expand(bounds, a);
                    expand(bounds, b);
                    if ring.last().is_none_or(|(prev, _)| prev.to(a) > TINY) {
                        ring.push((a, 0.0));
                    }
                    ring.push((b, 0.0));
                }
                BoundaryEdge::Polyline(poly) => {
                    for v in &poly.vertices {
                        let p = flat(go, v.x, v.y);
                        expand(bounds, p);
                        ring.push((p, v.z));
                    }
                }
                BoundaryEdge::CircularArc(bow) => {
                    let sweep = (bow.end_angle - bow.start_angle).rem_euclid(TAU);
                    let sweep = if sweep < TINY { TAU } else { sweep };
                    let sweep = if bow.counter_clockwise { sweep } else { -sweep };
                    for step in 0..8_u32 {
                        let ang = sweep.mul_add(f64::from(step) / 8.0, bow.start_angle);
                        let p = flat(
                            go,
                            bow.radius.mul_add(ang.cos(), bow.center.x),
                            bow.radius.mul_add(ang.sin(), bow.center.y),
                        );
                        expand(bounds, p);
                        ring.push((p, 0.0));
                    }
                }
                _ => {}
            }
        }
        if ring.len() >= 3 {
            loops.push(ring);
        }
    }
    if !loops.is_empty() {
        sheet.items.push(Item::Hatch(Hatch {
            loops,
            turn: 0.785,
            gap: 2.5,
            cross: false,
            phase: 0.0,
            origin: P2::new(0.0, 0.0),
        }));
    }
}

struct DxfLoader<'d> {
    doc: &'d CadDocument,
    blocks: HashMap<String, &'d BlockRecord>,
    sheet: Sheet,
    bounds: Option<(P2, P2)>,
}

impl<'d> DxfLoader<'d> {
    fn new(doc: &'d CadDocument) -> Self {
        let blocks = doc
            .block_records
            .iter()
            .map(|b| (b.name.to_ascii_lowercase(), b))
            .collect();
        Self {
            doc,
            blocks,
            sheet: Sheet::blank(1.0),
            bounds: None,
        }
    }

    fn push_path(&mut self, layer: &str, handle: String, path: Path2) {
        for step in 0..=4_u32 {
            expand(&mut self.bounds, path.at(f64::from(step) / 4.0));
        }
        let is_axis = is_center_layer(layer);
        self.sheet.parts.push(Drawing {
            part: handle,
            paths: if is_axis {
                Vec::new()
            } else {
                vec![path.clone()]
            },
            axes: if is_axis { vec![path] } else { Vec::new() },
            faces: Vec::new(),
            layer: Some(layer.to_owned()),
        });
    }

    fn push_bend(&mut self, layer: &str, handle: String, pts: Vec<(P2, f64)>) {
        if pts.len() >= 2 {
            self.push_path(layer, handle, Path2::Bend(pts));
        }
    }

    fn push_words(&mut self, raw: &str, at: P2, height: f64, turn: f64) {
        let text = plain_text(raw);
        if !text.is_empty() {
            expand(&mut self.bounds, at);
            self.sheet.items.push(Item::Words(Words {
                at,
                text,
                height: height.max(1.0),
                turn,
                anchor: Anchor::Left,
                ink: Ink::Text,
            }));
        }
    }

    fn visit(&mut self, entity: &EntityType, go: &Transform, depth: usize) {
        if entity.common().invisible {
            return;
        }
        let layer = entity.common().layer.clone();
        let handle = format!("#{:X}", entity.common().handle.value());
        match entity {
            EntityType::Line(l) => {
                let (a, b) = (spot(go, l.start), spot(go, l.end));
                if a.to(b) > TINY {
                    self.push_path(&layer, handle, Path2::Line(a, b));
                }
            }
            EntityType::Circle(c) => {
                let path = round_path(go, P2::new(c.center.x, c.center.y), c.radius, 0.0, TAU);
                self.push_path(&layer, handle, path);
            }
            EntityType::Arc(a) => {
                let sweep = (a.end_angle - a.start_angle).rem_euclid(TAU);
                let sweep = if sweep < TINY { TAU } else { sweep };
                let path = round_path(
                    go,
                    P2::new(a.center.x, a.center.y),
                    a.radius,
                    a.start_angle,
                    sweep,
                );
                self.push_path(&layer, handle, path);
            }
            EntityType::Ellipse(e) => {
                let (center, tip) = (spot(go, e.center), spot(go, e.center + e.major_axis));
                let sweep = (e.end_parameter - e.start_parameter).rem_euclid(TAU);
                self.push_path(
                    &layer,
                    handle,
                    Path2::Ellipse {
                        center,
                        major: P2::new(tip.x - center.x, tip.y - center.y),
                        ratio: e.minor_axis_ratio,
                        from: e.start_parameter,
                        sweep: if sweep < TINY { TAU } else { sweep },
                    },
                );
            }
            EntityType::LwPolyline(poly) => {
                let mut pts: Vec<(P2, f64)> = poly
                    .vertices
                    .iter()
                    .map(|v| (flat(go, v.location.x, v.location.y), v.bulge))
                    .collect();
                if poly.is_closed
                    && let Some(first) = pts.first().copied()
                {
                    pts.push(first);
                }
                self.push_bend(&layer, handle, pts);
            }
            EntityType::Polyline2D(poly) => {
                let mut pts: Vec<(P2, f64)> = poly
                    .vertices
                    .iter()
                    .map(|v| (flat(go, v.location.x, v.location.y), v.bulge))
                    .collect();
                if poly.is_closed()
                    && let Some(first) = pts.first().copied()
                {
                    pts.push(first);
                }
                self.push_bend(&layer, handle, pts);
            }
            EntityType::Text(t) => {
                let at = spot(go, t.alignment_point.unwrap_or(t.insertion_point));
                self.push_words(&t.value, at, t.height, t.rotation);
            }
            EntityType::MText(t) => {
                let at = spot(go, t.insertion_point);
                self.push_words(&t.value, at, t.height, t.rotation);
            }
            EntityType::Dimension(d) => {
                collect_dim(d, &layer, go, &mut self.sheet, &mut self.bounds)
            }
            EntityType::Hatch(h) => collect_hatch(h, go, &mut self.sheet, &mut self.bounds),
            EntityType::Leader(l) => {
                let pts: Vec<P2> = l.vertices.iter().map(|p| spot(go, *p)).collect();
                for &p in &pts {
                    expand(&mut self.bounds, p);
                }
                if pts.len() >= 2 {
                    self.sheet.items.push(Item::Lead(Lead {
                        points: pts,
                        dot: false,
                        arrow: 2.5,
                    }));
                }
            }
            EntityType::Insert(ins) => {
                let name = sign_name(&ins.block_name);
                let at = spot(go, ins.insert_point);
                expand(&mut self.bounds, at);
                if matches!(name, "ARC_PART" | "ARC_TITLE" | "ARC_TABLE") {
                    let tags = ins
                        .attributes
                        .iter()
                        .filter_map(|attr| {
                            let text = plain_text(&attr.value);
                            (!text.is_empty()).then(|| Tag {
                                name: "ATTR",
                                words: Words {
                                    at: P2::new(0.0, 0.0),
                                    text,
                                    height: attr.height.max(1.0),
                                    turn: 0.0,
                                    anchor: Anchor::Middle,
                                    ink: Ink::Text,
                                },
                            })
                        })
                        .collect();
                    self.sheet.items.push(Item::Sign(Box::new(Sign {
                        name,
                        at,
                        turn: ins.rotation,
                        parts: vec![Item::Stroke(Stroke {
                            ink: Ink::Dim,
                            path: Path2::Arc {
                                center: P2::new(0.0, 0.0),
                                radius: 4.5,
                                from: 0.0,
                                sweep: TAU,
                            },
                        })],
                        tags,
                        leads: Vec::new(),
                        code: Some(handle),
                        grid: None,
                        layer: Some(layer),
                    })));
                    return;
                }
                if depth >= MAX_INSERT_DEPTH {
                    return;
                }
                let Some(block) = self
                    .blocks
                    .get(&ins.block_name.to_ascii_lowercase())
                    .copied()
                else {
                    return;
                };
                let base = match self.doc.get_entity(block.block_entity_handle) {
                    Some(EntityType::Block(head)) => head.base_point,
                    _ => block.base_point,
                };
                let inner = Transform::from_translation(Vector3::new(-base.x, -base.y, -base.z))
                    .then(&ins.get_transform())
                    .then(go);
                for child_handle in block.entity_handles.clone() {
                    if let Some(child) = self.doc.get_entity(child_handle) {
                        self.visit(child, &inner, depth + 1);
                    }
                }
            }
            _ => {}
        }
    }
}

fn sheet_from_dxf(path: &Path) -> Result<Sheet, String> {
    let bytes = std::fs::read(path).map_err(|err| format!("{}: {err}\n", path.display()))?;
    let doc = DxfReader::from_reader(Cursor::new(bytes))
        .and_then(DxfReader::read)
        .map_err(|err| format!("{}: cannot read DXF: {err}\n", path.display()))?;
    let model = doc
        .block_records
        .iter()
        .find(|b| b.name.eq_ignore_ascii_case("*model_space"))
        .map(|b| b.handle);
    let mut loader = DxfLoader::new(&doc);
    let id = Transform::identity();
    for entity in doc.entities() {
        if model.is_some_and(|h| entity.common().owner_handle != h) {
            continue;
        }
        loader.visit(entity, &id, 0);
    }
    let ext = doc.header.model_space_extents_max;
    let max_x = loader.bounds.map_or(ext.x, |(_, hi)| hi.x).max(ext.x);
    let max_y = loader.bounds.map_or(ext.y, |(_, hi)| hi.y).max(ext.y);
    "dxf".clone_into(&mut loader.sheet.name);
    loader.sheet.width = if max_x.is_finite() && max_x > 1.0 {
        max_x
    } else {
        420.0
    };
    loader.sheet.height = if max_y.is_finite() && max_y > 1.0 {
        max_y
    } else {
        297.0
    };
    Ok(loader.sheet)
}

fn format_json_capped(mut report: PickReport) -> Result<String, String> {
    let mut out = serde_json::to_string(&report).map_err(|err| format!("{err}\n"))?;
    while out.len() + 1 > MAX_OUT_BYTES && !report.hits.is_empty() {
        report.hits.pop();
        out = serde_json::to_string(&report).map_err(|err| format!("{err}\n"))?;
    }
    out.push('\n');
    if out.len() > MAX_OUT_BYTES {
        out.truncate(MAX_OUT_BYTES);
    }
    Ok(out)
}

fn format_text_capped(report: &PickReport) -> String {
    let mut out = String::new();
    out.line(format_args!(
        "pick ({:.1}, {:.1}) mm r={:.1} mm | {}/{} hit(s)",
        report.at_mm[0],
        report.at_mm[1],
        report.radius_mm,
        report.hits.len(),
        report.total_in_radius
    ));
    for hit in &report.hits {
        let part = if hit.part.is_empty() {
            "-"
        } else {
            hit.part.as_str()
        };
        let label = if hit.label.is_empty() {
            "-"
        } else {
            hit.label.as_str()
        };
        let line = format!(
            "  {} | part={} | view={} | layer={} | d={:.2} mm | bbox=[{:.1},{:.1},{:.1},{:.1}] | {}\n",
            hit.kind.as_str(),
            part,
            hit.view,
            hit.layer,
            hit.distance_mm,
            hit.bbox_mm[0],
            hit.bbox_mm[1],
            hit.bbox_mm[2],
            hit.bbox_mm[3],
            label
        );
        if out.len() + line.len() > MAX_OUT_BYTES {
            break;
        }
        out.push_str(&line);
    }
    if report.hits.is_empty() {
        out.line(format_args!(
            "next: nothing is that near. The point is sheet mm from the lower left of the paper; a place printed by `arc verify` is in a view, so read it with `arc read FILE view1@X,Y`, or add `--nearest`"
        ));
    }
    out
}

pub(super) fn run(args: Args) -> Outcome {
    let (x, y) = parse_at(&args.at)?;
    if !args.radius.is_finite() || args.radius < 0.0 {
        return Err(format!(
            "--radius must be a finite non-negative number, got {}\n",
            args.radius
        ));
    }
    let path = Path::new(&args.file);
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    let sheet = match ext.as_str() {
        "arcl" => {
            let (design, bodies) = find::build(&args.file, None)?;
            crate::folder::cache::laid::compose(&design, &bodies)
                .0
                .clone()
        }
        "dxf" => sheet_from_dxf(path)?,
        _ => {
            return Err(format!(
                "`{}` is not a .arcl or .dxf file\n    fix: pass a .arcl design or .dxf drawing to `arc pick`\n",
                args.file
            ));
        }
    };
    let opts = PickOptions {
        radius_mm: args.radius,
        limit: args.limit.clamp(1, MAX_PICK_LIMIT),
        norm: args.norm,
        nearest: args.nearest,
    };
    let report = pick_sheet(&sheet, x, y, opts);
    let text = if args.json {
        format_json_capped(report)?
    } else {
        format_text_capped(&report)
    };
    Ok((text, true))
}
