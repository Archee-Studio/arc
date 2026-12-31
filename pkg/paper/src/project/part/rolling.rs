use std::f64::consts::{FRAC_PI_2, TAU};

use arc_machine::{Node, Quantity, Value};
use arc_kernel::solid::{Body, Pose, Shape, V3};

pub(crate) use crate::ink::flat::{Ink, P2, Path2, Stroke};
pub(crate) use crate::project::view::camera::Camera;
pub(crate) use crate::project::view::sight::Plane;

const ABOVE: f64 = 0.02;
const FLAT: f64 = 1e-3;
const ON_AXIS: f64 = 1.0;

const END_RATIO: f64 = 0.94;
const RIM: f64 = 0.02;
const BALLS: u32 = 8;

#[derive(Clone, Copy, Debug)]
struct TaperBox {
    x_mid: f64,
    r_mid: f64,
    length: f64,
}

#[derive(Clone, Copy, Debug)]
enum Kind {
    Ball,
    Taper(f64, Option<TaperBox>),
    Cylinder,
    Seal,
}

#[derive(Clone, Debug)]
pub(crate) struct Rolling {
    path: String,
    pose: Pose,
    ends: (f64, f64),
    radii: (f64, f64),
    kind: Kind,
    cage: Option<(f64, f64)>,
}

fn read_angle(node: &Node) -> Option<f64> {
    node.hint("cad", "slope")
        .and_then(Value::number)
        .and_then(Quantity::angle)
        .filter(|slope| slope.is_finite() && *slope > 0.0 && *slope < FRAC_PI_2)
}

fn valid_bounds(low: (f64, f64), high: (f64, f64)) -> bool {
    low.0.is_finite()
        && high.0.is_finite()
        && low.1.is_finite()
        && high.1.is_finite()
        && high.0 > low.0
        && high.1 > low.1
}

struct TurnBounds {
    pose: Pose,
    ends: (f64, f64),
    radii: (f64, f64),
}

fn turn_bounds(node: &Node) -> Option<TurnBounds> {
    if let Some(piece) = node.pieces.first() {
        let Shape::Turn { outline, .. } = &piece.shape else {
            return None;
        };
        let (low, high) = outline.bounds();
        return valid_bounds(low, high).then_some(TurnBounds {
            pose: piece.pose,
            ends: (low.0, high.0),
            radii: (low.1, high.1),
        });
    }
    let mut base: Option<TurnBounds> = None;
    for child in &node.nodes {
        let Some(piece) = child.pieces.first() else {
            continue;
        };
        let Shape::Turn { outline, .. } = &piece.shape else {
            continue;
        };
        let (low, high) = outline.bounds();
        if !valid_bounds(low, high) {
            continue;
        }
        let placed = child
            .poses
            .first()
            .copied()
            .unwrap_or_default()
            .then(&piece.pose);
        match &mut base {
            None => {
                base = Some(TurnBounds {
                    pose: placed,
                    ends: (low.0, high.0),
                    radii: (low.1, high.1),
                });
            }
            Some(acc) => {
                let dot = acc.pose.x.dot(placed.x);
                if dot.abs() <= 1.0 - 1e-6 {
                    continue;
                }
                let shift = acc.pose.x.dot(placed.at - acc.pose.at);
                let (a, b) = if dot > 0.0 {
                    (shift + low.0, shift + high.0)
                } else {
                    (shift - high.0, shift - low.0)
                };
                acc.ends.0 = acc.ends.0.min(a);
                acc.ends.1 = acc.ends.1.max(b);
                acc.radii.0 = acc.radii.0.min(low.1);
                acc.radii.1 = acc.radii.1.max(high.1);
            }
        }
    }
    base
}

fn taper_box(node: &Node, slope: f64) -> Option<TaperBox> {
    let piece = node.pieces.first()?;
    let Shape::Turn { outline, .. } = &piece.shape else {
        return None;
    };
    let [v0, v1, v2, v3] = outline.vertices.as_slice() else {
        return None;
    };
    if outline.vertices.iter().any(|v| v.bulge.abs() > 1e-6) {
        return None;
    }
    let (s, c) = slope.sin_cos();
    let p_l = (f64::midpoint(v0.x, v3.x), f64::midpoint(v0.y, v3.y));
    let p_s = (f64::midpoint(v1.x, v2.x), f64::midpoint(v1.y, v2.y));
    let dc = (p_s.0 - p_l.0, p_s.1 - p_l.1);
    let d03 = (v3.x - v0.x, v3.y - v0.y);
    let d12 = (v2.x - v1.x, v2.y - v1.y);
    let length = dc.0.hypot(dc.1);
    let thick_l = d03.0.hypot(d03.1);
    let thick_s = d12.0.hypot(d12.1);
    if length < 1e-6 || thick_l < 1e-6 || thick_s < 1e-6 {
        return None;
    }
    let align_c = (dc.0 * s + dc.1 * c).abs() / length;
    let align_l = (d03.0 * c - d03.1 * s).abs() / thick_l;
    let align_s = (d12.0 * c - d12.1 * s).abs() / thick_s;
    if align_c > 1e-3 || align_l > 1e-3 || align_s > 1e-3 {
        return None;
    }
    Some(TaperBox {
        x_mid: f64::midpoint(p_l.0, p_s.0),
        r_mid: f64::midpoint(p_l.1, p_s.1),
        length,
    })
}

