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
const AMP_PAPER_MIN: f64 = 0.35;
const AMP_PAPER_MAX: f64 = 2.5;
const AMP_RATIO: f64 = 0.05;
const WAVE_MIN_PAPER_LEN: f64 = 1.6;
const MIN_BREAK_PAPER_LEN: f64 = 0.35;
const LONG_PAPER_LEN: f64 = 90.0;
const SMOOTH_DOT: f64 = 0.5;
const MIN_LEN: f64 = 1e-6;
const SHARED: f64 = 0.05;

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
    pub(crate) laid: Vec<(P2, P2)>,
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

#[derive(Clone, Debug, Default)]
pub(crate) struct Steps {
    pub(crate) shared: Vec<(P2, P2)>,
    pub(crate) drawn: Vec<(P2, P2)>,
}

impl Steps {
    pub(crate) fn on(&self, p: P2) -> bool {
        self.drawn.iter().any(|(a, b)| {
            let long = a.to(*b);
            let along = P2::new(p.x - a.x, p.y - a.y).dot(a.way(*b));
            let off = cross(P2::new(p.x - a.x, p.y - a.y), a.way(*b)).abs();
            long > MIN_LEN && along >= -SHARED && along <= long + SHARED && off <= SHARED
        })
    }

    fn drawn_side(&self, a: P2, b: P2) -> bool {
        self.drawn.iter().any(|step| touches(a, *step) && touches(b, *step))
    }

    fn hold(&self, a: P2, b: P2) -> bool {
        let around = |step: &(P2, P2)| touches(step.0, (a, b)) && touches(step.1, (a, b));
        let within = |step: &(P2, P2)| touches(a, *step) && touches(b, *step);
        self.drawn_side(a, b) || self.shared.iter().any(|step| within(step) || around(step))
    }
}

