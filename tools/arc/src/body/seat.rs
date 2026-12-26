use arc_design::{Node, Shift};
use arc_solid::{Body, Box3, Shape, V3};

use crate::body::meet::{Side, along};

const NEAR: f64 = 0.01;
const NEARLY: f64 = 0.04;
const NAMES: [(&str, &str); 3] = [("left", "right"), ("front", "back"), ("bottom", "top")];

pub(crate) struct Seat<'s> {
    pub(crate) node: &'s Node,
    pub(crate) spans: Vec<Box3>,
    pub(crate) centres: [bool; 3],
    pub(crate) faces: Vec<(String, Side)>,
    pub(crate) host: String,
    pub(crate) base: Box3,
    pub(crate) place: &'static str,
    pub(crate) lift: f64,
}

pub(crate) fn size(value: f64) -> String {
    let text = format!("{:.3}", value + 0.0);
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" { "0" } else { text }.to_owned()
}

pub(crate) fn sizes(span: &Box3) -> String {
    let size = span.size();
    let [x, y, z] = [size.x, size.y, size.z].map(self::size);
    format!("{x} left to right, {y} front to back, {z} high")
}

pub(crate) fn last(path: &str) -> &str {
    path.rsplit('.').next().unwrap_or(path)
}

pub(crate) fn level(root: &Node, path: &str) -> bool {
    let mut node = root;
    let rest = path.strip_prefix(root.path.as_str()).unwrap_or("");
    let mut names = rest.split('.').filter(|name| !name.is_empty()).peekable();
    while let Some(name) = names.next() {
        let Some(next) = node.nodes.iter().find(|next| next.name == name) else {
            return false;
        };
        node = next;
        if names.peek().is_some() && !straight(node) {
            return false;
        }
    }
    true
}

fn straight(node: &Node) -> bool {
    node.poses.first().is_some_and(|pose| {
        (pose.x - V3::X).size() < 1e-6 && (pose.y - V3::Y).size() < 1e-6 && node.poses.len() == 1
    })
}

pub(crate) fn fresh(node: &Node) -> bool {
    let stated = |shift: &Shift| shift.stated;
    node.fact("view").is_some()
        || node.seat.hosts.len() > 1
        || !node.evens.is_empty()
        || node.shifts.iter().any(stated)
        || node.of == "block" && node.poses.iter().all(upright)
}

fn upright(pose: &arc_solid::Pose) -> bool {
    (pose.x - V3::X).size() < 1e-6 && (pose.y - V3::Y).size() < 1e-6
}

pub(crate) fn round(body: &Body) -> [bool; 3] {
    let mut solid = body.leaves.iter().filter(|leaf| !leaf.cut);
    let (Some(leaf), None) = (solid.next(), solid.next()) else {
        return [false; 3];
    };
    let Shape::Turn { .. } = &leaf.shape else {
        return [false; 3];
    };
    [0, 1, 2].map(|axis| along(leaf.pose.x, axis).abs() < 1e-6)
}

