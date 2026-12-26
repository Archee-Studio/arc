mod crown;
mod split;
#[cfg(test)]
#[path = "fastener.test.rs"]
mod tests;

use std::f64::consts::TAU;

use arc_design::{Node, Quantity, Value};
use arc_solid::{Body, Leaf, Outline, Pose, Shape, V3};

pub(super) use crown::align_view;
pub(super) use split::{Split, read as read_splits};

use super::detail::clipped;
use crate::camera::Camera;
use crate::flat::{Ink, P2, Path2, Stroke};
use crate::sight::{Plane, Trace};

const ABOVE: f64 = 0.02;
const FLAT: f64 = 1e-3;
const COAXIAL_TOL: f64 = 0.05;
const ARC_DEDUP_TOL: f64 = 0.05;
const FACE_TOL: f64 = 0.5;

#[derive(Clone, Debug)]
pub(super) struct Hex {
    pub(super) path: String,
    pub(super) pose: Pose,
    pub(super) length: f64,
    pub(super) across: f64,
    pub(super) corners: Vec<(f64, f64)>,
    pub(super) both: bool,
    pub(super) both_explicit: bool,
    pub(super) hinted: bool,
}

#[derive(Clone, Copy, Default)]
struct Inherited {
    hex: Option<f64>,
    hex_both: Option<bool>,
}

#[must_use]
pub fn regular_hex(outline: &Outline) -> Option<(f64, Vec<(f64, f64)>)> {
    let mut corners = Vec::with_capacity(6);
    for edge in outline.edges() {
        if edge.bulge.abs() > 1e-4 {
            return None;
        }
        corners.push(edge.a);
    }
    if corners.len() != 6 {
        return None;
    }
    let (cx, cy) = corners
        .iter()
        .fold((0.0, 0.0), |(sx, sy), (x, y)| (sx + x, sy + y));
    let (cx, cy) = (cx / 6.0, cy / 6.0);
    let radii: Vec<f64> = corners
        .iter()
        .map(|(x, y)| (x - cx).hypot(y - cy))
        .collect();
    let r0 = *radii.first()?;
    if !(r0.is_finite() && r0 > 0.5) {
        return None;
    }
    if radii.iter().any(|r| (r - r0).abs() > r0 * 0.015) {
        return None;
    }
    if cx.hypot(cy) > r0 * 0.05 {
        return None;
    }
    for ((x0, y0), (x1, y1)) in corners
        .iter()
        .copied()
        .zip(corners.iter().copied().cycle().skip(1))
    {
        let side = (x1 - x0).hypot(y1 - y0);
        if (side - r0).abs() > r0 * 0.025 {
            return None;
        }
    }
    Some((r0 * 3.0_f64.sqrt(), corners))
}

fn hint_hex(node: &Node) -> Option<f64> {
    node.hint("cad", "hex")
        .and_then(Value::number)
        .filter(|q| q.dims == Quantity::length(0.0).dims)
        .map(|q| q.base)
        .filter(|across| across.is_finite() && *across > 0.0)
}

fn read_one(node: &Node, inherited: Inherited) -> Option<Hex> {
    let piece = node.pieces.first()?;
    if piece.cut {
        return None;
    }
    let Shape::Extrude { outline, length } = &piece.shape else {
        return None;
    };
    if !(length.is_finite() && *length > 0.0) {
        return None;
    }
    let own_hint = hint_hex(node);
    let (across, corners, hinted) = if let Some(across) = own_hint {
        let corners: Vec<(f64, f64)> = outline.edges().map(|edge| edge.at(0.0)).collect();
        if corners.len() < 3 {
            return None;
        }
        (across, corners, true)
    } else {
        let (across, corners) = regular_hex(outline)?;
        let from_parent = inherited
            .hex
            .is_some_and(|want| (want - across).abs() <= across * 0.05);
        if !from_parent && (*length < across * 0.25 || *length > across * 1.25) {
            return None;
        }
        (across, corners, from_parent)
    };
    let explicit_both = node
        .hint("cad", "hex_both")
        .and_then(Value::flag)
        .or_else(|| hinted.then_some(inherited.hex_both).flatten());
    let both = explicit_both.unwrap_or_else(|| {
        !hinted && node.pieces.iter().any(|p| p.cut) && !node.pieces.iter().skip(1).any(|p| !p.cut)
    });
    Some(Hex {
        path: node.path.clone(),
        pose: piece.pose,
        length: *length,
        across,
        corners,
        both,
        both_explicit: explicit_both.is_some(),
        hinted,
    })
}

