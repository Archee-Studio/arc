use std::f64::consts::{PI, TAU};

use arc_kernel::solid::{Body, Shape};

pub(crate) use crate::ink::flat::{P2, Path2};
use crate::project::view::camera::Camera;
use crate::project::view::open::spot::matches_prefix;

const AXIS_TOL: f64 = 0.1;
const PARALLEL_TOL: f64 = 1e-2;
const FULL_TURN_TOL: f64 = 1e-3;
const BEND: u32 = 96;
const SAMPLES: u32 = 96;
const BISECT_ITERS: u32 = 16;
const OUTSIDE_NUDGE: f64 = 0.05;
const AMP_PAPER_MIN: f64 = 0.45;
const AMP_PAPER_MAX: f64 = 1.50;
const AMP_RATIO: f64 = 0.035;
const WAVE_MIN_PAPER_LEN: f64 = 1.6;
const MIN_BREAK_PAPER_LEN: f64 = 0.35;
const MIN_SPAN_PAPER: f64 = 0.4;
const HALF_WAVE_PAPER_LEN: f64 = 22.0;
const MIN_HALF_WAVES: f64 = 2.0;
const MAX_HALF_WAVES: f64 = 8.0;
const WAVE_PRIMARY: f64 = 0.78;
const WAVE_SWELL: f64 = 0.22;
const SMOOTH_DOT: f64 = 0.5;
const MIN_LEN: f64 = 1e-6;

fn safe_scale(scale: f64) -> f64 {
    if scale.is_finite() && scale > MIN_LEN {
        scale
    } else {
        1.0
    }
}

