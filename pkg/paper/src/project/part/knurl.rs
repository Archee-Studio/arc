use std::slice::from_ref;
use std::sync::Arc;

use arc_kernel::solid::{Body, Curve, Pose, Shape, V3};
use arc_machine::{Node, Quantity, Value};

use crate::ink::apart::APART;
pub(crate) use crate::ink::flat::{Ink, P2, Path2, Stroke};
pub(crate) use crate::project::view::camera::Camera;
pub(crate) use crate::project::view::detail::clipped;
pub(crate) use crate::project::view::sight::{Plane, Seen, project};

const ABOVE: f64 = 0.01;
const MAX_TILT: f64 = 0.94;
const DEF_PITCH: f64 = 0.9;
const MIN_PITCH: f64 = 0.25;
const MIN_PAPER_PITCH: f64 = 2.0 * APART;
const MAX_STEPS: i32 = 20;
const INSET: f64 = 0.996;
const RIM: f64 = 0.1;
const TWIN: f64 = 0.3;
const ANGLE: f64 = std::f64::consts::FRAC_PI_4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Diamond,
    Straight,
}

#[derive(Clone, Debug)]
pub(crate) struct Knurl {
    path: String,
    pose: Pose,
    ends: (f64, f64),
    r: f64,
    kind: Kind,
    pitch: f64,
}

fn parse(v: &Value) -> Option<(Kind, f64)> {
    match v {
        Value::Flag(true) => Some((Kind::Diamond, DEF_PITCH)),
        Value::Text(t) if t == "diamond" => Some((Kind::Diamond, DEF_PITCH)),
        Value::Text(t) if t == "straight" => Some((Kind::Straight, DEF_PITCH)),
        Value::Record(_) => {
            let kind = match v.field("kind").and_then(Value::text) {
                None | Some("diamond") => Kind::Diamond,
                Some("straight") => Kind::Straight,
                _ => return None,
            };
            let pitch = match v.field("pitch") {
                None => DEF_PITCH,
                Some(raw) => raw
                    .number()
                    .filter(|q| q.dims == Quantity::length(0.0).dims)
                    .map(|q| q.base)
                    .filter(|p| p.is_finite() && *p > 0.0)?,
            };
            Some((kind, pitch))
        }
        _ => None,
    }
}

fn band(outline: &arc_kernel::solid::Outline, r: f64, fallback: (f64, f64)) -> (f64, f64) {
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for edge in outline.edges() {
        if edge.bulge.abs() < 1e-4 && (edge.a.1 - r).abs() < 1e-3 && (edge.b.1 - r).abs() < 1e-3 {
            lo = lo.min(edge.a.0.min(edge.b.0));
            hi = hi.max(edge.a.0.max(edge.b.0));
        }
    }
    if lo.is_finite() && hi.is_finite() && hi - lo > 1e-3 {
        (lo, hi)
    } else {
        fallback
    }
}

fn walk(node: &Node, poses: &[Pose], out: &mut Vec<Knurl>) {
    if let Some((kind, pitch)) = node.hint("cad", "knurl").and_then(parse) {
        for p in node.pieces.iter().filter(|p| !p.cut) {
            if let Shape::Turn { outline, .. } = &p.shape {
                let (lo, hi) = outline.bounds();
                let ok = lo.0.is_finite() && hi.0.is_finite() && hi.1.is_finite();
                if ok && hi.0 > lo.0 && hi.1 > 0.0 {
                    let ends = band(outline, hi.1, (lo.0, hi.0));
                    out.extend(poses.iter().map(|pose| Knurl {
                        path: node.path.clone(),
                        pose: pose.then(&p.pose),
                        ends,
                        r: hi.1,
                        kind,
                        pitch,
                    }));
                }
            }
        }
    }
    for c in &node.nodes {
        let next: Vec<Pose> = poses
            .iter()
            .flat_map(|p| c.poses.iter().map(|q| p.then(q)))
            .collect();
        walk(c, &next, out);
    }
}

pub(crate) fn read(root: &Node) -> Vec<Knurl> {
    let mut out = Vec::new();
    walk(root, &[Pose::default()], &mut out);
    out
}

fn clears(k: &Knurl, p: Plane) -> bool {
    let (lo, hi) = (k.ends.0.min(k.ends.1), k.ends.0.max(k.ends.1));
    let d0 = p.toward.dot(k.pose.at + k.pose.x * lo - p.at);
    let d1 = p.toward.dot(k.pose.at + k.pose.x * hi - p.at);
    let rad = k.r * p.toward.dot(k.pose.y).hypot(p.toward.dot(k.pose.z));
    d0.min(d1) - rad > -1e-6
}

