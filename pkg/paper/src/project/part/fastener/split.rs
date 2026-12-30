use std::f64::consts::TAU;

use arc_machine::{Node, Value};
use arc_kernel::solid::{Body, Pose, Shape, V3};

pub(crate) use crate::ink::flat::{Ink, P2, Path2, Stroke};
use crate::project::view::sight::Plane;
use crate::project::part::fastener::{ABOVE, FLAT, Sight, Trace};
pub(crate) use crate::project::view::detail::clipped;

const GAP_FACTOR: f64 = 0.22;
const SHIFT_FACTOR: f64 = 0.18;
const MAX_SHIFT_SPAN: f64 = 0.55;
const SLASH_COT: f64 = 0.577_350_269_189_625_8;
const MIN_R: f64 = 0.2;
const MIN_THICK: f64 = 0.05;
const FACING: f64 = 0.6;

#[derive(Clone, Debug)]
pub(crate) struct Split {
    path: String,
    pose: Pose,
    ends: (f64, f64),
    r_out: f64,
    slit: Option<V3>,
}

fn slit(parent: &Node, ring: &Node) -> Option<V3> {
    let split = read_one(ring)?;
    let [seat] = ring.poses.as_slice() else {
        return None;
    };
    let seat = seat.then(&split.pose);
    parent.nodes.iter().filter(|child| child.cut).find_map(|child| {
        let piece = child.pieces.first()?;
        let out = child.poses.first()?.then(&piece.pose).at - seat.at;
        let out = out - seat.x * seat.x.dot(out);
        (out.size() > MIN_R).then(|| out.unit())
    })
}

fn read_one(node: &Node) -> Option<Split> {
    if node.hint("cad", "split").and_then(Value::flag) != Some(true) {
        return None;
    }
    let piece = node.pieces.first()?;
    if piece.cut {
        return None;
    }
    let Shape::Turn { outline, sweep } = &piece.shape else {
        return None;
    };
    if *sweep < TAU - 1e-3 {
        return None;
    }
    let (low, high) = outline.bounds();
    let thick = (high.0 - low.0).abs();
    if !(high.1.is_finite() && high.1 > MIN_R && thick.is_finite() && thick > MIN_THICK) {
        return None;
    }
    Some(Split {
        path: node.path.clone(),
        pose: piece.pose,
        ends: (low.0, high.0),
        r_out: high.1,
        slit: None,
    })
}

fn walk(node: &Node, poses: &[Pose], out: &mut Vec<Split>) {
    if let Some(split) = read_one(node) {
        out.extend(poses.iter().map(|pose| Split {
            pose: pose.then(&split.pose),
            ..split.clone()
        }));
    }
    for child in &node.nodes {
        let placed: Vec<Pose> = poses
            .iter()
            .flat_map(|pose| child.poses.iter().map(|inner| pose.then(inner)))
            .collect();
        let start = out.len();
        walk(child, &placed, out);
        if let Some(way) = slit(node, child) {
            for (split, pose) in out.iter_mut().skip(start).zip(poses) {
                split.slit = Some(pose.apply(way) - pose.at);
            }
        }
    }
}

pub(crate) fn read(root: &Node) -> Vec<Split> {
    let mut out = Vec::new();
    walk(root, &[Pose::default()], &mut out);
    out
}

fn owners<'a>(bodies: &'a [Body], split: &Split) -> Vec<&'a str> {
    bodies
        .iter()
        .filter(|body| {
            body.leaves.iter().any(|leaf| {
                !leaf.cut
                    && crate::project::view::open::matches_prefix(&leaf.path, &split.path)
                    && (leaf.pose.at - split.pose.at).size() < 1e-3
            })
        })
        .map(|body| body.path.as_str())
        .collect()
}

fn axes(axis: V3, right: V3, up: V3) -> Option<(P2, P2)> {
    let ax = P2::new(axis.dot(right), axis.dot(up));
    let len = ax.x.hypot(ax.y);
    if len < 1e-6 {
        return None;
    }
    let ax = P2::new(ax.x / len, ax.y / len);
    Some(if ax.y.abs() >= ax.x.abs() {
        let ua = if ax.y >= 0.0 {
            ax
        } else {
            P2::new(-ax.x, -ax.y)
        };
        (ua, P2::new(ua.y, -ua.x))
    } else {
        let ua = if ax.x >= 0.0 {
            ax
        } else {
            P2::new(-ax.x, -ax.y)
        };
        (ua, P2::new(-ua.y, ua.x))
    })
}

