use arc_design::{Node, Quantity, Value};
use arc_solid::{Pose, V3};

use super::{Context, SIDE_ON, in_view, pitch};
use crate::flat::{Ink, P2, Path2, Stroke};
use crate::sheet::lines::{Center, Held};
use crate::sheet::symbol::SymbolLayer;
use crate::sheet::whole::Kind;

const PARALLEL_COS: f64 = 0.999;
const MIN_AXIAL_OVERLAP: f64 = 0.5;
const MIN_PROJ_DIR: f64 = 0.5;
const PITCH_PAST_MM: f64 = 2.5;
const DEPTH_TIE_MM: f64 = 1.0;
const DEDUP_LINE_MM: f64 = 0.5;

fn has_hidden_line(strokes: Option<&[Stroke]>, path: &Path2) -> bool {
    let (Some(strokes), Path2::Line(a, b)) = (strokes, path) else {
        return false;
    };
    let len = a.to(*b);
    if len <= 1e-6 {
        return false;
    }
    let way = a.way(*b);
    let norm = way.left();
    strokes.iter().any(|stroke| {
        if stroke.ink != Ink::Hidden {
            return false;
        }
        let Path2::Line(p, q) = stroke.path else {
            return false;
        };
        let dp = P2::new(p.x - a.x, p.y - a.y);
        let dq = P2::new(q.x - a.x, q.y - a.y);
        if dp.dot(norm).abs() > DEDUP_LINE_MM || dq.dot(norm).abs() > DEDUP_LINE_MM {
            return false;
        }
        let (t0, t1) = (dp.dot(way), dq.dot(way));
        let overlap = t0.max(t1).min(len) - t0.min(t1).max(0.0);
        overlap >= len * 0.8
    })
}

struct ToothedRing {
    body: usize,
    origin: V3,
    axis: V3,
    ends: (V3, V3),
    pitch_r: f64,
    tip_r: f64,
    root_r: f64,
}

fn length_fact(node: &Node, names: &[&str]) -> Option<f64> {
    let dims = Quantity::length(0.0).dims;
    names.iter().find_map(|name| {
        node.fact(name)
            .and_then(Value::number)
            .filter(|q| q.dims == dims && q.base.is_finite() && q.base > 0.0)
            .map(|q| q.base)
    })
}

fn collect(node: &Node, pose: &Pose, ctx: &Context<'_>, out: &mut Vec<ToothedRing>) {
    let kind = Kind::stated(node);
    let node_phantom = node.hint("cad", "phantom").and_then(Value::flag);
    if node_phantom != Some(false) && kind == Some(Kind::Toothed) {
        let local = crate::marks::reach(node, &Pose::default());
        if let Some(turn) = ctx.turns.resolve(node, pose, local, None)
            && turn.axis.dot(ctx.camera.toward).abs() < SIDE_ON
            && in_view(ctx.held, &turn.bounds)
            && !out.iter().any(|known| known.body == turn.body)
            && let Some(pitch_r) = pitch::radius(node, turn.radius * 2.0)
        {
            let tip_r = length_fact(node, &["tip_d"])
                .map_or(turn.radius, |d| d * 0.5)
                .max(pitch_r + 0.1);
            let fallback_root = (2.0 * pitch_r - tip_r).max(0.1);
            let root_r = length_fact(node, &["root_d"])
                .map(|d| d * 0.5)
                .filter(|r| *r < pitch_r)
                .unwrap_or(fallback_root);
            out.push(ToothedRing {
                body: turn.body,
                origin: turn.origin,
                axis: turn.axis.unit(),
                ends: turn.ends,
                pitch_r,
                tip_r,
                root_r,
            });
        }
    }
    for child in &node.nodes {
        for inner in &child.poses {
            collect(child, &pose.then(inner), ctx, out);
        }
    }
}

struct MeshStrip {
    mask: Vec<P2>,
    radii: [f64; 5],
    span: (f64, f64),
    origin: V3,
    axis: V3,
    dir: V3,
}