fn walk(node: &Node, poses: &[Pose], inherited: Inherited, out: &mut Vec<Hex>) {
    if let Some(hex) = read_one(node, inherited) {
        out.extend(poses.iter().map(|pose| Hex {
            pose: pose.then(&hex.pose),
            ..hex.clone()
        }));
    }
    let next_inherited = if node.pieces.is_empty() {
        Inherited {
            hex: hint_hex(node).or(inherited.hex),
            hex_both: node
                .hint("cad", "hex_both")
                .and_then(Value::flag)
                .or(inherited.hex_both),
        }
    } else {
        Inherited::default()
    };
    for child in &node.nodes {
        let placed: Vec<Pose> = poses
            .iter()
            .flat_map(|pose| child.poses.iter().map(|inner| pose.then(inner)))
            .collect();
        walk(child, &placed, next_inherited, out);
    }
}

pub(super) fn read(root: &Node) -> Vec<Hex> {
    let mut out = Vec::new();
    walk(root, &[Pose::default()], Inherited::default(), &mut out);
    out
}

pub(super) struct Sight<'a> {
    pub(super) bodies: &'a [Body],
    pub(super) keep: &'a [bool],
    pub(super) camera: Camera,
    pub(super) plane: Option<Plane>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum End {
    Start,
    Finish,
}

struct TurnFace {
    center: P2,
    r_max: f64,
    chamfer: Option<f64>,
    face_depth: f64,
    span: (f64, f64),
    thick: f64,
}

fn projected_bounds(bodies: &[Body], camera: &Camera) -> Vec<Option<[f64; 5]>> {
    bodies
        .iter()
        .map(|body| {
            let b = body.bounds()?;
            let mut r_lo = f64::INFINITY;
            let mut r_hi = f64::NEG_INFINITY;
            let mut u_lo = f64::INFINITY;
            let mut u_hi = f64::NEG_INFINITY;
            let mut t_hi = f64::NEG_INFINITY;
            for corner in b.corners() {
                let r = camera.right.dot(corner);
                let u = camera.up.dot(corner);
                let t = camera.toward.dot(corner);
                r_lo = r_lo.min(r);
                r_hi = r_hi.max(r);
                u_lo = u_lo.min(u);
                u_hi = u_hi.max(u);
                t_hi = t_hi.max(t);
            }
            let pad = 1e-4;
            Some([r_lo - pad, r_hi + pad, u_lo - pad, u_hi + pad, t_hi + pad])
        })
        .collect()
}

