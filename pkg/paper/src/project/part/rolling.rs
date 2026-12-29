use std::f64::consts::{FRAC_PI_2, TAU};

use crate::lower::{Node, Quantity, Value};
use arc_kernel::solid::{Body, Pose, Shape, V3};

pub(crate) use crate::ink::flat::{Ink, Path2, Stroke};
pub(crate) use crate::project::view::camera::Camera;
pub(crate) use crate::project::view::sight::Plane;

const ABOVE: f64 = 0.02;
const FLAT: f64 = 1e-3;
const ON_AXIS: f64 = 1.0;

const CENTER_EXT: f64 = 1.05;
const CAGE_RATIO: f64 = 0.92;
const END_RATIO: f64 = 0.94;

#[derive(Clone, Copy, Debug)]
struct TaperBox {
    x_mid: f64,
    r_mid: f64,
    length: f64,
    thick_l: f64,
    thick_s: f64,
}

#[derive(Clone, Copy, Debug)]
enum Kind {
    Ball(Option<f64>),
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
        thick_l,
        thick_s,
    })
}

fn read_one(node: &Node) -> Option<Rolling> {
    let text = node.hint("cad", "rolling").and_then(Value::text)?;
    let kind = match text {
        "ball" => Kind::Ball(read_angle(node)),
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

fn walk(node: &Node, poses: &[Pose], out: &mut Vec<Rolling>) {
    if let Some(roll) = read_one(node) {
        out.extend(poses.iter().map(|pose| Rolling {
            pose: pose.then(&roll.pose),
            ..roll.clone()
        }));
    }
    for child in &node.nodes {
        let placed: Vec<Pose> = poses
            .iter()
            .flat_map(|pose| child.poses.iter().map(|inner| pose.then(inner)))
            .collect();
        walk(child, &placed, out);
    }
}

pub(crate) fn read(root: &Node) -> Vec<Rolling> {
    let mut out = Vec::new();
    walk(root, &[Pose::default()], &mut out);
    out
}

pub(crate) struct Sight<'a> {
    pub(crate) bodies: &'a [Body],
    pub(crate) keep: &'a [bool],
    pub(crate) camera: Camera,
    pub(crate) plane: Option<Plane>,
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

    fn draw_one(&self, roll: &Rolling, plane: Plane, out: &mut Vec<Stroke>) {
        let axis = roll.pose.x;
        let toward = self.camera.toward;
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
                Kind::Ball(slope) => {
                    let ext = half_x.min(half_r) * 1.35;
                    let a0 = self.camera.flat(c - axis * ext);
                    let a1 = self.camera.flat(c + axis * ext);
                    let r0 = self.camera.flat(c - rad * ext);
                    let r1 = self.camera.flat(c + rad * ext);
                    out.push(Stroke {
                        ink: Ink::Center,
                        path: Path2::Line(a0, a1),
                    });
                    out.push(Stroke {
                        ink: Ink::Center,
                        path: Path2::Line(r0, r1),
                    });
                    if let Some(angle) = slope {
                        let contact_dir = (rad * (sign * angle.cos()) + axis * angle.sin()).unit();
                        let contact_ext = half_x.min(half_r) * 1.32;
                        let k0 = self.camera.flat(c - contact_dir * contact_ext);
                        let k1 = self.camera.flat(c + contact_dir * contact_ext);
                        out.push(Stroke {
                            ink: Ink::Thin,
                            path: Path2::Line(k0, k1),
                        });
                    }
                }
                Kind::Taper(slope, shape) => {
                    let (sin_s, cos_s) = slope.sin_cos();
                    let cos_safe = cos_s.max(0.2);
                    let dir = (axis * cos_s - rad * (sign * sin_s)).unit();
                    let perp = (rad * (sign * cos_s) + axis * sin_s).unit();
                    if let Some(tbox) = shape {
                        let rc = roll.pose.at + axis * tbox.x_mid + rad * (sign * tbox.r_mid);
                        let half_l = tbox.length * 0.5;
                        let span = half_l * CENTER_EXT;
                        let p0 = self.camera.flat(rc - dir * span);
                        let p1 = self.camera.flat(rc + dir * span);
                        out.push(Stroke {
                            ink: Ink::Center,
                            path: Path2::Line(p0, p1),
                        });
                        let half_w = 0.5 * CAGE_RATIO;
                        let cage_l = tbox.thick_l * half_w;
                        let cage_s = tbox.thick_s * half_w;
                        let w_far = 0.5 * (1.0 + END_RATIO);
                        let w_near = 0.5 * (1.0 - END_RATIO);
                        let cage_0 = cage_l * w_far + cage_s * w_near;
                        let cage_1 = cage_l * w_near + cage_s * w_far;
                        let s_end = half_l * END_RATIO;
                        for side_sign in [-1.0, 1.0] {
                            let c0 = self
                                .camera
                                .flat(rc - dir * s_end + perp * (side_sign * cage_0));
                            let c1 = self
                                .camera
                                .flat(rc + dir * s_end + perp * (side_sign * cage_1));
                            out.push(Stroke {
                                ink: Ink::Thin,
                                path: Path2::Line(c0, c1),
                            });
                        }
                    } else {
                        let raw = span_r - len_x * slope.tan();
                        let cos_2s = (2.0 * slope).cos();
                        let thick = if raw > 0.0 && cos_2s > 0.1 {
                            (raw * cos_s / cos_2s).min(span_r * 0.85)
                        } else {
                            span_r * 0.32 * cos_s
                        };
                        let cage = (thick * 0.5) * CAGE_RATIO;
                        let max_x = half_x * END_RATIO;
                        let max_r = half_r * END_RATIO;
                        let limit_x = (max_x - cage * sin_s).max(0.0) / cos_safe;
                        let limit_r = if sin_s > 1e-4 {
                            (max_r - cage * cos_s).max(0.0) / sin_s
                        } else {
                            limit_x
                        };
                        let half_len = limit_x.min(limit_r).max(0.0);
                        let span = half_len * CENTER_EXT;
                        let p0 = self.camera.flat(c - dir * span);
                        let p1 = self.camera.flat(c + dir * span);
                        out.push(Stroke {
                            ink: Ink::Center,
                            path: Path2::Line(p0, p1),
                        });
                        let c0_lo = self.camera.flat(c - dir * half_len - perp * cage);
                        let c1_lo = self.camera.flat(c + dir * half_len - perp * cage);
                        let c1_hi = self.camera.flat(c + dir * half_len + perp * cage);
                        let c0_hi = self.camera.flat(c - dir * half_len + perp * cage);
                        for (a, b) in [
                            (c0_lo, c1_lo),
                            (c1_lo, c1_hi),
                            (c1_hi, c0_hi),
                            (c0_hi, c0_lo),
                        ] {
                            out.push(Stroke {
                                ink: Ink::Thin,
                                path: Path2::Line(a, b),
                            });
                        }
                    }
                }
                Kind::Cylinder => {
                    let ax = half_x * 1.28;
                    let rx = half_r * 1.25;
                    let a0 = self.camera.flat(c - axis * ax);
                    let a1 = self.camera.flat(c + axis * ax);
                    let r0 = self.camera.flat(c - rad * rx);
                    let r1 = self.camera.flat(c + rad * rx);
                    out.push(Stroke {
                        ink: Ink::Center,
                        path: Path2::Line(a0, a1),
                    });
                    out.push(Stroke {
                        ink: Ink::Center,
                        path: Path2::Line(r0, r1),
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
                    let push_clipped = |a: crate::ink::flat::P2, b: crate::ink::flat::P2, out: &mut Vec<Stroke>| {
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
