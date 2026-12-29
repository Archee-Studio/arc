mod bevel;

use crate::lower::{Node, Quantity, Value};
use arc_kernel::solid::{Body, Leaf, Shape, V3};

pub use self::bevel::BevelToothHint;
pub(super) use self::bevel::extract_bevel_teeth;
use super::own_text;

pub(super) const EPS: f64 = 1e-6;
pub(super) const MIN_TEETH: u32 = 4;
const MAX_TEETH: u32 = 1000;

#[derive(Debug, Clone, PartialEq)]
pub struct GearToothHint {
    pub module_mm: f64,
    pub teeth: u32,
    pub helix_deg: f64,
    pub left_hand: bool,
    pub is_worm: bool,
    pub is_worm_wheel: bool,
    pub pitch_d_mm: Option<f64>,
    pub tip_d_mm: Option<f64>,
    pub root_d_mm: Option<f64>,
    pub bore_d_mm: f64,
    pub face_width_mm: f64,
    pub axis_origin: [f64; 3],
    pub axis_dir: [f64; 3],
    pub axis_x: [f64; 3],
}

#[derive(Debug, Clone, Copy)]
pub(super) struct TurnSpan {
    pub(super) origin: V3,
    pub(super) dir: V3,
    pub(super) x: V3,
    lo_x: f64,
    hi_x: f64,
    inner_r: f64,
    pub(super) outer_r: f64,
}

impl TurnSpan {
    fn from_leaf(leaf: &Leaf) -> Option<Self> {
        let Shape::Turn { outline, .. } = &leaf.shape else {
            return None;
        };
        let (low, high) = outline.bounds();
        let face_w = high.0 - low.0;
        if !face_w.is_finite() || face_w <= EPS || !high.1.is_finite() || high.1 <= EPS {
            return None;
        }
        let dir = leaf.pose.x.unit();
        let x = leaf.pose.y.unit();
        let origin = leaf.pose.at + dir * low.0;
        Some(Self {
            origin,
            dir,
            x,
            lo_x: low.0,
            hi_x: high.0,
            inner_r: low.1.max(0.0),
            outer_r: high.1,
        })
    }

    pub(super) fn width(self) -> f64 {
        self.hi_x - self.lo_x
    }
}

pub(super) fn node_for_path<'a>(root: &'a Node, path: &str) -> Option<&'a Node> {
    let tail = path.strip_prefix(root.path.as_str())?;
    if !tail.is_empty() && !tail.starts_with(['.', '#']) {
        return None;
    }
    let rest = tail.split('#').next()?;
    let mut node = root;
    for segment in rest.split('.').filter(|segment| !segment.is_empty()) {
        node = node.find(segment)?;
    }
    Some(node)
}

pub(super) fn positive_length_mm(value: &Value) -> Option<f64> {
    let q = value.number()?;
    let length_dims = Quantity::length(0.0).dims;
    (q.dims == length_dims && q.base.is_finite() && q.base > 0.0).then_some(q.base)
}

pub(super) fn plain_number(value: &Value) -> Option<f64> {
    let q = value.number()?;
    (q.dims == [0; 5] && q.base.is_finite() && q.base > 0.0).then_some(q.base)
}

pub(super) fn angle_rad(value: &Value) -> Option<f64> {
    let rad = value.number().and_then(Quantity::angle)?;
    rad.is_finite().then_some(rad)
}

pub(super) fn length_fact(node: &Node, keys: &[&str]) -> Option<f64> {
    keys.iter()
        .find_map(|key| node.fact(key).and_then(positive_length_mm))
}

pub(super) fn plain_fact(node: &Node, keys: &[&str]) -> Option<f64> {
    keys.iter()
        .find_map(|key| node.fact(key).and_then(plain_number))
}

pub(super) fn angle_fact(node: &Node, keys: &[&str]) -> Option<f64> {
    keys.iter().find_map(|key| node.fact(key).and_then(angle_rad))
}