fn read_one(node: &Node) -> Option<Rolling> {
    let text = node.hint("cad", "rolling").and_then(Value::text)?;
    let kind = match text {
        "ball" => Kind::Ball,
        "taper" => {
            let slope = match node.hint("cad", "slope") {
                Some(_) => read_angle(node)?,
                None => 15.0_f64.to_radians(),
            };
            Kind::Taper(slope, taper_box(node, slope))
        }
        "cylinder" => Kind::Cylinder,
        "seal" => Kind::Seal,
        _ => return None,
    };
    let bounds = turn_bounds(node)?;
    Some(Rolling {
        path: node.path.clone(),
        pose: bounds.pose,
        ends: bounds.ends,
        radii: bounds.radii,
        kind,
        cage: None,
    })
}

fn is_own(body_path: &str, own_path: &str) -> bool {
    let base = body_path.split('#').next().unwrap_or("");
    base == own_path
        || base
            .strip_prefix(own_path)
            .is_some_and(|rest| rest.starts_with('.'))
}

impl Rolling {
    fn heart(&self) -> V3 {
        self.pose.at + self.pose.x * f64::midpoint(self.ends.0, self.ends.1)
    }

    pub(crate) fn owner<'a>(&self, bodies: &'a [Body]) -> Option<&'a Body> {
        let far = |body: &Body| {
            let bounds = body.bounds();
            bounds.map_or(f64::INFINITY, |b| (b.middle() - self.heart()).size())
        };
        let own = bodies.iter().filter(|body| {
            let base = body.path.split('#').next().unwrap_or_default();
            is_own(&body.path, &self.path) || is_own(&self.path, base)
        });
        own.min_by(|a, b| far(a).total_cmp(&far(b)))
    }

    pub(crate) fn hearts(&self, toward: V3) -> Option<[V3; 2]> {
        let side = toward.cross(self.pose.x);
        if self.pose.x.dot(toward).abs() > FLAT || side.size() < 1e-6 {
            return None;
        }
        let out = side.unit() * f64::midpoint(self.radii.0, self.radii.1);
        Some([self.heart() - out, self.heart() + out])
    }
}

fn cage(node: &Node) -> Option<(f64, f64)> {
    let role = |child: &&Node| {
        ["ring", "rolling"]
            .iter()
            .all(|word| child.hint("cad", word).is_none())
    };
    let around = node.nodes.iter().filter(role).find_map(turn_bounds)?;
    Some(around.radii)
}

fn walk(node: &Node, poses: &[Pose], held: Option<(f64, f64)>, out: &mut Vec<Rolling>) {
    if let Some(roll) = read_one(node) {
        out.extend(poses.iter().map(|pose| Rolling {
            pose: pose.then(&roll.pose),
            cage: held.filter(|held| roll.radii.0 < held.0 && held.1 < roll.radii.1),
            ..roll.clone()
        }));
    }
    let rolls = node
        .nodes
        .iter()
        .any(|child| child.hint("cad", "rolling").is_some());
    let held = rolls.then(|| cage(node)).flatten();
    for child in &node.nodes {
        let placed: Vec<Pose> = poses
            .iter()
            .flat_map(|pose| child.poses.iter().map(|inner| pose.then(inner)))
            .collect();
        walk(child, &placed, held, out);
    }
}

pub(crate) fn read(root: &Node) -> Vec<Rolling> {
    let mut out = Vec::new();
    walk(root, &[Pose::default()], None, &mut out);
    out
}

pub(crate) struct Sight<'a> {
    pub(crate) bodies: &'a [Body],
    pub(crate) keep: &'a [bool],
    pub(crate) camera: Camera,
    pub(crate) plane: Option<Plane>,
    pub(crate) over: f64,
}

