use std::f64::consts::PI;

use arc_design::{Quantity, Value};

use super::geom::{DrawOp, HatchSpec, VertexSpec, angle_of, point2};
use crate::flat::{P2, Path2, Stroke};
use crate::section::Loop;

const MAX_COPIES: usize = 512;
const ARC_STEPS: u32 = 32;
const EPS: f64 = 1e-9;

#[derive(Clone, Copy, Debug)]
pub(super) struct Xform {
    pub(super) origin: P2,
    pub(super) ux: P2,
    pub(super) uy: P2,
}

impl Default for Xform {
    fn default() -> Self {
        Self {
            origin: P2::default(),
            ux: P2::new(1.0, 0.0),
            uy: P2::new(0.0, 1.0),
        }
    }
}

impl Xform {
    pub(super) fn apply(self, p: P2) -> P2 {
        P2::new(
            self.origin.x + p.x * self.ux.x + p.y * self.uy.x,
            self.origin.y + p.x * self.ux.y + p.y * self.uy.y,
        )
    }

    pub(super) fn vec(self, v: P2) -> P2 {
        P2::new(
            v.x * self.ux.x + v.y * self.uy.x,
            v.x * self.ux.y + v.y * self.uy.y,
        )
    }

    pub(super) fn then(self, inner: Self) -> Self {
        Self {
            origin: self.apply(inner.origin),
            ux: self.vec(inner.ux),
            uy: self.vec(inner.uy),
        }
    }

    pub(super) fn det(self) -> f64 {
        self.ux.x.mul_add(self.uy.y, -(self.ux.y * self.uy.x))
    }

    pub(super) fn shift(by: P2) -> Self {
        Self {
            origin: by,
            ..Self::default()
        }
    }

    pub(super) fn rotate(turn: f64) -> Self {
        let (s, c) = turn.sin_cos();
        Self {
            origin: P2::default(),
            ux: P2::new(c, s),
            uy: P2::new(-s, c),
        }
    }

    pub(super) fn flip_x() -> Self {
        Self {
            origin: P2::default(),
            ux: P2::new(-1.0, 0.0),
            uy: P2::new(0.0, 1.0),
        }
    }

    pub(super) fn flip_y() -> Self {
        Self {
            origin: P2::default(),
            ux: P2::new(1.0, 0.0),
            uy: P2::new(0.0, -1.0),
        }
    }

    pub(super) fn flip_both() -> Self {
        Self {
            origin: P2::default(),
            ux: P2::new(-1.0, 0.0),
            uy: P2::new(0.0, -1.0),
        }
    }
}

#[derive(Clone, Copy)]
pub(super) enum Ring {
    Open,
    Closed,
}