pub(super) fn f64_to_teeth(value: f64, min: u32) -> Option<u32> {
    if !value.is_finite() || value < f64::from(min) || value > f64::from(MAX_TEETH) {
        return None;
    }
    let rounded = value.round();
    if (rounded - value).abs() > 0.25 {
        return None;
    }
    let mut best = None;
    let mut best_err = f64::INFINITY;
    for candidate in min..=MAX_TEETH {
        let err = (f64::from(candidate) - rounded).abs();
        if err < best_err {
            best_err = err;
            best = Some(candidate);
        }
    }
    best.filter(|_| best_err < 0.5)
}

fn is_left_hand_text(value: &Value) -> Option<bool> {
    let text = value.text()?.trim().to_ascii_lowercase();
    if text.contains("left") || text == "lh" {
        Some(true)
    } else if text.contains("right") || text == "rh" {
        Some(false)
    } else {
        None
    }
}

fn parse_code_number(code: &str, prefix: char) -> Option<f64> {
    for part in code.split('-') {
        if let Some(rest) = part.strip_prefix(prefix)
            && !rest.is_empty()
            && let Ok(val) = rest.parse::<f64>()
            && val.is_finite()
            && val > 0.0
        {
            return Some(val);
        }
    }
    None
}

fn match_leaf_span(body: &Body, target_path: &str) -> Option<TurnSpan> {
    body.leaves
        .iter()
        .filter(|leaf| !leaf.cut && (leaf.path == target_path || leaf.path.ends_with(target_path)))
        .filter_map(TurnSpan::from_leaf)
        .max_by(|a, b| a.outer_r.total_cmp(&b.outer_r))
}

pub(super) fn find_crown_span(body: &Body, node: &Node, tip_hint: Option<f64>) -> Option<TurnSpan> {
    if let Some(child) = node.find("teeth").or_else(|| node.find("crown"))
        && let Some(span) = match_leaf_span(body, &child.path)
    {
        return Some(span);
    }
    let solid_turns: Vec<TurnSpan> = body
        .leaves
        .iter()
        .filter(|leaf| !leaf.cut)
        .filter_map(TurnSpan::from_leaf)
        .collect();
    if let Some(tip) = tip_hint {
        let target_r = 0.5 * tip;
        if let Some(best) = solid_turns
            .iter()
            .copied()
            .min_by(|a, b| (a.outer_r - target_r).abs().total_cmp(&(b.outer_r - target_r).abs()))
            && (best.outer_r - target_r).abs() <= target_r * 0.25 + 1.0
        {
            return Some(best);
        }
    }
    solid_turns
        .into_iter()
        .max_by(|a, b| a.outer_r.total_cmp(&b.outer_r))
}

pub(super) fn find_bore_d_mm(body: &Body, node: &Node, axis_dir: V3, root_d_mm: f64) -> f64 {
    if let Some(bore) = length_fact(node, &["bore", "bore_d"])
        && bore < root_d_mm - 2.0
    {
        return bore;
    }
    let named_cut = body
        .leaves
        .iter()
        .filter(|leaf| leaf.cut)
        .filter(|leaf| leaf.path.rsplit('.').next().unwrap_or("").contains("bore"))
        .filter_map(|leaf| {
            let span = TurnSpan::from_leaf(leaf)?;
            (span.dir.dot(axis_dir).abs() > 0.99 && span.inner_r <= EPS).then_some(2.0 * span.outer_r)
        })
        .find(|d| *d > EPS && *d < root_d_mm - 2.0);
    if let Some(d) = named_cut {
        return d;
    }
    let min_inner = body
        .leaves
        .iter()
        .filter(|leaf| !leaf.cut)
        .filter_map(|leaf| {
            let span = TurnSpan::from_leaf(leaf)?;
            (span.dir.dot(axis_dir).abs() > 0.99 && span.inner_r > EPS)
                .then_some(2.0 * span.inner_r)
        })
        .filter(|d| *d < root_d_mm - 2.0)
        .fold(f64::INFINITY, f64::min);
    if min_inner.is_finite() {
        return min_inner;
    }
    (0.35 * root_d_mm).clamp(0.5, (root_d_mm - 2.0).max(0.5))
}