fn pair_strip(a: &ToothedRing, b: &ToothedRing, ctx: &Context<'_>) -> Option<MeshStrip> {
    if a.axis.dot(b.axis).abs() < PARALLEL_COS {
        return None;
    }
    let axis = a.axis;
    let t_of = |p: V3| (p - a.origin).dot(axis);
    let (a0, a1) = (t_of(a.ends.0), t_of(a.ends.1));
    let (b0, b1) = (t_of(b.ends.0), t_of(b.ends.1));
    let ov_lo = a0.min(a1).max(b0.min(b1));
    let ov_hi = a0.max(a1).min(b0.max(b1));
    if ov_hi - ov_lo <= MIN_AXIAL_OVERLAP {
        return None;
    }
    let raw = b.origin - a.origin;
    let delta = raw - axis * raw.dot(axis);
    let dist = delta.size();
    let max_add = (a.tip_r - a.pitch_r).max(b.tip_r - b.pitch_r);
    let sum_pitch = a.pitch_r + b.pitch_r;
    let tol = max_add.mul_add(1.5, 1.0);
    if (dist - sum_pitch).abs() > tol
        || dist >= a.tip_r + b.tip_r + 0.5
        || dist <= (a.root_r + b.root_r) * 0.9
        || dist <= 1e-3
    {
        return None;
    }
    let dir = delta * (1.0 / dist);
    let proj_dir = ctx.camera.flat(dir);
    if proj_dir.x.hypot(proj_dir.y) <= MIN_PROJ_DIR {
        return None;
    }
    let mid_t = f64::midpoint(ov_lo, ov_hi);
    let depth_a = (a.origin + axis * mid_t).dot(ctx.camera.toward);
    let depth_b = (b.origin + axis * mid_t).dot(ctx.camera.toward);
    let a_in_front = if (depth_a - depth_b).abs() > DEPTH_TIE_MM {
        depth_a > depth_b
    } else {
        a.pitch_r <= b.pitch_r
    };
    let (r_root_lo, r_root_hi, r_pitch, r_fg_tip, r_bg_tip) = if a_in_front {
        (
            a.root_r,
            dist - b.root_r,
            a.pitch_r,
            a.tip_r,
            dist - b.tip_r,
        )
    } else {
        (
            a.root_r,
            dist - b.root_r,
            dist - b.pitch_r,
            dist - b.tip_r,
            a.tip_r,
        )
    };
    let band_lo = r_root_lo.min(r_root_hi).min(r_bg_tip).min(r_fg_tip);
    let band_hi = r_root_lo.max(r_root_hi).max(r_bg_tip).max(r_fg_tip);
    if band_hi - band_lo <= 0.1 {
        return None;
    }
    let pt = |t: f64, r: f64| ctx.camera.flat(a.origin + axis * t + dir * r);
    let mask = vec![
        pt(ov_lo, band_lo),
        pt(ov_hi, band_lo),
        pt(ov_hi, band_hi),
        pt(ov_lo, band_hi),
    ];
    Some(MeshStrip {
        mask,
        radii: [band_lo, band_hi, r_pitch, r_fg_tip, r_bg_tip],
        span: (ov_lo, ov_hi),
        origin: a.origin,
        axis,
        dir,
    })
}

pub(super) fn emit(root: &Node, ctx: &Context<'_>, out: &mut Vec<Center>) {
    if !matches!(ctx.held, Held::Behind(_) | Held::Through(_)) {
        return;
    }
    let mut rings = Vec::new();
    collect(root, &Pose::default(), ctx, &mut rings);
    if rings.len() < 2 {
        return;
    }
    let mut layer = SymbolLayer::default();
    for i in 0..rings.len() {
        let Some(a) = rings.get(i) else {
            continue;
        };
        for b in rings.iter().skip(i + 1) {
            let Some(strip) = pair_strip(a, b, ctx) else {
                continue;
            };
            let [band_lo, band_hi, r_pitch, r_fg_tip, r_bg_tip] = strip.radii;
            let (t0, t1) = strip.span;
            let line = |r: f64| {
                Path2::Line(
                    ctx.camera
                        .flat(strip.origin + strip.axis * t0 + strip.dir * r),
                    ctx.camera
                        .flat(strip.origin + strip.axis * t1 + strip.dir * r),
                )
            };
            layer.push_mask(strip.mask);
            layer.push_stroke(Ink::Outline, line(band_lo), 0.0);
            layer.push_stroke(Ink::Outline, line(band_hi), 0.0);
            layer.push_stroke(Ink::Outline, line(r_fg_tip), 0.0);
            let bg_tip = line(r_bg_tip);
            if !has_hidden_line(ctx.strokes, &bg_tip) {
                layer.push_stroke(Ink::Hidden, bg_tip, 0.0);
            }
            layer.push_stroke(Ink::Center, line(r_pitch), PITCH_PAST_MM);
        }
    }
    if !layer.is_empty() {
        out.push(Center::Symbol(layer));
    }
}

#[cfg(test)]
#[path = "mesh.test.rs"]
mod tests;