fn touches(p: P2, (c, d): (P2, P2)) -> bool {
    let long = c.to(d);
    let off = P2::new(p.x - c.x, p.y - c.y);
    let way = c.way(d);
    let along = off.dot(way);
    long > MIN_LEN && along >= -SHARED && along <= long + SHARED && cross(off, way).abs() <= SHARED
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

fn solid_reach(a: P2, b: P2, solid: &dyn Fn(P2) -> bool) -> Option<(f64, f64)> {
    let at = |step: u32| f64::from(step) / f64::from(SAMPLES);
    let first = (0..=SAMPLES).find(|step| solid(a.mix(b, at(*step))))?;
    let last = (0..=SAMPLES)
        .rev()
        .find(|step| solid(a.mix(b, at(*step))))?;
    let low = if first == 0 {
        0.0
    } else {
        bisect_edge(a, b, at(first - 1), at(first), CellState::Void, solid)
    };
    let high = if last == SAMPLES {
        1.0
    } else {
        bisect_edge(a, b, at(last), at(last + 1), CellState::Solid, solid)
    };
    Some((low, high))
}

fn wave_edge(a: P2, b: P2, flip: f64, scale: f64) -> Vec<P2> {
    let eff = safe_scale(scale);
    let len = a.to(b);
    let len_p = len * eff;
    if len_p < WAVE_MIN_PAPER_LEN {
        return vec![a];
    }
    let normal = a.way(b).left();
    let amp = (len_p * AMP_RATIO).clamp(AMP_PAPER_MIN, AMP_PAPER_MAX) / eff;
    let halves = if len_p < LONG_PAPER_LEN { 2.0 } else { 3.0 };
    (0..BEND)
        .map(|step| {
            let t = f64::from(step) / f64::from(BEND);
            a.mix(b, t)
                .along(normal, flip * amp * (halves * PI * t).sin())
        })
        .collect()
}

fn flow(points: &[P2], closed: bool) -> Vec<P2> {
    let count = points.len();
    let get = |index: usize| points.get(index).copied().unwrap_or_default();
    let mut out = Vec::new();
    for index in 0..count.saturating_sub(1) {
        let (a, b) = (get(index), get(index + 1));
        let chord = a.to(b) * 0.5;
        let before = match (index, closed) {
            (0, false) => clamped_ctrl(a, b, chord),
            (0, true) => get(count - 2),
            _ => get(index - 1),
        };
        let after = match (index + 2 < count, closed) {
            (true, _) => get(index + 2),
            (false, true) => get(1),
            (false, false) => clamped_ctrl(b, a, chord),
        };
        out.extend(catmull_edge(before, a, b, after));
    }
    out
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
    steps: &Steps,
    scale: f64,
) -> Shaped {
    shape_with(
        corners,
        target,
        bodies,
        camera,
        solid,
        (AxisRule::KeepStraight, steps),
        scale,
    )
}

pub(crate) fn shape_with(
    corners: &[P2],
    target: &str,
    bodies: &[Body],
    camera: &Camera,
    solid: &dyn Fn(P2) -> bool,
    (rule, steps): (AxisRule, &Steps),
    scale: f64,
) -> Shaped {
    let eff = safe_scale(scale);
    let count = corners.len();
    if count < 3 {
        return Shaped {
            ring: corners.to_vec(),
            breaks: Vec::new(),
            laid: Vec::new(),
        };
    }
    let at = |index: usize| corners.get(index % count).copied().unwrap_or_default();
    let area = signed_area(corners);
    let axis_list = axes(bodies, target, camera);
    let kinds: Vec<Kind> = (0..count)
        .map(|index| {
            let (a, b) = (at(index), at(index + 1));
            let kept = rule == AxisRule::KeepStraight && on_axis(a, b, &axis_list);
            if kept || steps.hold(a, b) {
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
    let cut = |index: usize| kinds.get(index % count) == Some(&Kind::Break);
    let joined = |index: usize| {
        cut(index + count - 1)
            && cut(index)
            && smooth_turn(at(index + count - 1), at(index), at(index + 1))
    };
    let start = (0..count).find(|index| !joined(*index));
    let first = start.unwrap_or(0);
    let mut ring = Vec::new();
    let mut breaks = Vec::new();
    let mut index = first;
    while index < first + count {
        if !cut(index) {
            ring.push(at(index));
            index += 1;
            continue;
        }
        let mut points = vec![at(index)];
        loop {
            index += 1;
            points.push(at(index));
            if index >= first + count || !joined(index) {
                break;
            }
        }
        let (Some(&a), Some(&b)) = (points.first(), points.last()) else {
            continue;
        };
        if start.is_none() || points.len() > 2 {
            let curve = flow(&points, start.is_none());
            ring.extend_from_slice(&curve);
            let mut line = curve;
            line.push(b);
            breaks.push(Path2::Poly(line));
            continue;
        }
        ring.push(a);
        let Some((low, high)) = solid_reach(a, b, solid) else {
            continue;
        };
        let (sa, sb) = (a.mix(b, low), a.mix(b, high));
        let long = sa.to(sb) * eff;
        if long < WAVE_MIN_PAPER_LEN {
            if long >= MIN_BREAK_PAPER_LEN {
                breaks.push(Path2::Line(sa, sb));
            }
            continue;
        }
        let mut line = wave_edge(sa, sb, edge_flip(a, b), eff);
        ring.extend_from_slice(&line);
        ring.push(sb);
        line.push(sb);
        breaks.push(Path2::Poly(line));
    }
    let laid = (0..count)
        .map(|index| (at(index), at(index + 1)))
        .filter(|(a, b)| steps.drawn_side(*a, *b))
        .collect();
    Shaped { ring, breaks, laid }
}

#[cfg(test)]
mod tests {
    use super::{P2, Steps, shape};
    use crate::project::view::camera::Camera;

    #[test]
    fn a_side_on_another_window_or_on_an_outline_stays_straight_and_is_not_drawn() -> Result<(), String> {
        let camera = Camera::named("front").ok_or("no front camera")?;
        let corners = [(0.0, 0.0), (40.0, 0.0), (40.0, 30.0), (0.0, 30.0)];
        let corners: Vec<P2> = corners.iter().map(|(x, y)| P2::new(*x, *y)).collect();
        let side = vec![(P2::new(50.0, 30.0), P2::new(-10.0, 30.0))];
        let none = Steps::default();
        let shared = Steps { shared: side.clone(), drawn: Vec::new() };
        let drawn = Steps { shared: Vec::new(), drawn: side };
        let solid = |_: P2| true;
        let alone = shape(&corners, "", &[], &camera, &solid, &none, 1.0);
        for steps in [shared, drawn] {
            let beside = shape(&corners, "", &[], &camera, &solid, &steps, 1.0);
            if alone.breaks.len() != beside.breaks.len() + 1 {
                return Err(format!("{} and {} breaks", alone.breaks.len(), beside.breaks.len()));
            }
            let top = beside.ring.iter().map(|p| p.y).fold(f64::MIN, f64::max);
            if (top - 30.0).abs() > 1e-9 {
                return Err(format!("the shared side bends to {top}"));
            }
        }
        Ok(())
    }

    #[test]
    fn a_side_on_a_drawn_outline_is_handed_back_so_the_outline_stays() -> Result<(), String> {
        let camera = Camera::named("front").ok_or("no front camera")?;
        let corners = [(0.0, 0.0), (40.0, 0.0), (40.0, 30.0), (0.0, 30.0)];
        let corners: Vec<P2> = corners.iter().map(|(x, y)| P2::new(*x, *y)).collect();
        let line = vec![(P2::new(50.0, 30.0), P2::new(-10.0, 30.0))];
        let solid = |_: P2| true;
        let drawn = Steps { shared: Vec::new(), drawn: line.clone() };
        let shared = Steps { shared: line, drawn: Vec::new() };
        let on = shape(&corners, "", &[], &camera, &solid, &drawn, 1.0);
        let off = shape(&corners, "", &[], &camera, &solid, &shared, 1.0);
        if on.laid.len() != 1 || !off.laid.is_empty() {
            return Err(format!("{} and {} sides handed back", on.laid.len(), off.laid.len()));
        }
        Ok(())
    }
}