fn find_child_with_kind<'a>(node: &'a Node, wanted: &str) -> Option<&'a Node> {
    for child in &node.nodes {
        if !child.solid || child.cut {
            continue;
        }
        if child
            .hint("cad", "kind")
            .and_then(Value::text)
            .is_some_and(|kind| kind.eq_ignore_ascii_case(wanted))
        {
            return Some(child);
        }
        if let Some(found) = find_child_with_kind(child, wanted) {
            return Some(found);
        }
    }
    None
}

fn first_circle_d(node: &Node) -> Option<f64> {
    match node.hint("cad", "circles")? {
        Value::List(items) => items.first().and_then(positive_length_mm),
        other => positive_length_mm(other),
    }
}

#[expect(clippy::too_many_arguments, reason = "internal gear tooth hint assembler")]
fn make_hint(
    module_mm: f64,
    teeth: u32,
    helix_rad: f64,
    left_hand: bool,
    is_worm: bool,
    is_worm_wheel: bool,
    pitch_d_mm: Option<f64>,
    tip_d_mm: Option<f64>,
    root_d_mm: Option<f64>,
    bore_d_mm: f64,
    span: TurnSpan,
) -> GearToothHint {
    GearToothHint {
        module_mm,
        teeth,
        helix_deg: helix_rad.abs().to_degrees(),
        left_hand,
        is_worm,
        is_worm_wheel,
        pitch_d_mm,
        tip_d_mm: tip_d_mm.or(Some(2.0 * span.outer_r)),
        root_d_mm,
        bore_d_mm,
        face_width_mm: span.width(),
        axis_origin: [span.origin.x, span.origin.y, span.origin.z],
        axis_dir: [span.dir.x, span.dir.y, span.dir.z],
        axis_x: [span.x.x, span.x.y, span.x.z],
    }
}

fn extract_from_teeth_hint(node: &Node, body: &Body) -> Option<GearToothHint> {
    let record = node.hint("cad", "teeth")?;
    let kind_text = record
        .field("kind")
        .and_then(Value::text)
        .or_else(|| node.hint("cad", "kind").and_then(Value::text))
        .unwrap_or("")
        .to_ascii_lowercase();
    let is_worm = kind_text == "worm";
    let is_worm_wheel = kind_text.contains("worm") && kind_text.contains("wheel");
    let module_mm = record
        .field("module")
        .and_then(positive_length_mm)
        .or_else(|| length_fact(node, &["module", "m"]))?;
    let raw_teeth = record
        .field("teeth")
        .and_then(plain_number)
        .or_else(|| plain_fact(node, if is_worm { &["starts", "teeth", "z"] } else { &["teeth", "z"] }))?;
    let teeth = f64_to_teeth(raw_teeth, if is_worm { 1 } else { MIN_TEETH })?;
    let pitch_d_mm = record
        .field("pitch")
        .and_then(positive_length_mm)
        .or_else(|| length_fact(node, &["pitch_d"]));
    let tip_d_mm = record
        .field("tip")
        .and_then(positive_length_mm)
        .or_else(|| length_fact(node, &["tip_d", "throat_d"]));
    let root_d_mm = record
        .field("root")
        .and_then(positive_length_mm)
        .or_else(|| length_fact(node, &["root_d"]));
    let helix_rad = record
        .field("helix")
        .and_then(angle_rad)
        .or_else(|| angle_fact(node, &["helix", "beta"]))
        .unwrap_or(0.0);
    let left_hand = record
        .field("hand")
        .and_then(is_left_hand_text)
        .unwrap_or(helix_rad < 0.0);
    let span = find_crown_span(body, node, tip_d_mm)?;
    let resolved_root = root_d_mm.unwrap_or_else(|| {
        pitch_d_mm.map_or(2.0 * span.outer_r - 2.25 * module_mm, |p| p - 2.5 * module_mm)
    });
    let bore_d_mm = if is_worm { 0.0 } else { find_bore_d_mm(body, node, span.dir, resolved_root) };
    Some(make_hint(
        module_mm,
        teeth,
        helix_rad,
        left_hand,
        is_worm,
        is_worm_wheel,
        pitch_d_mm,
        tip_d_mm,
        root_d_mm,
        bore_d_mm,
        span,
    ))
}