fn below(k: &Knurl, p: Plane) -> bool {
    clears(k, p.back())
}

fn clip_diag(hx: f64, hy: f64, m: f64, c: f64) -> Option<(f64, f64, f64, f64)> {
    let (ua, ub) = ((-hy - c) / m, (hy - c) / m);
    let (u0, u1) = ((-hx).max(ua.min(ub)), hx.min(ua.max(ub)));
    (u1 - u0 > 1e-4).then_some((u0, m.mul_add(u0, c), u1, m.mul_add(u1, c)))
}

fn sym(step: f64, limit: f64, mut f: impl FnMut(f64)) {
    for i in 0..=MAX_STEPS {
        let v = f64::from(i) * step;
        if v >= limit {
            break;
        }
        if i == 0 {
            f(0.0);
        } else {
            f(-v);
            f(v);
        }
    }
}

fn drawn(own: &Stroke, strokes: &[Stroke]) -> bool {
    let near =
        |p: P2, path: &Path2| (0..=64).any(|step| path.at(f64::from(step) / 64.0).to(p) < TWIN);
    let mut outlines = strokes.iter().filter(|stroke| stroke.ink == Ink::Outline);
    outlines.any(|other| {
        [0.3, 0.5, 0.7]
            .iter()
            .all(|t| near(own.path.at(*t), &other.path))
    })
}

impl Knurl {
    pub(crate) fn selected(&self, bodies: &[Body], unmasked: &[bool]) -> bool {
        let exact = |b: &Body| {
            b.leaves
                .iter()
                .any(|l| l.path == self.path && (l.pose.at - self.pose.at).size() < 1e-3)
        };
        let has_exact = bodies.iter().any(exact);
        let held = |b: &Body| {
            if has_exact {
                exact(b)
            } else {
                b.leaves.iter().any(|l| l.path == self.path)
            }
        };
        bodies
            .iter()
            .zip(unmasked)
            .any(|(body, flag)| *flag && held(body))
    }
}

pub(crate) struct Sight<'a> {
    pub(crate) bodies: &'a [Body],
    pub(crate) keep: &'a [bool],
    pub(crate) camera: Camera,
    pub(crate) plane: Option<Plane>,
    pub(crate) scale: f64,
}

