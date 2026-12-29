use std::f64::consts::{PI, TAU};

use arc_kernel::solid::{Body, Shape, V3};

pub(crate) use crate::ink::flat::{Ink, P2, Path2, Stroke};
use crate::project::part::fastener::{End, FLAT, Hex, Sight};
pub(crate) use crate::project::view::camera::Camera;
pub(crate) use crate::project::view::sight::Trace;

pub(crate) const MID_RADIUS_FACTOR: f64 = 0.94;
const DIP_LIMIT_FACTOR: f64 = 0.28;
const EDGE_TOL: f64 = 1e-3;
const FREE_END_TOL: f64 = 0.1;

pub(crate) fn dip(across: f64, length: f64) -> Option<f64> {
    if !(across.is_finite() && across > 0.0 && length.is_finite() && length > 0.0) {
        return None;
    }
    let half_mid = across / (2.0 * 3.0_f64.sqrt());
    let r_mid = across * MID_RADIUS_FACTOR;
    let rad = r_mid.mul_add(r_mid, -(half_mid * half_mid));
    if !(rad.is_finite() && rad >= 0.0) {
        return None;
    }
    let depth = (r_mid - rad.sqrt()).min(length * DIP_LIMIT_FACTOR);
    (depth.is_finite() && depth > 1e-6).then_some(depth)
}

pub(crate) fn bevel_top(across: f64, s_max: f64, dip: f64) -> Option<f64> {
    if s_max <= across * 0.5 + EDGE_TOL {
        return None;
    }
    let run = dip * 3.0_f64.sqrt();
    let s_top = (s_max - run).max(across * 0.45);
    (s_max - s_top > 1e-4).then_some(s_top)
}

pub(crate) fn arc(center: P2, radius: f64, start: P2, end: P2) -> Option<Path2> {
    if !(radius.is_finite() && radius > 0.0) {
        return None;
    }
    let a0 = (start.y - center.y).atan2(start.x - center.x);
    let a1 = (end.y - center.y).atan2(end.x - center.x);
    let raw = (a1 - a0 + PI).rem_euclid(TAU) - PI;
    if !(raw.is_finite() && raw.abs() > 1e-6) {
        return None;
    }
    let (from, sweep) = if raw < 0.0 {
        (a0 + raw, -raw)
    } else {
        (a0, raw)
    };
    Some(Path2::Arc {
        center,
        radius,
        from,
        sweep,
    })
}

fn owner_leaf<'a>(bodies: &'a [Body], hex: &Hex) -> Option<(&'a Body, usize)> {
    bodies.iter().find_map(|body| {
        body.leaves
            .iter()
            .position(|l| {
                !l.cut && l.path == hex.path && (l.pose.at - hex.pose.at).size() < EDGE_TOL
            })
            .map(|idx| (body, idx))
    })
}

pub(crate) fn double_ended(bodies: &[Body], hex: &Hex) -> bool {
    if hex.both_explicit {
        return hex.both;
    }
    if hex.both {
        return true;
    }
    let Some((owner, hex_idx)) = owner_leaf(bodies, hex) else {
        return false;
    };
    let axis = hex.pose.x.unit();
    let mut through_bore = false;
    for (idx, leaf) in owner.leaves.iter().enumerate() {
        if idx == hex_idx || leaf.fill {
            continue;
        }
        if !leaf.cut {
            return false;
        }
        let Shape::Turn { outline, sweep } = &leaf.shape else {
            continue;
        };
        if *sweep < TAU - EDGE_TOL || leaf.pose.x.unit().dot(axis).abs() < 1.0 - EDGE_TOL {
            continue;
        }
        let delta = leaf.pose.at - hex.pose.at;
        if (delta - axis * delta.dot(axis)).size() >= 0.05 {
            continue;
        }
        let (low, high) = outline.bounds();
        let a = (leaf.pose.apply(V3::X * low.0) - hex.pose.at).dot(axis);
        let b = (leaf.pose.apply(V3::X * high.0) - hex.pose.at).dot(axis);
        if a.min(b) <= FREE_END_TOL && a.max(b) >= hex.length - FREE_END_TOL {
            through_bore = true;
        }
    }
    through_bore
}