fn extract_worm_hint(node: &Node, worm_node: &Node, body: &Body) -> Option<GearToothHint> {
    let span = match_leaf_span(body, &worm_node.path)?;
    let tip_d_mm = 2.0 * span.outer_r;
    let root_d_mm = (span.inner_r > EPS).then_some(2.0 * span.inner_r);
    let pitch_d_mm = first_circle_d(worm_node)
        .or_else(|| length_fact(worm_node, &["pitch_d"]))
        .or_else(|| length_fact(node, &["worm_pitch_d", "pitch_d"]))
        .or_else(|| root_d_mm.map(|r| 0.5 * (tip_d_mm + r)));
    let lead_rad = worm_node
        .hint("cad", "slant")
        .and_then(angle_rad)
        .or_else(|| angle_fact(node, &["lead", "lead_angle"]))
        .unwrap_or(0.0);
    let code = own_text(node, "code").or_else(|| own_text(worm_node, "code"));
    let module_mm = length_fact(worm_node, &["module", "m"])
        .or_else(|| length_fact(node, &["module", "m"]))
        .or_else(|| code.and_then(|c| parse_code_number(c, 'm')))
        .or_else(|| root_d_mm.map(|r| (tip_d_mm - r) / 4.4))?;
    if !module_mm.is_finite() || module_mm <= EPS {
        return None;
    }
    let starts_raw = plain_fact(worm_node, &["starts", "teeth", "z"])
        .or_else(|| plain_fact(node, &["starts"]))
        .or_else(|| code.and_then(|c| parse_code_number(c, 'z')))
        .or_else(|| {
            let pitch = pitch_d_mm?;
            let tan_l = lead_rad.abs().tan();
            (tan_l > EPS).then_some(pitch * tan_l / module_mm)
        })?;
    let teeth = f64_to_teeth(starts_raw, 1)?;
    let left_hand = worm_node
        .fact("hand")
        .or_else(|| node.fact("hand"))
        .and_then(is_left_hand_text)
        .unwrap_or(lead_rad < 0.0);
    Some(make_hint(
        module_mm,
        teeth,
        lead_rad,
        left_hand,
        true,
        false,
        pitch_d_mm,
        Some(tip_d_mm),
        root_d_mm,
        0.0,
        span,
    ))
}

pub(super) fn extract_gear_teeth(root: &Node, body: &Body) -> Option<GearToothHint> {
    let node = node_for_path(root, &body.path)?;
    if let Some(hint) = extract_from_teeth_hint(node, body) {
        return Some(hint);
    }
    let kind = node
        .hint("cad", "kind")
        .and_then(Value::text)
        .unwrap_or("")
        .to_ascii_lowercase();
    if kind == "toothed" || kind == "worm wheel" {
        let is_worm_wheel = kind == "worm wheel";
        let module_mm = length_fact(node, &["module", "m"])?;
        let pitch_d_mm = length_fact(node, &["pitch_d"]);
        let raw_teeth = plain_fact(node, &["teeth", "z"]).or_else(|| {
            is_worm_wheel.then_some(pitch_d_mm? / module_mm)
        })?;
        let teeth = f64_to_teeth(raw_teeth, MIN_TEETH)?;
        let tip_d_mm = length_fact(node, &["tip_d", "throat_d"]);
        let root_d_mm = length_fact(node, &["root_d"]);
        let span = find_crown_span(body, node, tip_d_mm)?;
        let helix_rad = angle_fact(node, &["helix", "beta"])
            .or_else(|| {
                node.find("crown")
                    .and_then(|crown| crown.hint("cad", "slant"))
                    .and_then(angle_rad)
            })
            .or_else(|| {
                if !is_worm_wheel {
                    return None;
                }
                let starts = plain_fact(node, &["starts"])?;
                let q = plain_fact(node, &["q"])?;
                (q > EPS).then_some((starts / q).atan())
            })
            .unwrap_or(0.0);
        let left_hand = node
            .fact("hand")
            .or_else(|| node.fact("helix_hand"))
            .and_then(is_left_hand_text)
            .unwrap_or(helix_rad < 0.0);
        let resolved_root = root_d_mm.unwrap_or_else(|| {
            pitch_d_mm.map_or(2.0 * span.outer_r - 2.25 * module_mm, |p| p - 2.5 * module_mm)
        });
        let bore_d_mm = find_bore_d_mm(body, node, span.dir, resolved_root);
        return Some(make_hint(
            module_mm,
            teeth,
            helix_rad,
            left_hand,
            false,
            is_worm_wheel,
            pitch_d_mm,
            tip_d_mm,
            root_d_mm,
            bore_d_mm,
            span,
        ));
    }
    if kind == "worm" {
        return extract_worm_hint(node, node, body);
    }
    find_child_with_kind(node, "worm").and_then(|worm_node| extract_worm_hint(node, worm_node, body))
}