impl Seat<'_> {
    fn spot(&self, span: &Box3, side: Side) -> f64 {
        let Side { axis, high } = side;
        let (a, b) = (along(span.low, axis), along(span.high, axis));
        if self.centres.get(axis) == Some(&true) {
            f64::midpoint(a, b)
        } else if high {
            b
        } else {
            a
        }
    }

    fn away(&self, side: Side) -> Vec<f64> {
        let Side { axis, high } = side;
        let wall = along(if high { self.base.high } else { self.base.low }, axis);
        let spans = self.spans.iter();
        let mut out: Vec<f64> = spans
            .map(|span| (self.spot(span, side) - wall) * if high { -1.0 } else { 1.0 })
            .collect();
        out.sort_by(f64::total_cmp);
        out.dedup_by(|a, b| (*a - *b).abs() < NEAR);
        out
    }

    fn free(&self) -> impl Iterator<Item = usize> {
        (0..3).filter(|axis| !self.faces.iter().any(|(_, side)| side.axis == *axis))
    }

    fn even(&self, axis: usize) -> bool {
        let middle = |span: &Box3| along(span.middle(), axis);
        let mut spans = self.spans.iter();
        spans.all(|span| (middle(span) - middle(&self.base)).abs() < NEAR)
    }

    fn stated(&self, name: &str) -> bool {
        let mut shifts = self.node.shifts.iter();
        shifts.any(|shift| shift.stated && shift.name == name)
    }

    pub(crate) fn join(&self) -> Option<String> {
        if self.host.is_empty() {
            return None;
        }
        let mut count = 1;
        let mut fields: Vec<String> = Vec::new();
        let mut centred = false;
        for axis in self.free() {
            let (low, high) = *NAMES.get(axis)?;
            let (near, far) = (
                self.away(Side { axis, high: false }),
                self.away(Side { axis, high: true }),
            );
            count *= near.len();
            let listed = |name: &str, list: &[f64]| {
                let all: Vec<String> = list
                    .iter()
                    .map(|one| format!("{} mm", size(*one)))
                    .collect();
                match all.as_slice() {
                    [only] => format!("{name} = {only}"),
                    _ => format!("{name} = [{}]", all.join(", ")),
                }
            };
            let wide = |span: &Box3| along(span.size(), axis);
            let full = self
                .spans
                .first()
                .is_some_and(|span| (wide(span) - wide(&self.base)).abs() < 1e-6);
            match (near.as_slice(), far.as_slice()) {
                ([a], _) if self.even(axis) && !self.stated(low) && !self.stated(high) => {
                    centred |= !full || a.abs() > NEAR;
                }
                ([a, b], [c, d]) if (a - c).abs() < NEAR && (b - d).abs() < NEAR => {
                    fields.push(listed(low, &[*a]));
                    fields.push(listed(high, &[*c]));
                }
                ([a, ..], [b, ..]) => {
                    let back = self.stated(high) || !self.stated(low) && b.abs() < a.abs();
                    fields.push(if back {
                        listed(high, &far)
                    } else {
                        listed(low, &near)
                    });
                }
                _ => return None,
            }
        }
        if count != self.spans.len() {
            return None;
        }
        if self.lift.abs() > NEAR {
            fields.push(format!("lift = {} mm", size(self.lift)));
        }
        if centred {
            fields.push("centred = true".to_owned());
        }
        let hosts: Vec<String> = self
            .faces
            .iter()
            .map(|(name, side)| format!("{name}.{}", side.name()))
            .collect();
        let hosts = if hosts.is_empty() {
            self.host.clone()
        } else {
            hosts.join(", ")
        };
        let fields = if fields.is_empty() {
            String::new()
        } else {
            format!(" {{ {} }}", fields.join(", "))
        };
        Some(format!(
            "join {} {} {hosts}{fields}",
            last(&self.node.path),
            self.place
        ))
    }

    pub(crate) fn off(&self) -> Option<String> {
        if self.host.is_empty() {
            return None;
        }
        let mut off = self.free().filter_map(|axis| {
            let (low, high) = *NAMES.get(axis)?;
            let wide = along(self.base.size(), axis);
            let spans = self.spans.iter().map(|span| along(span.middle(), axis));
            let mean = spans.sum::<f64>() / f64::from(u32::try_from(self.spans.len()).ok()?);
            let gap = mean - along(self.base.middle(), axis);
            let near = gap.abs() > NEAR && gap.abs() < NEARLY * wide;
            near.then(|| {
                let side = if gap > 0.0 { high } else { low };
                format!(
                    "{} mm toward the {side} from the middle of {}",
                    size(gap.abs()),
                    self.host
                )
            })
        });
        off.next()
    }

    pub(crate) fn words(&self) -> String {
        let steps = (0..3).map(|axis| self.away(Side { axis, high: false }).len());
        if self.host.is_empty() || steps.product::<usize>() != self.spans.len() {
            return String::new();
        }
        let each = self.free().filter_map(|axis| {
            let (low, high) = *NAMES.get(axis)?;
            if self.even(axis) {
                let ends = if axis == 2 {
                    "bottom to top"
                } else if axis == 1 {
                    "front to back"
                } else {
                    "left to right"
                };
                return Some(format!("centred {ends} on {}", self.host));
            }
            let list = |high: bool| {
                let all = self.away(Side { axis, high });
                all.into_iter().map(size).collect::<Vec<_>>().join(", ")
            };
            Some(format!(
                "{} from the {low} and {} from the {high} of {}",
                list(false),
                list(true),
                self.host
            ))
        });
        each.collect::<Vec<_>>().join("; ")
    }
}