impl Sight<'_> {
    fn open(&self, p: V3) -> bool {
        let t = self.camera.toward;
        let room = self.plane.map_or(f64::INFINITY, |pl| t.dot(pl.at - p));
        !self.bodies.iter().zip(self.keep).any(|(b, keep)| {
            let until = if *keep { f64::INFINITY } else { room };
            b.spans(p, t)
                .iter()
                .any(|(a, c)| c.min(until) - a.max(0.0) > 1e-5)
        })
    }

    fn shut(&self, k: &Knurl) -> bool {
        let Some(plane) = self.plane else {
            return false;
        };
        let exact = |b: &Body| {
            b.leaves
                .iter()
                .any(|l| l.path == k.path && (l.pose.at - k.pose.at).size() < 1e-3)
        };
        let has_exact = self.bodies.iter().any(exact);
        let owned = |b: &Body| {
            if has_exact {
                exact(b)
            } else {
                b.leaves.iter().any(|l| l.path == k.path)
            }
        };
        if self.bodies.iter().zip(self.keep).any(|(b, keep)| *keep && owned(b)) {
            return false;
        }
        if clears(k, plane) {
            return true;
        }
        if below(k, plane) {
            return false;
        }
        self.bodies.iter().zip(self.keep).any(|(b, keep)| !keep && owned(b))
    }

    fn emit_one(&self, k: &Knurl, out: &mut Vec<Stroke>) {
        let Camera { right, up, toward } = self.camera;
        let axis = k.pose.x;
        let d = axis.dot(toward);
        if d.abs() >= MAX_TILT || self.shut(k) {
            return;
        }
        let proj = axis - toward * d;
        let sin_t = proj.x.hypot(proj.y).hypot(proj.z);
        let (lo, hi) = (k.ends.0.min(k.ends.1), k.ends.0.max(k.ends.1));
        if sin_t < 1e-6 || hi - lo <= 1e-3 {
            return;
        }
        let along = proj * (1.0 / sin_t);
        let raw = toward.cross(along);
        let len = raw.x.hypot(raw.y).hypot(raw.z);
        if len < 1e-6 {
            return;
        }
        let (side, core) = (raw * (1.0 / len), k.pose.at);
        let cardinal = toward.x.abs().max(toward.y.abs()).max(toward.z.abs()) > 1.0 - 1e-6;
        let straight_ends = k.kind == Kind::Diamond
            && (d.abs() < 1e-3 || (cardinal && d.abs() < 0.7 && hi - lo >= 2.0 * k.r));
        let (lo_p, hi_p) = (lo * sin_t, hi * sin_t);
        let u_lo = if straight_ends {
            lo_p
        } else {
            d.max(0.0).mul_add(-k.r, lo_p)
        };
        let u_hi = if straight_ends {
            hi_p
        } else {
            (-d).max(0.0).mul_add(k.r, hi_p)
        };
        let (hx, mid, hy) = ((u_hi - u_lo) * 0.5, f64::midpoint(u_lo, u_hi), k.r * INSET);
        let held = |p: P2, slack: f64| {
            let flat = right * p.x + up * p.y;
            let rel = flat - core;
            let (u, y) = (rel.dot(along), rel.dot(side));
            let rise = k.r.mul_add(k.r, -(y * y));
            if rise <= 0.0 {
                return false;
            }
            let zc = rise.sqrt();
            let x = zc.mul_add(d, u) / sin_t;
            let deep = x.mul_add(d, zc.mul_add(sin_t, toward.dot(core))) + ABOVE;
            let in_band = if straight_ends {
                (lo_p - slack..=hi_p + slack).contains(&u)
            } else {
                (lo - slack..=hi + slack).contains(&x)
            };
            in_band && self.open(flat + toward * (deep - toward.dot(flat)))
        };
        let mut emit = |ink, u0, y0, u1, y1| {
            let a = self.camera.flat(core + along * u0 + side * y0);
            let b = self.camera.flat(core + along * u1 + side * y1);
            out.extend(
                clipped(&Path2::Line(a, b), &|p| held(p, 1e-6))
                    .into_iter()
                    .map(|path| Stroke { ink, path }),
            );
        };
        let cap = f64::from(MAX_STEPS);
        let scale = if self.scale.is_finite() && self.scale > 0.0 {
            self.scale
        } else {
            1.0
        };
        let floor_pitch = MIN_PITCH.max(MIN_PAPER_PITCH / scale);
        match k.kind {
            Kind::Straight => {
                let pitch = k.pitch.max(floor_pitch).max((2.0 * hy) / cap);
                let mut draw = |y: f64| {
                    let shift = k.r.mul_add(k.r, -(y * y)).max(0.0).sqrt() * d;
                    emit(Ink::Thin, lo_p - shift, y, hi_p - shift, y);
                };
                if pitch >= hy {
                    draw(-0.5 * hy);
                    draw(0.5 * hy);
                } else {
                    sym(pitch, hy, draw);
                }
            }
            Kind::Diamond => {
                let (s, c) = ANGLE.sin_cos();
                let tan = s / c;
                let pitch = k
                    .pitch
                    .max(floor_pitch)
                    .max((2.0 * hy).mul_add(c, 2.0 * hx * s) / cap);
                let (step, max_c) = (pitch / c, tan.mul_add(hx, hy));
                for sign in [-1.0, 1.0] {
                    let slope = sign * tan;
                    sym(step, max_c, |off| {
                        if let Some((u0, y0, u1, y1)) = clip_diag(hx, hy, slope, off) {
                            emit(Ink::Thin, mid + u0, y0, mid + u1, y1);
                        }
                    });
                }
                if straight_ends {
                    emit(Ink::Outline, lo_p, -hy, lo_p, hy);
                    emit(Ink::Outline, hi_p, -hy, hi_p, hy);
                } else {
                    let front = (toward - axis * d) * (k.r / sin_t);
                    for end in [lo, hi] {
                        let rim = Curve::Arc {
                            center: core + axis * end,
                            u: side * k.r,
                            v: front,
                            sweep: std::f64::consts::PI,
                        };
                        let path = project(&rim, &self.camera, 0.0, 1.0);
                        let parts =
                            path.map_or_else(Vec::new, |path| clipped(&path, &|p| held(p, RIM)));
                        out.extend(parts.into_iter().map(|path| Stroke {
                            ink: Ink::Outline,
                            path,
                        }));
                    }
                }
            }
        }
    }

    fn owner(&self, k: &Knurl) -> Option<&Body> {
        let on = |b: &&Body, far: f64| {
            b.leaves
                .iter()
                .any(|l| l.path == k.path && (l.pose.at - k.pose.at).size() < far)
        };
        let find = |far| self.bodies.iter().find(|b| on(b, far));
        find(1e-3).or_else(|| find(f64::INFINITY))
    }

    pub(crate) fn add(&self, knurls: &[Knurl], seen: &mut Seen) {
        for k in knurls {
            let mut strokes = self.seen(from_ref(k));
            strokes.retain(|own| {
                own.ink != Ink::Outline
                    || matches!(own.path, Path2::Line(..))
                    || !drawn(own, &seen.strokes)
            });
            if let Some(body) = self.owner(k) {
                let name: Arc<str> = body.path.as_str().into();
                seen.traces
                    .extend(strokes.iter().map(|s| (Arc::clone(&name), s.path.clone())));
            }
            seen.strokes.extend(strokes);
        }
    }

    fn seen(&self, knurls: &[Knurl]) -> Vec<Stroke> {
        let mut out = Vec::new();
        for k in knurls {
            self.emit_one(k, &mut out);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tilted_band(len: f64, r: f64) -> Vec<Stroke> {
        let angle = std::f64::consts::FRAC_PI_6;
        let (s, c) = angle.sin_cos();
        let knurl = Knurl {
            path: "rod".to_owned(),
            pose: Pose {
                at: V3::default(),
                x: V3::new(c, 0.0, s),
                y: V3::new(0.0, 1.0, 0.0),
                z: V3::new(-s, 0.0, c),
            },
            ends: (0.0, len),
            r,
            kind: Kind::Diamond,
            pitch: DEF_PITCH,
        };
        let sight = Sight {
            bodies: &[],
            keep: &[],
            camera: Camera::named("top").unwrap_or(Camera {
                right: V3::X,
                up: V3::Y,
                toward: -V3::Z,
            }),
            plane: None,
            scale: 1.0,
        };
        sight.seen(&[knurl])
    }

    #[test]
    fn slender_tilted_diamond_knurl_has_straight_cross_ends_in_plan() {
        let strokes = tilted_band(24.0, 4.0);
        let rims: Vec<&Stroke> = strokes.iter().filter(|s| s.ink == Ink::Outline).collect();
        assert_eq!(rims.len(), 2);
        assert!(rims.iter().all(|s| matches!(s.path, Path2::Line(..))));
    }

    #[test]
    fn short_tilted_diamond_knob_keeps_curved_ends() {
        let strokes = tilted_band(6.0, 8.0);
        let rims: Vec<&Stroke> = strokes.iter().filter(|s| s.ink == Ink::Outline).collect();
        assert!(!rims.is_empty());
        assert!(rims.iter().all(|s| !matches!(s.path, Path2::Line(..))));
    }

    #[test]
    fn kept_part_above_section_plane_is_not_shut() {
        let outline = arc_kernel::solid::Outline::polygon(&[
            (0.0, 0.0),
            (5.0, 0.0),
            (5.0, 9.0),
            (0.0, 9.0),
        ]);
        let body = Body {
            path: "dipstick.knob".to_owned(),
            leaves: vec![arc_kernel::solid::Leaf::new(
                "dipstick.knob",
                Shape::Turn {
                    outline,
                    sweep: std::f64::consts::TAU,
                },
                Pose::default(),
            )],
        };
        let knurl = Knurl {
            path: "dipstick.knob".to_owned(),
            pose: Pose::default(),
            ends: (0.0, 5.0),
            r: 9.0,
            kind: Kind::Diamond,
            pitch: DEF_PITCH,
        };
        let plane = Some(Plane {
            at: V3::new(0.0, 0.0, -20.0),
            toward: V3::Z,
        });
        let camera = Camera::named("top").unwrap_or(Camera {
            right: V3::X,
            up: V3::Y,
            toward: -V3::Z,
        });
        let kept = Sight {
            bodies: from_ref(&body),
            keep: &[true],
            camera,
            plane,
            scale: 1.0,
        };
        let cut = Sight {
            bodies: from_ref(&body),
            keep: &[false],
            camera,
            plane,
            scale: 1.0,
        };
        assert!(!kept.shut(&knurl));
        assert!(cut.shut(&knurl));
    }
}