pub(crate) fn free_end(bodies: &[Body], hex: &Hex) -> Option<End> {
    let Some((owner, hex_idx)) = owner_leaf(bodies, hex) else {
        return Some(End::Start);
    };
    let axis = hex.pose.x.unit();
    let uy = hex.pose.y.unit();
    let uz = hex.pose.z.unit();
    let r_hex = hex.across / 3.0_f64.sqrt();
    let mut touches_start = false;
    let mut touches_finish = false;
    for (idx, leaf) in owner.leaves.iter().enumerate() {
        if idx == hex_idx || leaf.cut || leaf.fill {
            continue;
        }
        let bounds = leaf.shape.bounds();
        let (mut x_lo, mut x_hi) = (f64::INFINITY, f64::NEG_INFINITY);
        let (mut y_lo, mut y_hi) = (f64::INFINITY, f64::NEG_INFINITY);
        let (mut z_lo, mut z_hi) = (f64::INFINITY, f64::NEG_INFINITY);
        for x in [bounds.low.x, bounds.high.x] {
            for y in [bounds.low.y, bounds.high.y] {
                for z in [bounds.low.z, bounds.high.z] {
                    let rel = leaf.pose.apply(V3::new(x, y, z)) - hex.pose.at;
                    let lx = rel.dot(axis);
                    let ly = rel.dot(uy);
                    let lz = rel.dot(uz);
                    x_lo = x_lo.min(lx);
                    x_hi = x_hi.max(lx);
                    y_lo = y_lo.min(ly);
                    y_hi = y_hi.max(ly);
                    z_lo = z_lo.min(lz);
                    z_hi = z_hi.max(lz);
                }
            }
        }
        if y_hi < -r_hex - FREE_END_TOL
            || y_lo > r_hex + FREE_END_TOL
            || z_hi < -r_hex - FREE_END_TOL
            || z_lo > r_hex + FREE_END_TOL
        {
            continue;
        }
        if x_lo <= FREE_END_TOL && x_hi >= -FREE_END_TOL {
            touches_start = true;
        }
        if x_lo <= hex.length + FREE_END_TOL && x_hi >= hex.length - FREE_END_TOL {
            touches_finish = true;
        }
    }
    match (touches_start, touches_finish) {
        (true, true) => None,
        (true, false) => Some(End::Finish),
        _ => Some(End::Start),
    }
}

fn owner_path<'a>(sight: &'a Sight<'a>, hex: &Hex) -> Option<&'a str> {
    owner_leaf(sight.bodies, hex).map(|(b, _)| b.path.as_str())
}

pub(crate) fn cleared(sight: &Sight<'_>, hex: &Hex) -> bool {
    let Some(plane) = sight.plane else {
        return false;
    };
    let ahead = |p: V3| plane.toward.dot(p - plane.at) > EDGE_TOL;
    let touched = hex.corners.iter().any(|(u, v)| {
        let base = hex.pose.at + hex.pose.y * *u + hex.pose.z * *v;
        ahead(base) || ahead(base + hex.pose.x * hex.length)
    });
    if !touched {
        return false;
    }
    !sight.bodies.iter().zip(sight.keep).any(|(b, keep)| {
        *keep
            && b.leaves.iter().any(|l| {
                !l.cut && l.path == hex.path && (l.pose.at - hex.pose.at).size() < EDGE_TOL
            })
    })
}