#[derive(Clone, Copy, Debug)]
enum Axis {
    Line { at: P2, way: P2 },
    Point(P2),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AxisRule {
    KeepStraight,
    WaveSolid,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Axis,
    Outside,
    Break,
}

pub(crate) struct Shaped {
    pub(crate) ring: Vec<P2>,
    pub(crate) breaks: Vec<Path2>,
}

fn cross(a: P2, b: P2) -> f64 {
    a.x.mul_add(b.y, -(a.y * b.x))
}

fn signed_area(corners: &[P2]) -> f64 {
    let next = corners.iter().cycle().skip(1);
    corners
        .iter()
        .zip(next)
        .map(|(a, b)| cross(*a, *b))
        .sum::<f64>()
        * 0.5
}

fn axes(bodies: &[Body], target: &str, camera: &Camera) -> Vec<Axis> {
    let pick = |body: &Body| {
        bodies.len() == 1
            || target.is_empty()
            || matches_prefix(&body.path, target)
            || body
                .leaves
                .iter()
                .any(|leaf| matches_prefix(&leaf.path, target))
    };
    let mut out = Vec::new();
    for body in bodies.iter().filter(|body| pick(body)) {
        for leaf in body.leaves.iter().filter(|leaf| !leaf.cut) {
            let Shape::Turn { sweep, .. } = leaf.shape else {
                continue;
            };
            if (sweep - TAU).abs() > FULL_TURN_TOL {
                continue;
            }
            let at = camera.flat(leaf.pose.at);
            let along = P2::new(leaf.pose.x.dot(camera.right), leaf.pose.x.dot(camera.up));
            let len = along.x.hypot(along.y);
            if len > FULL_TURN_TOL {
                out.push(Axis::Line {
                    at,
                    way: P2::new(along.x / len, along.y / len),
                });
            } else {
                out.push(Axis::Point(at));
            }
        }
    }
    out
}

fn on_axis(a: P2, b: P2, axes: &[Axis]) -> bool {
    let len = a.to(b);
    if len < MIN_LEN {
        return false;
    }
    let dir = a.way(b);
    axes.iter().any(|axis| match *axis {
        Axis::Line { at, way } => {
            cross(dir, way).abs() <= PARALLEL_TOL
                && cross(P2::new(a.x - at.x, a.y - at.y), way).abs() <= AXIS_TOL
                && cross(P2::new(b.x - at.x, b.y - at.y), way).abs() <= AXIS_TOL
        }
        Axis::Point(at) => {
            let off = P2::new(at.x - a.x, at.y - a.y);
            let along = off.dot(dir) / len;
            let margin = AXIS_TOL / len;
            along >= -margin && along <= 1.0 + margin && cross(off, dir).abs() <= AXIS_TOL
        }
    })
}

fn cuts_solid(a: P2, b: P2, outward: P2, solid: &dyn Fn(P2) -> bool) -> bool {
    let probe = |t: f64| {
        let p = a.mix(b, t);
        solid(p) && solid(p.along(outward, OUTSIDE_NUDGE))
    };
    if a.to(b) < MIN_LEN {
        return probe(0.0);
    }
    (0..=SAMPLES).any(|index| probe(f64::from(index) / f64::from(SAMPLES)))
}

fn lerp_p2(p: P2, q: P2, t: f64) -> P2 {
    P2::new((q.x - p.x).mul_add(t, p.x), (q.y - p.y).mul_add(t, p.y))
}

fn catmull_edge(a: P2, b: P2, c: P2, d: P2) -> Vec<P2> {
    let step_len = |p: P2, q: P2| p.to(q).sqrt().max(MIN_LEN);
    let t0 = 0.0;
    let t1 = t0 + step_len(a, b);
    let t2 = t1 + step_len(b, c);
    let t3 = t2 + step_len(c, d);
    (0..BEND)
        .map(|step| {
            if step == 0 {
                return b;
            }
            let t = (t2 - t1).mul_add(f64::from(step) / f64::from(BEND), t1);
            let a1 = lerp_p2(a, b, (t - t0) / (t1 - t0));
            let a2 = lerp_p2(b, c, (t - t1) / (t2 - t1));
            let a3 = lerp_p2(c, d, (t - t2) / (t3 - t2));
            let b1 = lerp_p2(a1, a2, (t - t0) / (t2 - t0));
            let b2 = lerp_p2(a2, a3, (t - t1) / (t3 - t1));
            lerp_p2(b1, b2, (t - t1) / (t2 - t1))
        })
        .collect()
}

fn edge_flip(a: P2, b: P2) -> f64 {
    let dir = a.way(b);
    if dir.y > MIN_LEN || (dir.y.abs() <= MIN_LEN && dir.x >= 0.0) {
        1.0
    } else {
        -1.0
    }
}

fn clamped_ctrl(end: P2, other: P2, max_len: f64) -> P2 {
    let len = end.to(other);
    if len < MIN_LEN {
        return end;
    }
    end.along(other.way(end), (len * 0.5).min(max_len))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CellState {
    Solid,
    Void,
}

impl CellState {
    fn at(p: P2, solid: &dyn Fn(P2) -> bool) -> Self {
        if solid(p) { Self::Solid } else { Self::Void }
    }
}

fn bisect_edge(
    a: P2,
    b: P2,
    mut lo: f64,
    mut hi: f64,
    lo_state: CellState,
    solid: &dyn Fn(P2) -> bool,
) -> f64 {
    for _ in 0..BISECT_ITERS {
        let mid = f64::midpoint(lo, hi);
        if CellState::at(a.mix(b, mid), solid) == lo_state {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    match lo_state {
        CellState::Solid => lo,
        CellState::Void => hi,
    }
}

fn solid_spans_snapped(a: P2, b: P2, solid: &dyn Fn(P2) -> bool, scale: f64) -> Vec<(f64, f64)> {
    let len_p = a.to(b) * safe_scale(scale);
    if len_p < MIN_SPAN_PAPER {
        return Vec::new();
    }
    let mut prev_t = 0.0;
    let mut prev_state = CellState::at(a, solid);
    let mut start = (prev_state == CellState::Solid).then_some(0.0);
    let mut spans = Vec::new();
    for step in 1..=SAMPLES {
        let t = f64::from(step) / f64::from(SAMPLES);
        let cur_state = CellState::at(a.mix(b, t), solid);
        if cur_state != prev_state {
            let edge_t = bisect_edge(a, b, prev_t, t, prev_state, solid);
            if cur_state == CellState::Solid {
                start = Some(edge_t);
            } else if let Some(s) = start.take()
                && (edge_t - s) * len_p >= MIN_SPAN_PAPER
            {
                spans.push((s, edge_t));
            }
        }
        prev_t = t;
        prev_state = cur_state;
    }
    if let Some(s) = start
        && (1.0 - s) * len_p >= MIN_SPAN_PAPER
    {
        spans.push((s, 1.0));
    }
    spans
}

fn wave_edge(a: P2, b: P2, flip: f64, scale: f64) -> Vec<P2> {
    let eff = safe_scale(scale);
    let len = a.to(b);
    let len_p = len * eff;
    if len_p < WAVE_MIN_PAPER_LEN {
        return vec![a];
    }
    let normal = a.way(b).left();
    let amp_p = (len_p * AMP_RATIO)
        .clamp(AMP_PAPER_MIN, AMP_PAPER_MAX)
        .min(0.12 * len_p);
    let amp = amp_p / eff;
    let k = (len_p / HALF_WAVE_PAPER_LEN)
        .round()
        .clamp(MIN_HALF_WAVES, MAX_HALF_WAVES);
    (0..BEND)
        .map(|step| {
            if step == 0 {
                return a;
            }
            let t = f64::from(step) / f64::from(BEND);
            let env = (PI * t).sin();
            let ripple = (k * PI * t).sin().mul_add(WAVE_PRIMARY, env * WAVE_SWELL);
            a.mix(b, t).along(normal, flip * amp * env * ripple)
        })
        .collect()
}

fn smooth_turn(prev: P2, corner: P2, next: P2) -> bool {
    prev.to(corner) > MIN_LEN
        && corner.to(next) > MIN_LEN
        && prev.way(corner).dot(corner.way(next)) > SMOOTH_DOT
}

pub(crate) fn shape(
    corners: &[P2],
    target: &str,
    bodies: &[Body],
    camera: &Camera,
    solid: &dyn Fn(P2) -> bool,
    scale: f64,
) -> Shaped {
    shape_with(
        corners,
        target,
        bodies,
        camera,
        solid,
        AxisRule::KeepStraight,
        scale,
    )
}

pub(crate) fn shape_with(
    corners: &[P2],
    target: &str,
    bodies: &[Body],
    camera: &Camera,
    solid: &dyn Fn(P2) -> bool,
    rule: AxisRule,
    scale: f64,
) -> Shaped {
    let eff = safe_scale(scale);
    let count = corners.len();
    if count < 3 {
        return Shaped {
            ring: corners.to_vec(),
            breaks: Vec::new(),
        };
    }
    let at = |index: usize| corners.get(index % count).copied().unwrap_or_default();
    let area = signed_area(corners);
    let axis_list = axes(bodies, target, camera);
    let kinds: Vec<Kind> = (0..count)
        .map(|index| {
            let (a, b) = (at(index), at(index + 1));
            if rule == AxisRule::KeepStraight && on_axis(a, b, &axis_list) {
                return Kind::Axis;
            }
            let left = a.way(b).left();
            let outward = if area >= 0.0 {
                P2::new(-left.x, -left.y)
            } else {
                left
            };
            if cuts_solid(a, b, outward, solid) {
                Kind::Break
            } else {
                Kind::Outside
            }
        })
        .collect();
    let mut ring = Vec::new();
    let mut breaks = Vec::new();
    for index in 0..count {
        let (a, b) = (at(index), at(index + 1));
        let kind = kinds.get(index).copied().unwrap_or(Kind::Outside);
        match kind {
            Kind::Axis | Kind::Outside => ring.push(a),
            Kind::Break => {
                let prev = kinds.get((index + count - 1) % count).copied();
                let next = kinds.get((index + 1) % count).copied();
                let touches_axis = prev == Some(Kind::Axis) || next == Some(Kind::Axis);
                let prev_pt = at(index + count - 1);
                let next_pt = at(index + 2);
                let smooth_in = prev == Some(Kind::Break) && smooth_turn(prev_pt, a, b);
                let smooth_out = next == Some(Kind::Break) && smooth_turn(a, b, next_pt);
                let spans = solid_spans_snapped(a, b, solid, eff);
                if spans.is_empty() {
                    ring.push(a);
                    continue;
                }
                let full_solid = spans.len() == 1
                    && spans
                        .first()
                        .is_some_and(|&(lo, hi)| lo <= 1e-6 && hi >= 1.0 - 1e-6);
                if full_solid && (smooth_in || smooth_out) && !touches_axis {
                    let chord = a.to(b) * 0.5;
                    let start_ctrl = if smooth_in {
                        prev_pt
                    } else {
                        clamped_ctrl(a, b, chord)
                    };
                    let end_ctrl = if smooth_out {
                        next_pt
                    } else {
                        clamped_ctrl(b, a, chord)
                    };
                    let pts = catmull_edge(start_ctrl, a, b, end_ctrl);
                    ring.extend_from_slice(&pts);
                    let mut line = pts;
                    line.push(b);
                    breaks.push(Path2::Poly(line));
                    continue;
                }
                let flip = edge_flip(a, b);
                let mut pushed_start = false;
                for (t_lo, t_hi) in spans {
                    if !pushed_start {
                        if t_lo > 1e-6 {
                            ring.push(a);
                        }
                        pushed_start = true;
                    }
                    let sa = if t_lo <= 1e-6 { a } else { a.mix(b, t_lo) };
                    let sb = if t_hi >= 1.0 - 1e-6 {
                        b
                    } else {
                        a.mix(b, t_hi)
                    };
                    let span_paper = sa.to(sb) * eff;
                    if span_paper < WAVE_MIN_PAPER_LEN {
                        ring.push(sa);
                        if t_hi < 1.0 - 1e-6 {
                            ring.push(sb);
                        }
                        if span_paper >= MIN_BREAK_PAPER_LEN {
                            breaks.push(Path2::Line(sa, sb));
                        }
                        continue;
                    }
                    let pts = wave_edge(sa, sb, flip, eff);
                    ring.extend_from_slice(&pts);
                    if t_hi < 1.0 - 1e-6 {
                        ring.push(sb);
                    }
                    let mut line = pts;
                    line.push(sb);
                    breaks.push(Path2::Poly(line));
                }
            }
        }
    }
    Shaped { ring, breaks }
}