pub(super) fn fillet_ring(verts: &[VertexSpec], ring: Ring) -> (Loop, Vec<Path2>) {
    let close = matches!(ring, Ring::Closed);
    let n = verts.len();
    if n < 2 {
        return (Vec::new(), Vec::new());
    }
    let mut loop_pts: Loop = Vec::with_capacity(n * 2);
    let mut starts: Vec<P2> = Vec::with_capacity(n);
    let mut ends: Vec<P2> = Vec::with_capacity(n);
    let mut arcs: Vec<Option<Path2>> = Vec::with_capacity(n);
    for i in 0..n {
        let Some(curr) = verts.get(i) else {
            continue;
        };
        let has_corner = close || (i > 0 && i + 1 < n);
        if !has_corner || curr.r <= EPS || n < 3 {
            starts.push(curr.at);
            ends.push(curr.at);
            arcs.push(None);
            continue;
        }
        let (Some(prev), Some(next)) = (verts.get((i + n - 1) % n), verts.get((i + 1) % n)) else {
            starts.push(curr.at);
            ends.push(curr.at);
            arcs.push(None);
            continue;
        };
        let len1 = curr.at.to(prev.at);
        let len2 = curr.at.to(next.at);
        if len1 <= EPS || len2 <= EPS {
            starts.push(curr.at);
            ends.push(curr.at);
            arcs.push(None);
            continue;
        }
        let u1 = curr.at.way(prev.at);
        let u2 = curr.at.way(next.at);
        let theta = u1.dot(u2).clamp(-1.0, 1.0).acos();
        let half = theta * 0.5;
        if theta < 1e-4 || (PI - theta) < 1e-4 {
            starts.push(curr.at);
            ends.push(curr.at);
            arcs.push(None);
            continue;
        }
        let t = (curr.r / half.tan()).min(0.49 * len1.min(len2));
        let r_eff = t * half.tan();
        let p1 = curr.at.along(u1, t);
        let p2 = curr.at.along(u2, t);
        let bis = P2::new(u1.x + u2.x, u1.y + u2.y);
        let bis_len = bis.x.hypot(bis.y);
        if bis_len <= EPS {
            starts.push(curr.at);
            ends.push(curr.at);
            arcs.push(None);
            continue;
        }
        let center_dist = r_eff / half.sin();
        let center = curr
            .at
            .along(P2::new(bis.x / bis_len, bis.y / bis_len), center_dist);
        let cross = u1.x.mul_add(u2.y, -(u1.y * u2.x));
        let sweep_mag = PI - theta;
        let sweep = if cross < 0.0 { sweep_mag } else { -sweep_mag };
        let from = (p1.y - center.y).atan2(p1.x - center.x);
        starts.push(p1);
        ends.push(p2);
        arcs.push(Some(Path2::Arc {
            center,
            radius: r_eff,
            from,
            sweep,
        }));
    }
    let mut paths = Vec::new();
    for i in 0..n {
        let (Some(&s), Some(&e), Some(arc), Some(curr)) =
            (starts.get(i), ends.get(i), arcs.get(i), verts.get(i))
        else {
            continue;
        };
        if let Some(Path2::Arc { sweep, .. }) = arc {
            let bulge = (sweep * 0.25).tan();
            loop_pts.push((s, bulge));
            loop_pts.push((e, curr.bulge));
            if let Some(arc_path) = arc.clone() {
                paths.push(arc_path);
            }
        } else {
            loop_pts.push((s, curr.bulge));
        }
        if (i + 1 < n || close)
            && let Some(&ns) = starts.get((i + 1) % n)
            && e.to(ns) > EPS
        {
            let path = if curr.bulge.abs() > EPS {
                crate::flat::bow(e, ns, curr.bulge)
            } else {
                Path2::Line(e, ns)
            };
            paths.push(path);
        }
    }
    (loop_pts, paths)
}

pub(super) fn circle_loop(center: P2, radius: f64) -> Loop {
    vec![
        (P2::new(center.x + radius, center.y), 1.0),
        (P2::new(center.x - radius, center.y), 1.0),
    ]
}

pub(super) fn sample_loop(ring: &Loop) -> Vec<P2> {
    if ring.len() < 2 {
        return Vec::new();
    }
    let mut out = Vec::new();
    let n = ring.len();
    for i in 0..n {
        let (Some(&(a, bulge)), Some(&(b, _))) = (ring.get(i), ring.get((i + 1) % n)) else {
            continue;
        };
        if bulge.abs() <= EPS {
            out.push(a);
        } else {
            let piece = crate::flat::bow(a, b, bulge);
            for step in 0..ARC_STEPS {
                out.push(piece.at(f64::from(step) / f64::from(ARC_STEPS)));
            }
        }
    }
    out
}

fn xform_path(path: &Path2, xf: Xform) -> Path2 {
    let neg = xf.det() < 0.0;
    match path {
        Path2::Line(a, b) => Path2::Line(xf.apply(*a), xf.apply(*b)),
        Path2::Arc {
            center,
            radius,
            from,
            sweep,
        } => {
            let c = xf.apply(*center);
            let s = xf.apply(center.polar(*radius, *from));
            Path2::Arc {
                center: c,
                radius: *radius,
                from: (s.y - c.y).atan2(s.x - c.x),
                sweep: if neg { -*sweep } else { *sweep },
            }
        }
        Path2::Ellipse {
            center,
            major,
            ratio,
            from,
            sweep,
        } => Path2::Ellipse {
            center: xf.apply(*center),
            major: xf.vec(*major),
            ratio: *ratio,
            from: if neg { -*from } else { *from },
            sweep: if neg { -*sweep } else { *sweep },
        },
        Path2::Bend(pts) => Path2::Bend(
            pts.iter()
                .map(|(p, b)| (xf.apply(*p), if neg { -*b } else { *b }))
                .collect(),
        ),
        Path2::Poly(pts) => Path2::Poly(pts.iter().map(|p| xf.apply(*p)).collect()),
    }
}