fn trim_end(
    hex: &Hex,
    end: End,
    camera: &Camera,
    owner: &str,
    strokes: &mut [Stroke],
    traces: &[Trace],
    dropped: &mut [bool],
) {
    let Some(dip) = dip(hex.across, hex.length) else {
        return;
    };
    let axis = hex.pose.x;
    let side = camera.toward.cross(axis);
    let side_len = side.size();
    if side_len < 1e-6 {
        return;
    }
    let side = side * (1.0 / side_len);
    let o2 = camera.flat(hex.pose.at);
    let a2 = camera.flat(hex.pose.at + axis);
    let s2 = camera.flat(hex.pose.at + side);
    let axis_2d = P2::new(a2.x - o2.x, a2.y - o2.y);
    let side_2d = P2::new(s2.x - o2.x, s2.y - o2.y);
    let s_max = hex
        .corners
        .iter()
        .map(|(u, v)| side.dot(hex.pose.y * *u + hex.pose.z * *v).abs())
        .fold(0.0_f64, f64::max);
    let bevel = bevel_top(hex.across, s_max, dip);
    let (x_edge, inward) = match end {
        End::Finish => (hex.length, -1.0),
        End::Start => (0.0, 1.0),
    };
    let pt = |x: f64, s: f64| camera.flat(hex.pose.at + axis * x + side * s);
    let proj = |p: P2| {
        let rel = P2::new(p.x - o2.x, p.y - o2.y);
        (rel.dot(axis_2d), rel.dot(side_2d))
    };
    for (idx, stroke) in strokes.iter_mut().enumerate() {
        if dropped.get(idx).copied().unwrap_or(true)
            || traces
                .get(idx)
                .is_none_or(|(path, _)| path.as_ref() != owner)
            || stroke.ink != Ink::Outline
        {
            continue;
        }
        let Path2::Line(p0, p1) = stroke.path else {
            continue;
        };
        let ((x0, s0), (x1, s1)) = (proj(p0), proj(p1));
        let (u0, u1) = ((x0 - x_edge) * inward, (x1 - x_edge) * inward);
        if u0.abs() < EDGE_TOL
            && u1.abs() < EDGE_TOL
            && s0.min(s1) >= -s_max - EDGE_TOL
            && s0.max(s1) <= s_max + EDGE_TOL
        {
            if let Some(s_top) = bevel {
                let (lo, hi) = (s0.min(s1).max(-s_top), s0.max(s1).min(s_top));
                if hi - lo > 1e-4 {
                    stroke.path = Path2::Line(pt(x_edge, lo), pt(x_edge, hi));
                } else if let Some(slot) = dropped.get_mut(idx) {
                    *slot = true;
                }
            }
            continue;
        }
        if (s0 - s1).abs() < EDGE_TOL
            && x0.min(x1) >= -EDGE_TOL
            && x0.max(x1) <= hex.length + EDGE_TOL
            && u0.min(u1) < dip - 1e-6
        {
            let s_mid = f64::midpoint(s0, s1);
            if s_mid.abs() > s_max + EDGE_TOL {
                continue;
            }
            let is_outer = (s_mid.abs() - s_max).abs() < EDGE_TOL;
            if !is_outer || bevel.is_some() {
                let (u_lo, u_hi) = (u0.min(u1).max(dip), u0.max(u1));
                if u_hi - u_lo > 1e-4 {
                    stroke.path = Path2::Line(
                        pt(x_edge + inward * u_lo, s_mid),
                        pt(x_edge + inward * u_hi, s_mid),
                    );
                } else if let Some(slot) = dropped.get_mut(idx) {
                    *slot = true;
                }
            }
        }
    }
}

pub(crate) fn apply(sight: &Sight<'_>, hexes: &[Hex], strokes: &mut Vec<Stroke>, traces: &[Trace]) {
    let base_len = traces.len().min(strokes.len());
    let mut dropped = vec![false; base_len];
    if let (Some(base_strokes), Some(base_traces)) =
        (strokes.get_mut(..base_len), traces.get(..base_len))
    {
        for hex in hexes {
            if cleared(sight, hex) || hex.pose.x.dot(sight.camera.toward).abs() >= FLAT {
                continue;
            }
            let Some(owner) = owner_path(sight, hex) else {
                continue;
            };
            if double_ended(sight.bodies, hex) {
                trim_end(
                    hex,
                    End::Start,
                    &sight.camera,
                    owner,
                    base_strokes,
                    base_traces,
                    &mut dropped,
                );
                trim_end(
                    hex,
                    End::Finish,
                    &sight.camera,
                    owner,
                    base_strokes,
                    base_traces,
                    &mut dropped,
                );
            } else if let Some(free) = free_end(sight.bodies, hex) {
                trim_end(
                    hex,
                    free,
                    &sight.camera,
                    owner,
                    base_strokes,
                    base_traces,
                    &mut dropped,
                );
            }
        }
    }
    let mut index = 0usize;
    strokes.retain(|_| {
        let keep = !dropped.get(index).copied().unwrap_or(false);
        index += 1;
        keep
    });
    strokes.extend(sight.seen(hexes));
}