impl Sight<'_> {
    fn open_with(&self, p: V3, bounds: &[Option<[f64; 5]>]) -> bool {
        let toward = self.camera.toward;
        let pr = self.camera.right.dot(p);
        let pu = self.camera.up.dot(p);
        let pt = toward.dot(p);
        let room = self
            .plane
            .map_or(f64::INFINITY, |plane| toward.dot(plane.at - p));
        !self
            .bodies
            .iter()
            .zip(self.keep)
            .zip(bounds)
            .any(|((body, keep), box5)| {
                if let Some([r0, r1, u0, u1, t1]) = box5
                    && (pr < *r0 || pr > *r1 || pu < *u0 || pu > *u1 || pt > *t1)
                {
                    return false;
                }
                let until = if *keep { f64::INFINITY } else { room };
                let spans = body.spans(p, toward);
                spans.iter().any(|(a, b)| b.min(until) - a.max(0.0) > 1e-4)
            })
    }

    fn open(&self, p: V3) -> bool {
        let toward = self.camera.toward;
        let room = self
            .plane
            .map_or(f64::INFINITY, |plane| toward.dot(plane.at - p));
        !self.bodies.iter().zip(self.keep).any(|(body, keep)| {
            let until = if *keep { f64::INFINITY } else { room };
            let spans = body.spans(p, toward);
            spans.iter().any(|(a, b)| b.min(until) - a.max(0.0) > 1e-4)
        })
    }

    fn emit_ring(
        &self,
        ink: Ink,
        (center, radius, deep): (P2, f64, f64),
        bounds: &[Option<[f64; 5]>],
        seen: &mut Vec<(Ink, P2, f64)>,
        out: &mut Vec<Stroke>,
    ) {
        if !(radius.is_finite() && radius > 0.05) {
            return;
        }
        let dup = seen.iter().any(|(k, c, r)| {
            *k == ink && c.to(center) < ARC_DEDUP_TOL && (*r - radius).abs() < ARC_DEDUP_TOL
        });
        if dup {
            return;
        }
        seen.push((ink, center, radius));
        let Camera { right, up, toward } = self.camera;
        let held = |p: P2| {
            let flat = right * p.x + up * p.y;
            self.open_with(flat + toward * (deep - toward.dot(flat)), bounds)
        };
        let circle = Path2::Arc {
            center,
            radius,
            from: 0.0,
            sweep: TAU,
        };
        for path in clipped(&circle, &held) {
            out.push(Stroke { ink, path });
        }
    }

    fn face_circle(
        &self,
        hex: &Hex,
        z_pos: f64,
        bounds: &[Option<[f64; 5]>],
        seen: &mut Vec<(Ink, P2, f64)>,
        out: &mut Vec<Stroke>,
    ) {
        let center_3d = hex.pose.at + hex.pose.x * z_pos;
        let center = self.camera.flat(center_3d);
        let r = hex.across * 0.485;
        let deep = self.camera.toward.dot(center_3d) + ABOVE;
        self.emit_ring(Ink::Thin, (center, r, deep), bounds, seen, out);
    }

    fn turn_face(&self, leaf: &Leaf, axis: V3) -> Option<TurnFace> {
        let Shape::Turn { outline, sweep } = &leaf.shape else {
            return None;
        };
        if *sweep < TAU - 1e-3 {
            return None;
        }
        if leaf.pose.x.dot(self.camera.toward).abs() <= 1.0 - FLAT {
            return None;
        }
        let (low, high) = outline.bounds();
        let r_max = high.1;
        if !(low.0.is_finite() && high.0.is_finite() && r_max.is_finite() && r_max > 0.05) {
            return None;
        }
        let p0 = leaf.pose.apply(V3::X * low.0);
        let p1 = leaf.pose.apply(V3::X * high.0);
        let (d0, d1) = (self.camera.toward.dot(p0), self.camera.toward.dot(p1));
        let (x_face, face_depth) = if d0 >= d1 { (low.0, d0) } else { (high.0, d1) };
        let r_face = outline
            .vertices
            .iter()
            .filter(|v| (v.x - x_face).abs() < 1e-3)
            .map(|v| v.y)
            .fold(0.0_f64, f64::max);
        let chamfer = (r_face > 0.05 && r_face < r_max - 0.05).then_some(r_face);
        let (t0, t1) = (p0.dot(axis), p1.dot(axis));
        Some(TurnFace {
            center: self.camera.flat(leaf.pose.at),
            r_max,
            chamfer,
            face_depth,
            span: (t0.min(t1), t0.max(t1)),
            thick: (high.0 - low.0).abs(),
        })
    }

    fn collar_rings(
        &self,
        hex: &Hex,
        bounds: &[Option<[f64; 5]>],
        seen: &mut Vec<(Ink, P2, f64)>,
        out: &mut Vec<Stroke>,
    ) {
        let axis = hex.pose.x.unit();
        let hex_center = self.camera.flat(hex.pose.at);
        let t0 = hex.pose.at.dot(axis);
        let t1 = (hex.pose.at + axis * hex.length).dot(axis);
        let (h_lo, h_hi) = (t0.min(t1), t0.max(t1));
        for body in self.bodies {
            for leaf in body.leaves.iter().filter(|l| !l.cut && !l.fill) {
                let Some(face) = self.turn_face(leaf, axis) else {
                    continue;
                };
                if face.center.to(hex_center) > COAXIAL_TOL {
                    continue;
                }
                let gap = (face.span.0.max(h_lo) - face.span.1.min(h_hi)).max(0.0);
                if gap > hex.length * 0.5 + FACE_TOL || face.thick > hex.across * 1.5 {
                    continue;
                }
                if face.r_max <= hex.across * 0.485 + COAXIAL_TOL || face.r_max > hex.across {
                    continue;
                }
                let deep = face.face_depth + ABOVE;
                self.emit_ring(
                    Ink::Outline,
                    (face.center, face.r_max, deep),
                    bounds,
                    seen,
                    out,
                );
                if let Some(r_ch) = face.chamfer
                    && r_ch > hex.across * 0.485 + COAXIAL_TOL
                {
                    self.emit_ring(Ink::Thin, (face.center, r_ch, deep), bounds, seen, out);
                }
            }
        }
    }

    fn socket_chamfers(
        &self,
        bounds: &[Option<[f64; 5]>],
        seen: &mut Vec<(Ink, P2, f64)>,
        out: &mut Vec<Stroke>,
    ) {
        let toward = self.camera.toward;
        for body in self.bodies {
            for cut in body.leaves.iter().filter(|l| l.cut && !l.fill) {
                let Shape::Extrude { outline, length } = &cut.shape else {
                    continue;
                };
                if cut.pose.x.dot(toward).abs() <= 1.0 - FLAT {
                    continue;
                }
                if regular_hex(outline).is_none() {
                    continue;
                }
                let c0 = toward.dot(cut.pose.at);
                let c1 = toward.dot(cut.pose.at + cut.pose.x * *length);
                let cut_front = c0.max(c1);
                let cut_center = self.camera.flat(cut.pose.at);
                let axis = cut.pose.x.unit();
                for leaf in body.leaves.iter().filter(|l| !l.cut && !l.fill) {
                    let Some(face) = self.turn_face(leaf, axis) else {
                        continue;
                    };
                    if face.center.to(cut_center) > COAXIAL_TOL
                        || (face.face_depth - cut_front).abs() > FACE_TOL
                    {
                        continue;
                    }
                    let deep = face.face_depth + ABOVE;
                    self.emit_ring(
                        Ink::Outline,
                        (face.center, face.r_max, deep),
                        bounds,
                        seen,
                        out,
                    );
                    if let Some(r_ch) = face.chamfer {
                        self.emit_ring(Ink::Thin, (face.center, r_ch, deep), bounds, seen, out);
                    }
                }
            }
        }
    }

    fn side_chamfer(
        &self,
        hex: &Hex,
        end: End,
        bounds: &[Option<[f64; 5]>],
        out: &mut Vec<Stroke>,
    ) {
        let Some(dip) = crown::dip(hex.across, hex.length) else {
            return;
        };
        let Camera { right, up, toward } = self.camera;
        let axis = hex.pose.x;
        let side = toward.cross(axis);
        let side_len = side.x.hypot(side.y).hypot(side.z);
        if side_len < 1e-6 {
            return;
        }
        let side = side * (1.0 / side_len);
        let world: Vec<V3> = hex
            .corners
            .iter()
            .map(|(u, v)| hex.pose.y * *u + hex.pose.z * *v)
            .collect();
        let max_depth = world
            .iter()
            .map(|v| toward.dot(*v))
            .fold(f64::NEG_INFINITY, f64::max);
        if !max_depth.is_finite() {
            return;
        }
        let front_z = toward.dot(hex.pose.at) + max_depth + ABOVE;
        let held = |p: P2| {
            let flat = right * p.x + up * p.y;
            self.open_with(flat + toward * (front_z - toward.dot(flat)), bounds)
        };
        let pt = |x: f64, s: f64| self.camera.flat(hex.pose.at + axis * x + side * s);
        let (x_edge, inward) = match end {
            End::Finish => (hex.length, -1.0),
            End::Start => (0.0, 1.0),
        };
        let s_max = world
            .iter()
            .map(|v| side.dot(*v).abs())
            .fold(0.0_f64, f64::max);
        let x_seam = x_edge + inward * dip;
        for (a, b) in world
            .iter()
            .copied()
            .zip(world.iter().copied().cycle().skip(1))
        {
            let mid = (a + b) * 0.5;
            if toward.dot(mid) <= 1e-4 {
                continue;
            }
            let (sa, sb) = (side.dot(a), side.dot(b));
            let (s0, s1) = (sa.min(sb), sa.max(sb));
            let w = s1 - s0;
            if w < hex.across * 0.15 {
                continue;
            }
            let h = w * 0.5;
            let s_mid = f64::midpoint(s0, s1);
            let radius = h.mul_add(h, dip * dip) / (2.0 * dip);
            let center = pt(x_edge + inward * radius, s_mid);
            let Some(arc) = crown::arc(center, radius, pt(x_seam, s0), pt(x_seam, s1)) else {
                continue;
            };
            for path in clipped(&arc, &held) {
                out.push(Stroke {
                    ink: Ink::Outline,
                    path,
                });
            }
        }
        if let Some(s_top) = crown::bevel_top(hex.across, s_max, dip) {
            for sign in [-1.0_f64, 1.0] {
                let bevel = Path2::Line(pt(x_edge, sign * s_top), pt(x_seam, sign * s_max));
                for path in clipped(&bevel, &held) {
                    out.push(Stroke {
                        ink: Ink::Outline,
                        path,
                    });
                }
            }
        }
    }

    pub(super) fn apply_splits(
        &self,
        splits: &[Split],
        strokes: &mut Vec<Stroke>,
        traces: &[Trace],
    ) {
        split::apply(self, splits, strokes, traces);
    }

    pub(super) fn apply(&self, hexes: &[Hex], strokes: &mut Vec<Stroke>, traces: &[Trace]) {
        crown::apply(self, hexes, strokes, traces);
    }

    pub(super) fn seen(&self, hexes: &[Hex]) -> Vec<Stroke> {
        let toward = self.camera.toward;
        let bounds = projected_bounds(self.bodies, &self.camera);
        let mut out = Vec::new();
        let mut seen = Vec::new();
        for hex in hexes {
            if crown::cleared(self, hex) {
                continue;
            }
            let free = crown::free_end(self.bodies, hex);
            let dot = hex.pose.x.dot(toward);
            let both = crown::double_ended(self.bodies, hex);
            if dot.abs() > 1.0 - FLAT {
                let (visible, face_z) = if dot > 0.0 {
                    (End::Finish, hex.length)
                } else {
                    (End::Start, 0.0)
                };
                if both || visible == free {
                    self.face_circle(hex, face_z, &bounds, &mut seen, &mut out);
                }
                self.collar_rings(hex, &bounds, &mut seen, &mut out);
            } else if dot.abs() < FLAT {
                if both {
                    self.side_chamfer(hex, End::Start, &bounds, &mut out);
                    self.side_chamfer(hex, End::Finish, &bounds, &mut out);
                } else {
                    self.side_chamfer(hex, free, &bounds, &mut out);
                }
            }
        }
        self.socket_chamfers(&bounds, &mut seen, &mut out);
        out
    }
}