impl Sight<'_> {
    fn open(&self, p: V3, own_path: &str) -> bool {
        let toward = self.camera.toward;
        let room = self
            .plane
            .map_or(f64::INFINITY, |plane| toward.dot(plane.at - p));
        !self.bodies.iter().zip(self.keep).any(|(body, keep)| {
            if is_own(&body.path, own_path) {
                return false;
            }
            let until = if *keep { f64::INFINITY } else { room };
            let spans = body.spans(p, toward);
            spans.iter().any(|(a, b)| b.min(until) - a.max(0.0) > 1e-4)
        })
    }

    fn crossed(&self, roll: &Rolling, plane: Plane, out: &mut Vec<Stroke>) {
        let axis = roll.pose.x;
        let x_mid = f64::midpoint(roll.ends.0, roll.ends.1);
        let r_mid = f64::midpoint(roll.radii.0, roll.radii.1);
        let center_3d = roll.pose.at + axis * x_mid;
        if plane.toward.dot(center_3d - plane.at).abs() > ON_AXIS {
            return;
        }
        let ball = 0.5 * (roll.radii.1 - roll.radii.0);
        let middle = self.camera.flat(center_3d);
        for k in 0..BALLS {
            let angle = FRAC_PI_2 + TAU * f64::from(k) / f64::from(BALLS);
            out.push(Stroke {
                ink: Ink::Outline,
                path: Path2::Arc {
                    center: P2::new(
                        middle.x + r_mid * angle.cos(),
                        middle.y + r_mid * angle.sin(),
                    ),
                    radius: ball,
                    from: 0.0,
                    sweep: TAU,
                },
            });
        }
        let step = TAU / f64::from(BALLS);
        for radius in roll.cage.into_iter().flat_map(|(low, high)| [low, high]) {
            let near = radius.mul_add(radius, r_mid.mul_add(r_mid, -(ball * ball)))
                / (2.0 * radius * r_mid);
            let behind = near.clamp(-1.0, 1.0).acos();
            for k in 0..BALLS {
                out.push(Stroke {
                    ink: Ink::Outline,
                    path: Path2::Arc {
                        center: middle,
                        radius,
                        from: step.mul_add(f64::from(k), FRAC_PI_2 + behind),
                        sweep: 2.0f64.mul_add(-behind, step),
                    },
                });
            }
        }
    }

    fn draw_one(&self, roll: &Rolling, plane: Plane, out: &mut Vec<Stroke>) {
        let axis = roll.pose.x;
        let toward = self.camera.toward;
        if matches!(roll.kind, Kind::Ball)
            && axis.dot(toward).abs() > 1.0 - FLAT
            && axis.dot(plane.toward).abs() > 1.0 - FLAT
        {
            self.crossed(roll, plane, out);
            return;
        }
        if axis.dot(toward).abs() > FLAT || axis.dot(plane.toward).abs() > FLAT {
            return;
        }
        let x_mid = f64::midpoint(roll.ends.0, roll.ends.1);
        let r_mid = f64::midpoint(roll.radii.0, roll.radii.1);
        let center_3d = roll.pose.at + axis * x_mid;
        if plane.toward.dot(center_3d - plane.at).abs() > ON_AXIS {
            return;
        }
        let side = toward.cross(axis);
        let side_len = side.x.hypot(side.y).hypot(side.z);
        if side_len < 1e-6 {
            return;
        }
        let rad = side * (1.0 / side_len);
        let len_x = roll.ends.1 - roll.ends.0;
        let span_r = roll.radii.1 - roll.radii.0;
        let half_x = len_x * 0.5;
        let half_r = span_r * 0.5;
        for sign in [-1.0, 1.0] {
            let c = center_3d + rad * (sign * r_mid);
            if !self.open(c + toward * ABOVE, &roll.path) {
                continue;
            }
            match roll.kind {
                Kind::Ball => {
                    let ext = half_x.min(half_r) * 1.35;
                    for way in [axis, rad] {
                        out.push(Stroke {
                            ink: Ink::Center,
                            path: Path2::Line(self.camera.flat(c - way * ext), self.camera.flat(c + way * ext)),
                        });
                    }
                }
                Kind::Taper(slope, shape) => {
                    let (sin_s, cos_s) = slope.sin_cos();
                    let dir = (axis * cos_s - rad * (sign * sin_s)).unit();
                    let (middle, half) = shape.map_or_else(
                        || (c, (half_x * END_RATIO / cos_s.max(0.2)).min(half_r / sin_s.max(0.05))),
                        |own| (roll.pose.at + axis * own.x_mid + rad * (sign * own.r_mid), own.length * 0.5),
                    );
                    let span = dir * (half + self.over);
                    out.push(Stroke {
                        ink: Ink::Center,
                        path: Path2::Line(self.camera.flat(middle - span), self.camera.flat(middle + span)),
                    });
                }
                Kind::Cylinder => {
                    let span = axis * (half_x + self.over);
                    out.push(Stroke {
                        ink: Ink::Center,
                        path: Path2::Line(self.camera.flat(c - span), self.camera.flat(c + span)),
                    });
                }
                Kind::Seal => {
                    let ax = half_x * 0.92;
                    let rx = half_r * 0.92;
                    let u = axis * ax;
                    let v = rad * (sign * rx);
                    let bl = self.camera.flat(c - u - v);
                    let br = self.camera.flat(c + u - v);
                    let tl = self.camera.flat(c - u + v);
                    let tr = self.camera.flat(c + u + v);
                    let spring_r = half_x.min(half_r) * 0.18;
                    let spring_c = self.camera.flat(c - rad * (sign * half_r * 0.52));
                    let gap = spring_r * 1.15;
                    let push_clipped = |a: P2, b: P2, out: &mut Vec<Stroke>| {
                        let dx = b.x - a.x;
                        let dy = b.y - a.y;
                        let len_sq = dx.mul_add(dx, dy * dy);
                        if len_sq < 1e-12 {
                            return;
                        }
                        let fx = a.x - spring_c.x;
                        let fy = a.y - spring_c.y;
                        let b_coef = 2.0 * fx.mul_add(dx, fy * dy);
                        let c_coef = fx.mul_add(fx, fy * fy) - gap * gap;
                        let disc = b_coef.mul_add(b_coef, -4.0 * len_sq * c_coef);
                        if disc <= 0.0 {
                            out.push(Stroke {
                                ink: Ink::Thin,
                                path: Path2::Line(a, b),
                            });
                            return;
                        }
                        let root = disc.sqrt();
                        let t0 = ((-b_coef - root) / (2.0 * len_sq)).clamp(0.0, 1.0);
                        let t1 = ((-b_coef + root) / (2.0 * len_sq)).clamp(0.0, 1.0);
                        if t0 > 1e-3 {
                            out.push(Stroke {
                                ink: Ink::Thin,
                                path: Path2::Line(a, a.mix(b, t0)),
                            });
                        }
                        if t1 < 1.0 - 1e-3 {
                            out.push(Stroke {
                                ink: Ink::Thin,
                                path: Path2::Line(a.mix(b, t1), b),
                            });
                        }
                    };
                    push_clipped(bl, tr, out);
                    push_clipped(tl, br, out);
                    out.push(Stroke {
                        ink: Ink::Thin,
                        path: Path2::Arc {
                            center: spring_c,
                            radius: spring_r,
                            from: 0.0,
                            sweep: TAU,
                        },
                    });
                }
            }
        }
    }

    pub(crate) fn clear(&self, rollings: &[Rolling], strokes: &mut Vec<Stroke>) {
        let toward = self.camera.toward;
        for roll in rollings.iter().filter(|roll| matches!(roll.kind, Kind::Ball)) {
            let axis = roll.pose.x;
            let side = toward.cross(axis);
            if self.plane.is_none() || axis.dot(toward).abs() > FLAT || side.size() < 1e-6 {
                continue;
            }
            let flat = |way: V3| {
                let (from, to) = (self.camera.flat(roll.pose.at), self.camera.flat(roll.pose.at + way));
                (from, from.way(to))
            };
            let ((from, along), (_, out)) = (flat(axis), flat(side.unit()));
            let middle = f64::midpoint(roll.radii.0, roll.radii.1);
            strokes.retain(|stroke| {
                let Path2::Line(a, b) = stroke.path else {
                    return true;
                };
                let edge = |p: P2| {
                    let rel = P2::new(p.x - from.x, p.y - from.y);
                    let x = rel.dot(along);
                    ((x - roll.ends.0).abs() < RIM || (x - roll.ends.1).abs() < RIM)
                        && rel.dot(out).abs() < middle + RIM
                };
                stroke.ink != Ink::Outline || !(edge(a) && edge(b))
            });
        }
    }

    pub(crate) fn seen(&self, rollings: &[Rolling]) -> Vec<Stroke> {
        let Some(plane) = self.plane else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for roll in rollings {
            self.draw_one(roll, plane, &mut out);
        }
        out
    }
}