fn same_line(path: &Path2, a: P2, b: P2) -> bool {
    let Path2::Line(p, q) = path else {
        return false;
    };
    let tol = 1e-2;
    (p.to(a) < tol && q.to(b) < tol) || (p.to(b) < tol && q.to(a) < tol)
}

fn same_poly(a: &[P2], b: &[P2]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let tol = 1e-2;
    a.iter().zip(b).all(|(p, q)| p.to(*q) < tol)
        || a.iter().zip(b.iter().rev()).all(|(p, q)| p.to(*q) < tol)
}

fn same_path(trace: &Path2, target: &Path2) -> bool {
    match (trace, target) {
        (Path2::Line(..), Path2::Line(a, b)) => same_line(trace, *a, *b),
        (Path2::Poly(a), Path2::Poly(b)) => same_poly(a, b),
        _ => trace == target,
    }
}

struct WasherFrame {
    center: P2,
    u_axis: P2,
    u_across: P2,
    half_t: f64,
    r_out: f64,
}

impl WasherFrame {
    fn rel(&self, p: P2) -> (f64, f64) {
        let d = P2::new(p.x - self.center.x, p.y - self.center.y);
        (d.dot(self.u_axis), d.dot(self.u_across))
    }

    fn inside(&self, p: P2) -> bool {
        let (ax, ac) = self.rel(p);
        ax.abs() <= self.half_t + 0.05 && ac.abs() <= self.r_out + 0.05
    }

    fn on_edge(&self, a: P2, b: P2) -> bool {
        let (aa, ac) = self.rel(a);
        let (ba, bc) = self.rel(b);
        let on_face =
            (aa.abs() - self.half_t).abs() < 0.05 && (ba.abs() - self.half_t).abs() < 0.05;
        let on_rim = (ac.abs() - self.r_out).abs() < 0.05 && (bc.abs() - self.r_out).abs() < 0.05;
        on_face || on_rim
    }

    fn is_stub_seg(&self, a: P2, b: P2) -> bool {
        if a.to(b) < 1e-4 || self.on_edge(a, b) {
            return false;
        }
        let dir = a.way(b);
        dir.dot(self.u_axis).abs() > 0.1 && dir.dot(self.u_across).abs() > 0.1
    }

    fn keep_poly_edges(&self, pts: &[P2]) -> Option<Vec<Path2>> {
        if pts.len() < 2 || !pts.iter().all(|p| self.inside(*p)) {
            return None;
        }
        let has_stub = pts
            .windows(2)
            .any(|w| matches!(w, [a, b] if self.is_stub_seg(*a, *b)));
        if !has_stub {
            return None;
        }
        let flush = |run: &mut Vec<P2>, kept: &mut Vec<Path2>| match run.as_slice() {
            [a, b] => {
                kept.push(Path2::Line(*a, *b));
                run.clear();
            }
            [_, _, _, ..] => kept.push(Path2::Poly(std::mem::take(run))),
            _ => run.clear(),
        };
        let mut kept = Vec::new();
        let mut run: Vec<P2> = Vec::new();
        for w in pts.windows(2) {
            let [a, b] = *w else {
                continue;
            };
            if self.on_edge(a, b) {
                if run.is_empty() {
                    run.push(a);
                }
                run.push(b);
            } else {
                flush(&mut run, &mut kept);
            }
        }
        flush(&mut run, &mut kept);
        Some(kept)
    }

    fn is_curve_stub(&self, path: &Path2) -> bool {
        let samples = [0.0, 0.25, 0.5, 0.75, 1.0];
        let mut lo_ax = f64::INFINITY;
        let mut hi_ax = f64::NEG_INFINITY;
        let mut lo_ac = f64::INFINITY;
        let mut hi_ac = f64::NEG_INFINITY;
        for t in samples {
            let p = path.at(t);
            if !self.inside(p) {
                return false;
            }
            let (ax, ac) = self.rel(p);
            lo_ax = lo_ax.min(ax);
            hi_ax = hi_ax.max(ax);
            lo_ac = lo_ac.min(ac);
            hi_ac = hi_ac.max(ac);
        }
        hi_ax - lo_ax > 0.05 && hi_ac - lo_ac > 0.05
    }
}