fn xform_loop(ring: &Loop, xf: Xform) -> Loop {
    let n = ring.len();
    if n == 0 {
        return Vec::new();
    }
    if xf.det() >= 0.0 {
        return ring.iter().map(|(p, b)| (xf.apply(*p), *b)).collect();
    }
    let mut out = Vec::with_capacity(n);
    for i in (0..n).rev() {
        let Some(&(p, _)) = ring.get(i) else {
            continue;
        };
        let prev_bulge = ring.get((i + n - 1) % n).map_or(0.0, |(_, b)| *b);
        out.push((xf.apply(p), prev_bulge));
    }
    out
}

fn xform_hatch_turn(turn: f64, xf: Xform) -> f64 {
    let dir = xf.vec(P2::new(turn.cos(), turn.sin()));
    dir.y.atan2(dir.x)
}

fn point_in_poly(p: P2, poly: &[P2]) -> bool {
    let mut hit = false;
    let n = poly.len();
    for i in 0..n {
        let (Some(&a), Some(&b)) = (poly.get(i), poly.get((i + 1) % n)) else {
            continue;
        };
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x).mul_add((p.y - a.y) / (b.y - a.y), a.x) {
            hit = !hit;
        }
    }
    hit
}

fn clip_poly(subject: &[P2], clip: &[P2]) -> Vec<P2> {
    if subject.len() < 3 || clip.len() < 3 {
        return Vec::new();
    }
    let area2: f64 = (0..clip.len())
        .filter_map(|i| Some((clip.get(i)?, clip.get((i + 1) % clip.len())?)))
        .map(|(a, b)| a.x.mul_add(b.y, -(a.y * b.x)))
        .sum();
    let sign = if area2 >= 0.0 { 1.0 } else { -1.0 };
    let mut out = subject.to_vec();
    for i in 0..clip.len() {
        let (Some(&a), Some(&b)) = (clip.get(i), clip.get((i + 1) % clip.len())) else {
            continue;
        };
        let inside =
            |p: P2| sign * (b.x - a.x).mul_add(p.y - a.y, -((b.y - a.y) * (p.x - a.x))) >= -EPS;
        let hit = |p1: P2, p2: P2| -> P2 {
            let (dx1, dy1) = (p2.x - p1.x, p2.y - p1.y);
            let (dx2, dy2) = (b.x - a.x, b.y - a.y);
            let denom = dx1.mul_add(dy2, -(dy1 * dx2));
            if denom.abs() <= EPS {
                return p1;
            }
            let t = ((a.x - p1.x).mul_add(dy2, -((a.y - p1.y) * dx2)) / denom).clamp(0.0, 1.0);
            P2::new(p1.x + t * dx1, p1.y + t * dy1)
        };
        let input = std::mem::take(&mut out);
        let Some(mut prev) = input.last().copied() else {
            break;
        };
        let mut prev_in = inside(prev);
        for &curr in &input {
            let curr_in = inside(curr);
            if curr_in {
                if !prev_in {
                    out.push(hit(prev, curr));
                }
                out.push(curr);
            } else if prev_in {
                out.push(hit(prev, curr));
            }
            prev = curr;
            prev_in = curr_in;
        }
    }
    out
}

