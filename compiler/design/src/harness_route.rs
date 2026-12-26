use std::cmp::Ordering;
use std::collections::BinaryHeap;
use std::f64::consts::PI;

use serde::{Deserialize, Serialize};

const COPPER_RHO_OHM_M: f64 = 1.7241e-8;
const SERVICE_LOOP_FACTOR: f64 = 1.10;
const DEFAULT_BEND_MULT: f64 = 4.0;
const ARC_SAMPLES: u32 = 6;
const EPS: f64 = 1e-6;
const INTERIOR_EPS: f64 = 1e-9;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WireSpec {
    pub name: String,
    pub gauge_awg: u8,
    pub outer_d_mm: f64,
    pub min_bend_r_mm: f64,
    pub start: [f64; 3],
    pub end: [f64; 3],
    pub current_a: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ObstacleBox {
    pub name: String,
    pub min: [f64; 3],
    pub max: [f64; 3],
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RoutedWire {
    pub name: String,
    pub waypoints: Vec<[f64; 3]>,
    pub length_mm: f64,
    pub min_achieved_bend_r_mm: f64,
    pub clearance_ok: bool,
    pub bend_ok: bool,
    pub voltage_drop_v: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HarnessBundle {
    pub wires: Vec<RoutedWire>,
    pub total_length_mm: f64,
    pub all_clear: bool,
    pub all_bend_ok: bool,
}

#[derive(Clone, Copy)]
struct BoxBounds {
    lo: [f64; 3],
    hi: [f64; 3],
}

#[derive(Clone, Copy)]
struct QueueEntry {
    f: f64,
    g: f64,
    idx: usize,
    dir: u8,
}

impl PartialEq for QueueEntry {
    fn eq(&self, other: &Self) -> bool {
        self.f.total_cmp(&other.f) == Ordering::Equal
            && self.g.total_cmp(&other.g) == Ordering::Equal
            && self.idx == other.idx
            && self.dir == other.dir
    }
}

impl Eq for QueueEntry {}

impl PartialOrd for QueueEntry {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for QueueEntry {
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .f
            .total_cmp(&self.f)
            .then_with(|| other.g.total_cmp(&self.g))
            .then_with(|| other.idx.cmp(&self.idx))
            .then_with(|| other.dir.cmp(&self.dir))
    }
}

#[must_use]
pub fn default_min_bend_r_mm(outer_d_mm: f64) -> f64 {
    DEFAULT_BEND_MULT * outer_d_mm.max(0.0)
}

#[must_use]
pub fn awg_resistance_ohm_per_m(gauge_awg: u8) -> f64 {
    let d_mm = 0.127 * 92.0_f64.powf((36.0 - f64::from(gauge_awg)) / 39.0);
    let r_m = d_mm * 0.5e-3;
    COPPER_RHO_OHM_M / (PI * r_m * r_m)
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn add(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn scale(v: [f64; 3], s: f64) -> [f64; 3] {
    [v[0] * s, v[1] * s, v[2] * s]
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0].mul_add(b[0], a[1].mul_add(b[1], a[2] * b[2]))
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1].mul_add(b[2], -(a[2] * b[1])),
        a[2].mul_add(b[0], -(a[0] * b[2])),
        a[0].mul_add(b[1], -(a[1] * b[0])),
    ]
}

fn norm(v: [f64; 3]) -> f64 {
    dot(v, v).sqrt()
}

fn dist(a: [f64; 3], b: [f64; 3]) -> f64 {
    norm(sub(a, b))
}

fn normalize(v: [f64; 3]) -> Option<[f64; 3]> {
    let n = norm(v);
    (n.is_finite() && n > 1e-12).then(|| scale(v, 1.0 / n))
}

fn manhattan(a: [f64; 3], b: [f64; 3]) -> f64 {
    (a[0] - b[0]).abs() + (a[1] - b[1]).abs() + (a[2] - b[2]).abs()
}

fn inflate_box(obs: &ObstacleBox, pad: f64) -> BoxBounds {
    let ([x0, y0, z0], [x1, y1, z1]) = (obs.min, obs.max);
    BoxBounds {
        lo: [x0.min(x1) - pad, y0.min(y1) - pad, z0.min(z1) - pad],
        hi: [x0.max(x1) + pad, y0.max(y1) + pad, z0.max(z1) + pad],
    }
}

fn point_inside(p: [f64; 3], b: BoxBounds, tol: f64) -> bool {
    let ([px, py, pz], [lx, ly, lz], [hx, hy, hz]) = (p, b.lo, b.hi);
    px > lx + tol
        && px < hx - tol
        && py > ly + tol
        && py < hy - tol
        && pz > lz + tol
        && pz < hz - tol
}

fn segment_penetrates_box(a: [f64; 3], b: [f64; 3], bounds: BoxBounds, tol: f64) -> bool {
    let (mut t0, mut t1) = (0.0_f64, 1.0_f64);
    for ((ak, bk), (lk, hk)) in a
        .into_iter()
        .zip(b)
        .zip(bounds.lo.into_iter().zip(bounds.hi))
    {
        let d = bk - ak;
        if d.abs() <= 1e-12 {
            if ak <= lk + tol || ak >= hk - tol {
                return false;
            }
            continue;
        }
        let inv = 1.0 / d;
        let (s0, s1) = ((lk + tol - ak) * inv, (hk - tol - ak) * inv);
        let (near, far) = if s0 <= s1 { (s0, s1) } else { (s1, s0) };
        t0 = t0.max(near);
        t1 = t1.min(far);
        if t0 >= t1 {
            return false;
        }
    }
    t0 < t1
}

#[must_use]
pub fn segment_intersects_box(a: [f64; 3], b: [f64; 3], lo: [f64; 3], hi: [f64; 3]) -> bool {
    let bounds = BoxBounds {
        lo: [lo[0].min(hi[0]), lo[1].min(hi[1]), lo[2].min(hi[2])],
        hi: [lo[0].max(hi[0]), lo[1].max(hi[1]), lo[2].max(hi[2])],
    };
    segment_penetrates_box(a, b, bounds, INTERIOR_EPS)
}

fn segment_clear(a: [f64; 3], b: [f64; 3], boxes: &[BoxBounds]) -> bool {
    !boxes
        .iter()
        .any(|&bx| segment_penetrates_box(a, b, bx, EPS))
}

fn polyline_clear(pts: &[[f64; 3]], boxes: &[BoxBounds]) -> bool {
    pts.windows(2)
        .all(|w| !matches!(w, [a, b] if !segment_clear(*a, *b, boxes)))
}

fn finite3(v: [f64; 3]) -> bool {
    v.iter().all(|c| c.is_finite())
}

fn validate_inputs(
    wire: &WireSpec,
    obstacles: &[ObstacleBox],
    clearance_mm: f64,
) -> Result<(), String> {
    if !wire.outer_d_mm.is_finite() || wire.outer_d_mm <= 0.0 {
        return Err(format!(
            "wire `{}` has invalid outer diameter {}",
            wire.name, wire.outer_d_mm
        ));
    }
    if !wire.min_bend_r_mm.is_finite() || wire.min_bend_r_mm < 0.0 {
        return Err(format!(
            "wire `{}` has invalid min bend radius {}",
            wire.name, wire.min_bend_r_mm
        ));
    }
    if !wire.current_a.is_finite()
        || wire.current_a < 0.0
        || !clearance_mm.is_finite()
        || clearance_mm < 0.0
    {
        return Err(format!(
            "wire `{}` has invalid current or clearance",
            wire.name
        ));
    }
    if !finite3(wire.start) || !finite3(wire.end) {
        return Err(format!("wire `{}` has non-finite endpoint", wire.name));
    }
    for obs in obstacles {
        if !finite3(obs.min) || !finite3(obs.max) {
            return Err(format!("obstacle `{}` has non-finite bounds", obs.name));
        }
        let raw = inflate_box(obs, 0.0);
        if point_inside(wire.start, raw, EPS) || point_inside(wire.end, raw, EPS) {
            return Err(format!(
                "wire `{}` endpoint lies inside obstacle `{}`",
                wire.name, obs.name
            ));
        }
    }
    Ok(())
}

fn axis_coords(start: f64, end: f64, boxes: &[BoxBounds], axis: usize) -> Vec<f64> {
    let mut vals = Vec::with_capacity(2 + boxes.len() * 2);
    vals.push(start);
    vals.push(end);
    for b in boxes {
        if let Some(&lo) = b.lo.get(axis) {
            vals.push(lo);
        }
        if let Some(&hi) = b.hi.get(axis) {
            vals.push(hi);
        }
    }
    vals.sort_by(f64::total_cmp);
    let mut unique: Vec<f64> = Vec::with_capacity(vals.len());
    for v in vals {
        if unique.last().is_none_or(|&prev| (v - prev).abs() > EPS) {
            unique.push(v);
        }
    }
    unique
}

fn coord_index(coords: &[f64], target: f64) -> Option<usize> {
    coords
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| (*a - target).abs().total_cmp(&(*b - target).abs()))
        .map(|(i, _)| i)
}

fn grid_pt(
    xs: &[f64],
    ys: &[f64],
    zs: &[f64],
    ix: usize,
    iy: usize,
    iz: usize,
) -> Option<[f64; 3]> {
    Some([*xs.get(ix)?, *ys.get(iy)?, *zs.get(iz)?])
}

fn astar_orthogonal(
    start: [f64; 3],
    end: [f64; 3],
    boxes: &[BoxBounds],
    bend_penalty: f64,
) -> Option<Vec<[f64; 3]>> {
    let small_axes = start
        .into_iter()
        .zip(end)
        .filter(|(a, b)| (a - b).abs() <= EPS)
        .count();
    if small_axes >= 2 && segment_clear(start, end, boxes) {
        return Some(if dist(start, end) <= EPS {
            vec![start]
        } else {
            vec![start, end]
        });
    }
    let xs = axis_coords(start[0], end[0], boxes, 0);
    let ys = axis_coords(start[1], end[1], boxes, 1);
    let zs = axis_coords(start[2], end[2], boxes, 2);
    let (nx, ny, nz) = (xs.len(), ys.len(), zs.len());
    let (sx, sy, sz) = (
        coord_index(&xs, start[0])?,
        coord_index(&ys, start[1])?,
        coord_index(&zs, start[2])?,
    );
    let (tx, ty, tz) = (
        coord_index(&xs, end[0])?,
        coord_index(&ys, end[1])?,
        coord_index(&zs, end[2])?,
    );
    let node_id = |ix: usize, iy: usize, iz: usize| (ix * ny + iy) * nz + iz;
    let total_states = nx.checked_mul(ny)?.checked_mul(nz)?.checked_mul(7)?;
    let (start_idx, goal_idx) = (node_id(sx, sy, sz), node_id(tx, ty, tz));
    let mut g_best = vec![f64::INFINITY; total_states];
    let mut parent = vec![usize::MAX; total_states];
    let mut heap = BinaryHeap::new();
    let start_state = start_idx * 7 + 6;
    if let Some(s) = g_best.get_mut(start_state) {
        *s = 0.0;
    }
    heap.push(QueueEntry {
        f: manhattan(start, end),
        g: 0.0,
        idx: start_idx,
        dir: 6,
    });

    let mut goal_state = None;
    while let Some(cur) = heap.pop() {
        let cur_state = cur.idx * 7 + usize::from(cur.dir);
        if g_best
            .get(cur_state)
            .is_some_and(|&best| cur.g > best + 1e-9)
        {
            continue;
        }
        if cur.idx == goal_idx {
            goal_state = Some(cur_state);
            break;
        }
        let (iz, iy, ix) = (cur.idx % nz, (cur.idx / nz) % ny, cur.idx / (ny * nz));
        let Some(p_cur) = grid_pt(&xs, &ys, &zs, ix, iy, iz) else {
            continue;
        };
        let steps = [
            (ix + 1 < nx, ix.saturating_add(1), iy, iz, 0_u8),
            (ix > 0, ix.saturating_sub(1), iy, iz, 1_u8),
            (iy + 1 < ny, ix, iy.saturating_add(1), iz, 2_u8),
            (iy > 0, ix, iy.saturating_sub(1), iz, 3_u8),
            (iz + 1 < nz, ix, iy, iz.saturating_add(1), 4_u8),
            (iz > 0, ix, iy, iz.saturating_sub(1), 5_u8),
        ];
        for (ok, nix, niy, niz, ndir) in steps {
            if !ok {
                continue;
            }
            let Some(p_next) = grid_pt(&xs, &ys, &zs, nix, niy, niz) else {
                continue;
            };
            if !segment_clear(p_cur, p_next, boxes) {
                continue;
            }
            let turn = if cur.dir < 6 && cur.dir != ndir {
                bend_penalty
            } else {
                0.0
            };
            let ng = cur.g + dist(p_cur, p_next) + turn;
            let nidx = node_id(nix, niy, niz);
            let nstate = nidx * 7 + usize::from(ndir);
            if g_best.get(nstate).is_some_and(|&best| ng + 1e-9 < best) {
                if let Some(s) = g_best.get_mut(nstate) {
                    *s = ng;
                }
                if let Some(p) = parent.get_mut(nstate) {
                    *p = cur_state;
                }
                heap.push(QueueEntry {
                    f: ng + manhattan(p_next, end),
                    g: ng,
                    idx: nidx,
                    dir: ndir,
                });
            }
        }
    }

    let mut state = goal_state?;
    let mut rev = Vec::new();
    while state != usize::MAX {
        let idx = state / 7;
        if let Some(pt) = grid_pt(&xs, &ys, &zs, idx / (ny * nz), (idx / nz) % ny, idx % nz) {
            rev.push(pt);
        }
        state = parent.get(state).copied().unwrap_or(usize::MAX);
    }
    rev.reverse();
    if let Some(first) = rev.first_mut() {
        *first = start;
    }
    if let Some(last) = rev.last_mut() {
        *last = end;
    }
    Some(simplify_collinear(rev))
}

fn simplify_collinear(pts: Vec<[f64; 3]>) -> Vec<[f64; 3]> {
    let mut dedup: Vec<[f64; 3]> = Vec::with_capacity(pts.len());
    for p in pts {
        if dedup.last().is_none_or(|&prev| dist(prev, p) > EPS) {
            dedup.push(p);
        }
    }
    if dedup.len() <= 2 {
        return dedup;
    }
    let mut out = Vec::with_capacity(dedup.len());
    if let Some(&first) = dedup.first() {
        out.push(first);
    }
    for win in dedup.windows(3) {
        let [a, b, c] = match win {
            [a, b, c] => [*a, *b, *c],
            _ => continue,
        };
        let (ab, bc) = (sub(b, a), sub(c, b));
        if norm(cross(ab, bc)) > 1e-6 * (norm(ab) * norm(bc)).max(1.0) || dot(ab, bc) < 0.0 {
            out.push(b);
        }
    }
    if let Some(&last) = dedup.last() {
        out.push(last);
    }
    out
}

fn push_pt(out: &mut Vec<[f64; 3]>, p: [f64; 3]) {
    if out.last().is_none_or(|&prev| dist(prev, p) > 1e-7) {
        out.push(p);
    }
}

fn seg_len(w: &[[f64; 3]]) -> f64 {
    match w {
        [a, b] => dist(*a, *b),
        _ => 0.0,
    }
}

fn arc_samples(
    curr: [f64; 3],
    d1: [f64; 3],
    d2: [f64; 3],
    alpha: f64,
    t: f64,
) -> Option<(f64, Vec<[f64; 3]>)> {
    let (tan_half, sin_half) = ((alpha * 0.5).tan(), (alpha * 0.5).sin());
    if tan_half <= 1e-9 || sin_half <= 1e-9 {
        return None;
    }
    let r = t * tan_half;
    let center = add(curr, scale(normalize(add(d1, d2))?, r / sin_half));
    let v1 = sub(add(curr, scale(d1, t)), center);
    let v2 = sub(add(curr, scale(d2, t)), center);
    let e1 = normalize(v1)?;
    let e2 = normalize(sub(v2, scale(e1, dot(v2, e1))))?;
    let sweep = PI - alpha;
    let mut pts = Vec::with_capacity(usize::try_from(ARC_SAMPLES).unwrap_or(6) + 1);
    for i in 0..=ARC_SAMPLES {
        let th = sweep * (f64::from(i) / f64::from(ARC_SAMPLES));
        pts.push(add(
            center,
            add(scale(e1, r * th.cos()), scale(e2, r * th.sin())),
        ));
    }
    Some((r, pts))
}

fn smooth_path(
    pts: &[[f64; 3]],
    min_r_req: f64,
    clear_boxes: &[BoxBounds],
) -> (Vec<[f64; 3]>, f64) {
    if pts.len() <= 2 {
        return (pts.to_vec(), f64::INFINITY);
    }
    let lens: Vec<f64> = pts.windows(2).map(seg_len).collect();
    let mut out = Vec::with_capacity(pts.len() * (usize::try_from(ARC_SAMPLES).unwrap_or(6) + 1));
    if let Some(&first) = pts.first() {
        out.push(first);
    }
    let mut min_r = f64::INFINITY;
    let last_k = pts.len().saturating_sub(2);
    for k in 1..=last_k {
        let (Some(&prev), Some(&curr), Some(&next)) = (pts.get(k - 1), pts.get(k), pts.get(k + 1))
        else {
            continue;
        };
        let (Some(d1), Some(d2)) = (normalize(sub(prev, curr)), normalize(sub(next, curr))) else {
            push_pt(&mut out, curr);
            continue;
        };
        let alpha = dot(d1, d2).clamp(-1.0, 1.0).acos();
        if alpha <= 1e-4 || PI - alpha <= 1e-4 {
            push_pt(&mut out, curr);
            continue;
        }
        let l_in = lens.get(k - 1).copied().unwrap_or(0.0);
        let l_out = lens.get(k).copied().unwrap_or(0.0);
        let avail = (if k == 1 { l_in } else { l_in * 0.5 }).min(if k == last_k {
            l_out
        } else {
            l_out * 0.5
        });
        let mut t = (if min_r_req > 0.0 {
            min_r_req / (alpha * 0.5).tan()
        } else {
            0.0
        })
        .min(avail);
        let mut chosen = None;
        for _ in 0..10 {
            if t <= EPS {
                break;
            }
            if let Some((r, samples)) = arc_samples(curr, d1, d2, alpha, t)
                && polyline_clear(&samples, clear_boxes)
            {
                chosen = Some((r, samples));
                break;
            }
            t *= 0.5;
        }
        if let Some((r, samples)) = chosen {
            min_r = min_r.min(r);
            for sp in samples {
                push_pt(&mut out, sp);
            }
        } else {
            min_r = 0.0;
            push_pt(&mut out, curr);
        }
    }
    if let Some(&last) = pts.last() {
        push_pt(&mut out, last);
    }
    (out, min_r)
}

fn evaluate_candidate(
    wire: &WireSpec,
    raw: &[[f64; 3]],
    min_r_req: f64,
    clear_boxes: &[BoxBounds],
) -> RoutedWire {
    let (waypoints, min_achieved_bend_r_mm) = smooth_path(raw, min_r_req, clear_boxes);
    let clearance_ok = polyline_clear(&waypoints, clear_boxes);
    let bend_ok = min_achieved_bend_r_mm >= min_r_req - EPS;
    let length_mm = waypoints.windows(2).map(seg_len).sum::<f64>() * SERVICE_LOOP_FACTOR;
    let voltage_drop_v =
        wire.current_a * awg_resistance_ohm_per_m(wire.gauge_awg) * (length_mm * 1e-3);
    RoutedWire {
        name: wire.name.clone(),
        waypoints,
        length_mm,
        min_achieved_bend_r_mm,
        clearance_ok,
        bend_ok,
        voltage_drop_v,
    }
}

fn better_route(a: &RoutedWire, b: &RoutedWire) -> bool {
    (a.clearance_ok, a.bend_ok) > (b.clearance_ok, b.bend_ok)
        || ((a.clearance_ok, a.bend_ok) == (b.clearance_ok, b.bend_ok)
            && (a.min_achieved_bend_r_mm > b.min_achieved_bend_r_mm + EPS
                || ((a.min_achieved_bend_r_mm - b.min_achieved_bend_r_mm).abs() <= EPS
                    && a.length_mm < b.length_mm)))
}

pub fn route_wire(
    wire: &WireSpec,
    obstacles: &[ObstacleBox],
    clearance_mm: f64,
) -> Result<RoutedWire, String> {
    validate_inputs(wire, obstacles, clearance_mm)?;
    let pad = wire.outer_d_mm * 0.5 + clearance_mm;
    let min_r_req = if wire.min_bend_r_mm > 0.0 {
        wire.min_bend_r_mm
    } else {
        default_min_bend_r_mm(wire.outer_d_mm)
    };
    let clear_boxes: Vec<BoxBounds> = obstacles.iter().map(|o| inflate_box(o, pad)).collect();
    let extra_boxes: Vec<BoxBounds> = obstacles
        .iter()
        .map(|o| {
            let expanded = inflate_box(o, pad + min_r_req);
            if point_inside(wire.start, expanded, EPS) || point_inside(wire.end, expanded, EPS) {
                inflate_box(o, pad)
            } else {
                expanded
            }
        })
        .collect();
    let mut best: Option<RoutedWire> = None;
    for boxes in [&extra_boxes, &clear_boxes] {
        if let Some(raw) = astar_orthogonal(wire.start, wire.end, boxes, min_r_req * 0.25) {
            let cand = evaluate_candidate(wire, &raw, min_r_req, &clear_boxes);
            if cand.clearance_ok && cand.bend_ok && best.is_none() {
                return Ok(cand);
            }
            if best.as_ref().is_none_or(|prev| better_route(&cand, prev)) {
                best = Some(cand);
            }
        }
    }
    best.ok_or_else(|| format!("no obstacle-free path found for wire `{}`", wire.name))
}

pub fn route_harness(
    wires: &[WireSpec],
    obstacles: &[ObstacleBox],
    clearance_mm: f64,
) -> Result<HarnessBundle, String> {
    let mut routed = Vec::with_capacity(wires.len());
    let (mut total_length_mm, mut all_clear, mut all_bend_ok) = (0.0, true, true);
    for wire in wires {
        let item = route_wire(wire, obstacles, clearance_mm)?;
        total_length_mm += item.length_mm;
        all_clear &= item.clearance_ok;
        all_bend_ok &= item.bend_ok;
        routed.push(item);
    }
    Ok(HarnessBundle {
        wires: routed,
        total_length_mm,
        all_clear,
        all_bend_ok,
    })
}

#[cfg(test)]
#[path = "harness_route.test.rs"]
mod tests;