fn strip_cut_ticks(
    sight: &Sight<'_>,
    split: &Split,
    frame: &WasherFrame,
    strokes: &mut Vec<Stroke>,
    traces: &[Trace],
) {
    let who = owners(sight.bodies, split);
    if who.is_empty() {
        return;
    }
    let traced = |path: &Path2| {
        traces
            .iter()
            .any(|(name, t_path)| who.contains(&name.as_ref()) && same_path(t_path, path))
    };
    let mut next = Vec::with_capacity(strokes.len());
    for stroke in strokes.drain(..) {
        if stroke.ink != Ink::Outline || !traced(&stroke.path) {
            next.push(stroke);
            continue;
        }
        match &stroke.path {
            Path2::Line(a, b)
                if frame.inside(*a) && frame.inside(*b) && frame.is_stub_seg(*a, *b) => {}
            Path2::Poly(pts) => {
                if let Some(kept) = frame.keep_poly_edges(pts) {
                    next.extend(kept.into_iter().map(|path| Stroke {
                        ink: Ink::Outline,
                        path,
                    }));
                } else {
                    next.push(stroke);
                }
            }
            Path2::Arc { .. } | Path2::Ellipse { .. } | Path2::Bend(_)
                if frame.is_curve_stub(&stroke.path) => {}
            _ => next.push(stroke),
        }
    }
    *strokes = next;
}

struct Ranked<'a> {
    depth: f64,
    split: &'a Split,
    center: P2,
    u_axis: P2,
    u_across: P2,
    thick: f64,
}

pub(crate) fn apply(
    sight: &Sight<'_>,
    splits: &[Split],
    strokes: &mut Vec<Stroke>,
    traces: &[Trace],
) {
    let crate::project::view::camera::Camera { right, up, toward } = sight.camera;
    let gone = |body: &Body, keep: bool| {
        let above = |plane: Plane| body.bounds().is_some_and(|own| plane.clears(&own));
        !keep && sight.plane.is_some_and(above)
    };
    let there = |split: &&Split| {
        let owned = |body: &Body| !owners(std::slice::from_ref(body), split).is_empty();
        let mut all = sight.bodies.iter().zip(sight.keep);
        all.any(|(body, keep)| owned(body) && !gone(body, *keep))
    };
    let mut ranked: Vec<Ranked<'_>> = splits
        .iter()
        .filter(there)
        .filter(|split| split.pose.x.dot(toward).abs() < FLAT)
        .filter_map(|split| {
            let axis = split.pose.x;
            let (lo, hi) = (
                split.ends.0.min(split.ends.1),
                split.ends.0.max(split.ends.1),
            );
            let thick = hi - lo;
            let mid_3d = split.pose.at + axis * f64::midpoint(lo, hi);
            let (u_axis, u_across) = axes(axis, right, up)?;
            Some(Ranked {
                depth: toward.dot(mid_3d),
                split,
                center: sight.camera.flat(mid_3d),
                u_axis,
                u_across,
                thick,
            })
        })
        .collect();
    ranked.sort_by(|a, b| b.depth.total_cmp(&a.depth));
    let mut emitted: Vec<(P2, P2)> = Vec::new();
    for item in ranked {
        let Ranked {
            depth,
            split,
            center,
            u_axis,
            u_across,
            thick,
        } = item;
        let half_t = thick * 0.5;
        let frame = WasherFrame {
            center,
            u_axis,
            u_across,
            half_t,
            r_out: split.r_out,
        };
        let facing = split.slit.map(|way| way.dot(toward));
        if facing.is_some_and(|facing| facing > FACING) {
            continue;
        }
        strip_cut_ticks(sight, split, &frame, strokes, traces);
        if facing.is_some_and(|facing| facing > -FACING) {
            continue;
        }
        if emitted
            .iter()
            .any(|(c, ua)| c.to(center) < 0.05 && ua.dot(u_axis).abs() > 1.0 - 1e-3)
        {
            continue;
        }
        let deep = depth + split.r_out + ABOVE;
        let held = |p: P2| {
            let flat = right * p.x + up * p.y;
            sight.open(flat + toward * (deep - toward.dot(flat)))
        };
        let half_run = -half_t * SLASH_COT;
        let gap = thick * GAP_FACTOR;
        let max_shift = (split.r_out * MAX_SHIFT_SPAN - gap + half_run).max(0.0);
        let shift = (split.r_out * SHIFT_FACTOR).min(max_shift);
        let mut drew = false;
        for off in [shift - gap, shift + gap] {
            let a = P2::new(
                center.x + u_across.x * (off - half_run) - u_axis.x * half_t,
                center.y + u_across.y * (off - half_run) - u_axis.y * half_t,
            );
            let b = P2::new(
                center.x + u_across.x * (off + half_run) + u_axis.x * half_t,
                center.y + u_across.y * (off + half_run) + u_axis.y * half_t,
            );
            for path in clipped(&Path2::Line(a, b), &held) {
                strokes.push(Stroke {
                    ink: Ink::Outline,
                    path,
                });
                drew = true;
            }
        }
        if drew {
            emitted.push((center, u_axis));
        }
    }
}