pub(super) fn clip_ops(ops: Vec<DrawOp>, clip: &[P2]) -> Vec<DrawOp> {
    if clip.len() < 3 {
        return ops;
    }
    let has = |p: P2| point_in_poly(p, clip);
    let mut out = Vec::with_capacity(ops.len());
    for op in ops {
        match op {
            DrawOp::Stroke { stroke, past } => {
                for path in super::super::detail::clipped(&stroke.path, &has) {
                    out.push(DrawOp::Stroke {
                        stroke: Stroke {
                            ink: stroke.ink,
                            path,
                        },
                        past,
                    });
                }
            }
            DrawOp::Mask(pts) => {
                let clipped = clip_poly(&pts, clip);
                if clipped.len() >= 3 {
                    out.push(DrawOp::Mask(clipped));
                }
            }
            DrawOp::Hatch { loops, spec } => {
                let mut kept = Vec::new();
                for ring in loops {
                    let poly = sample_loop(&ring);
                    let clipped = clip_poly(&poly, clip);
                    if clipped.len() >= 3 {
                        kept.push(clipped.into_iter().map(|p| (p, 0.0)).collect());
                    }
                }
                if !kept.is_empty() {
                    out.push(DrawOp::Hatch { loops: kept, spec });
                }
            }
        }
    }
    out
}

pub(super) fn transform_ops(ops: &[DrawOp], xf: Xform, out: &mut Vec<DrawOp>) {
    for op in ops {
        match op {
            DrawOp::Stroke { stroke, past } => out.push(DrawOp::Stroke {
                stroke: Stroke {
                    ink: stroke.ink,
                    path: xform_path(&stroke.path, xf),
                },
                past: *past,
            }),
            DrawOp::Mask(pts) => out.push(DrawOp::Mask(pts.iter().map(|p| xf.apply(*p)).collect())),
            DrawOp::Hatch { loops, spec } => out.push(DrawOp::Hatch {
                loops: loops.iter().map(|ring| xform_loop(ring, xf)).collect(),
                spec: HatchSpec {
                    turn: xform_hatch_turn(spec.turn, xf),
                    ..spec.clone()
                },
            }),
        }
    }
}

pub(super) fn copy_xforms(value: &Value) -> Vec<Xform> {
    let Some(spec) = value.field("copies") else {
        return vec![Xform::default()];
    };
    let raw = spec
        .field("count")
        .and_then(Value::number)
        .map_or(1.0, |q| q.base.round());
    let count = (0..MAX_COPIES)
        .take_while(|&i| f64::from(u16::try_from(i).unwrap_or(u16::MAX)) < raw)
        .count();
    if count == 0 {
        return Vec::new();
    }
    let step = spec.field("step").and_then(point2).unwrap_or_default();
    let turn = angle_of(spec.field("turn")).unwrap_or(0.0);
    let about = spec.field("about").and_then(point2).unwrap_or_default();
    (0..count)
        .map(|i| {
            let fi = f64::from(u16::try_from(i).unwrap_or(0));
            let shifted = Xform::shift(P2::new(step.x * fi, step.y * fi));
            if turn.abs() <= EPS {
                shifted
            } else {
                let rot = Xform::shift(about)
                    .then(Xform::rotate(turn * fi))
                    .then(Xform::shift(P2::new(-about.x, -about.y)));
                shifted.then(rot)
            }
        })
        .collect()
}

pub(super) fn mirror_xforms(value: &Value) -> Vec<Xform> {
    let Some(kind) = value.field("mirror").and_then(Value::text) else {
        return vec![Xform::default()];
    };
    match kind.to_ascii_lowercase().as_str() {
        "x" => vec![Xform::default(), Xform::flip_x()],
        "y" => vec![Xform::default(), Xform::flip_y()],
        _ => vec![
            Xform::default(),
            Xform::flip_x(),
            Xform::flip_y(),
            Xform::flip_both(),
        ],
    }
}

pub(super) fn item_xform(value: &Value) -> Xform {
    let at = value.field("at").and_then(point2).unwrap_or_default();
    let turn = value
        .field("turn")
        .and_then(Value::number)
        .and_then(Quantity::angle)
        .unwrap_or(0.0);
    let flip = match value.field("flip").and_then(Value::text) {
        Some(s) if s.eq_ignore_ascii_case("x") => Xform::flip_x(),
        Some(s) if s.eq_ignore_ascii_case("y") => Xform::flip_y(),
        _ => Xform::default(),
    };
    Xform::shift(at).then(Xform::rotate(turn)).then(flip)
}

#[cfg(test)]
#[path = "xform.test.rs"]
mod tests;