#[cfg(test)]
mod tests {
    use crate::lower::{Node, Quantity, Value};
    use arc_kernel::solid::{Body, Leaf, Outline, Pose, Shape, V3, Vertex};

    use super::extract_gear_teeth;

    fn tube_shape(x0: f64, x1: f64, inner_r: f64, outer_r: f64) -> Shape {
        Shape::Turn {
            outline: Outline {
                vertices: vec![
                    Vertex { x: x0, y: inner_r, bulge: 0.0 },
                    Vertex { x: x1, y: inner_r, bulge: 0.0 },
                    Vertex { x: x1, y: outer_r, bulge: 0.0 },
                    Vertex { x: x0, y: outer_r, bulge: 0.0 },
                ],
            },
            sweep: std::f64::consts::TAU,
        }
    }

    #[test]
    fn extracts_helical_gear_hint_from_node_and_body() -> Result<(), String> {
        let mut root = Node::told("Gearbox", "gb".to_owned(), Vec::new());
        let mut pinion = Node::told(
            "Gear",
            "gb.pinion".to_owned(),
            vec![
                ("module", Value::Number(Quantity::length(5.0))),
                ("teeth", Value::Number(Quantity::plain(29.0))),
                ("helix", Value::Number(Quantity::turn((-16.2_f64).to_radians()))),
                ("pitch_d", Value::Number(Quantity::length(151.0))),
                ("bore", Value::Number(Quantity::length(60.0))),
                (
                    "cad",
                    Value::Record(vec![("kind".to_owned(), Value::Text("toothed".to_owned()))]),
                ),
            ],
        );
        pinion.name = "pinion".to_owned();
        let mut crown = Node::told("Tube", "gb.pinion.crown".to_owned(), Vec::new());
        crown.name = "crown".to_owned();
        pinion.nodes.push(crown);
        root.nodes.push(pinion);

        let pose = Pose::new(V3::new(10.0, 20.0, 30.0), V3::Y, V3::Z);
        let body = Body {
            path: "gb.pinion".to_owned(),
            leaves: vec![Leaf::new(
                "gb.pinion.crown",
                tube_shape(5.0, 80.0, 69.25, 80.5),
                pose,
            )],
        };

        let hint = extract_gear_teeth(&root, &body)
            .ok_or_else(|| "missing gear tooth hint".to_owned())?;
        if (hint.module_mm - 5.0).abs() > 1e-6 || hint.teeth != 29 || !hint.left_hand {
            return Err(format!("unexpected spec: {hint:?}"));
        }
        if (hint.helix_deg - 16.2).abs() > 1e-4 || (hint.face_width_mm - 75.0).abs() > 1e-6 {
            return Err(format!("unexpected helix/width: {hint:?}"));
        }
        if (hint.bore_d_mm - 60.0).abs() > 1e-6 || hint.is_worm || hint.is_worm_wheel {
            return Err(format!("unexpected bore/kind: {hint:?}"));
        }
        let [ox, oy, oz] = hint.axis_origin;
        if (ox - 10.0).abs() > 1e-6 || (oy - 25.0).abs() > 1e-6 || (oz - 30.0).abs() > 1e-6 {
            return Err(format!("unexpected axis_origin: {:?}", hint.axis_origin));
        }
        Ok(())
    }
}