use std::f64::consts::PI;

use super::{LoopInfo, inspect, island_indices, orient, point_seg_sq};
use crate::flat::P2;
use crate::section::Loop;

const SMALL_SEAL_PAPER: f64 = 6.0;
const SMALL_METAL_PAPER: f64 = 10.0;
const LARGE_METAL_START: f64 = 20.0;
const LARGE_METAL_FULL: f64 = 55.0;
const LARGE_METAL_BASE: f64 = 2.5;
const LARGE_METAL_MIN_AREA: f64 = 1000.0;
const MAX_LARGE_GAP: f64 = 4.5;
const MIN_FINE_GAP: f64 = 0.55;
const MIN_METAL_GAP: f64 = 1.2;
const CIRCLE_ROUNDNESS: f64 = 0.90;
const SEAL_SECTION_DEPTH: f64 = 4.0;

#[derive(Clone, Copy, Debug)]
pub(in crate::sheet::hatch) enum ThinRule {
    Hydraulic(f64),
    Section { hydraulic: f64, min_depth: f64 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::sheet::hatch) enum HatchKind {
    Metal,
    Soft,
}

const HULL_DEDUP: f64 = 1e-6;
const WIDTH_SLACK: f64 = 1e-3;
const AKL_MIN: usize = 32;

#[derive(Clone, Copy)]
struct HalfPlane {
    dx: f64,
    dy: f64,
    c: f64,
}

impl HalfPlane {
    fn holds(self, p: P2) -> bool {
        self.dx.mul_add(p.y, (-self.dy).mul_add(p.x, self.c)) > 0.0
    }
}

fn oct_half_planes(pts: &[P2]) -> Option<([HalfPlane; 8], usize)> {
    let first = *pts.first()?;
    if !first.x.is_finite() || !first.y.is_finite() {
        return None;
    }
    let (mut min_x, mut max_x, mut min_y, mut max_y) = (first, first, first, first);
    let (mut min_s, mut max_s, mut min_d, mut max_d) = (first, first, first, first);
    let (mut min_sv, mut max_sv) = (first.x + first.y, first.x + first.y);
    let (mut min_dv, mut max_dv) = (first.x - first.y, first.x - first.y);
    let mut max_abs = first.x.abs().max(first.y.abs());
    for &p in pts.iter().skip(1) {
        if !p.x.is_finite() || !p.y.is_finite() {
            return None;
        }
        max_abs = max_abs.max(p.x.abs().max(p.y.abs()));
        if p.x < min_x.x || (p.x <= min_x.x && p.y < min_x.y) {
            min_x = p;
        }
        if p.x > max_x.x || (p.x >= max_x.x && p.y > max_x.y) {
            max_x = p;
        }
        if p.y < min_y.y || (p.y <= min_y.y && p.x < min_y.x) {
            min_y = p;
        }
        if p.y > max_y.y || (p.y >= max_y.y && p.x > max_y.x) {
            max_y = p;
        }
        let s = p.x + p.y;
        if s < min_sv {
            min_sv = s;
            min_s = p;
        }
        if s > max_sv {
            max_sv = s;
            max_s = p;
        }
        let d = p.x - p.y;
        if d < min_dv {
            min_dv = d;
            min_d = p;
        }
        if d > max_dv {
            max_dv = d;
            max_d = p;
        }
    }
    if max_x.x - min_x.x <= 2.0 * HULL_DEDUP || max_y.y - min_y.y <= 2.0 * HULL_DEDUP {
        return None;
    }
    let mut poly = [first; 8];
    let mut m = 0usize;
    for p in [min_x, min_s, min_y, max_d, max_x, max_s, max_y, min_d] {
        let dup = m > 0
            && poly
                .get(m - 1)
                .is_some_and(|prev| (p.x - prev.x).abs() <= 1e-12 && (p.y - prev.y).abs() <= 1e-12);
        if !dup && let Some(slot) = poly.get_mut(m) {
            *slot = p;
            m += 1;
        }
    }
    if m >= 2
        && let (Some(h), Some(t)) = (poly.first(), poly.get(m - 1))
        && (h.x - t.x).abs() <= 1e-12
        && (h.y - t.y).abs() <= 1e-12
    {
        m -= 1;
    }
    if m < 3 {
        return None;
    }
    let mut planes = [HalfPlane {
        dx: 0.0,
        dy: 0.0,
        c: 0.0,
    }; 8];
    let mut ne = 0usize;
    let fp = 64.0 * f64::EPSILON * max_abs.max(1.0);
    for i in 0..m {
        let (Some(&a), Some(&b)) = (poly.get(i), poly.get((i + 1) % m)) else {
            return None;
        };
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let elen = dx.mul_add(dx, dy * dy).sqrt();
        if elen > 1e-12 {
            let margin = HULL_DEDUP.mul_add(elen, fp * elen);
            if let Some(slot) = planes.get_mut(ne) {
                *slot = HalfPlane {
                    dx,
                    dy,
                    c: dy.mul_add(a.x, -(dx * a.y)) - margin,
                };
                ne += 1;
            }
        }
    }
    (ne >= 3).then_some((planes, ne))
}

fn convex_hull(pts: &[P2]) -> Vec<P2> {
    if pts.len() < 3 {
        let mut small = pts.to_vec();
        small.sort_unstable_by(|a, b| a.x.total_cmp(&b.x).then_with(|| a.y.total_cmp(&b.y)));
        small.dedup_by(|a, b| a.to(*b) < HULL_DEDUP);
        return small;
    }
    let mut kept = if pts.len() > AKL_MIN
        && let Some((planes, ne)) = oct_half_planes(pts)
        && let Some(active) = planes.get(..ne)
    {
        let mut buf = Vec::with_capacity(pts.len().min(512));
        for (i, &p) in pts.iter().enumerate() {
            if !active.iter().all(|hp| hp.holds(p)) {
                if buf.len() == buf.capacity() {
                    buf.reserve(pts.len() - i);
                }
                buf.push(p);
            }
        }
        buf
    } else {
        pts.to_vec()
    };
    kept.sort_unstable_by(|a, b| a.x.total_cmp(&b.x).then_with(|| a.y.total_cmp(&b.y)));
    kept.dedup_by(|a, b| a.to(*b) < HULL_DEDUP);
    if kept.len() < 3 {
        return kept;
    }
    let mut hull = Vec::with_capacity(kept.len() + 1);
    for &p in &kept {
        while let [.., a, b] = hull.as_slice() {
            if orient(*a, *b, p) <= 0.0 {
                hull.pop();
            } else {
                break;
            }
        }
        hull.push(p);
    }
    let t = hull.len() + 1;
    for &p in kept.iter().rev().skip(1) {
        while hull.len() >= t {
            let (Some(a), Some(b)) = (hull.get(hull.len() - 2), hull.last()) else {
                break;
            };
            if orient(*a, *b, p) <= 0.0 {
                hull.pop();
            } else {
                break;
            }
        }
        hull.push(p);
    }
    hull.pop();
    hull
}

pub(in crate::sheet::hatch) fn min_width(poly: &[P2]) -> f64 {
    let hull = convex_hull(poly);
    let h = hull.len();
    if h < 3 {
        return 0.0;
    }
    let mut best = f64::MAX;
    let mut k = 1 % h;
    for i in 0..h {
        let (Some(&a), Some(&b)) = (hull.get(i), hull.get((i + 1) % h)) else {
            continue;
        };
        let len = a.to(b);
        if len < 1e-9 {
            continue;
        }
        let mut cur = hull.get(k).map_or(0.0, |p| orient(a, b, *p));
        let mut steps = 0usize;
        while steps < h {
            let nk = (k + 1) % h;
            let nxt = hull.get(nk).map_or(cur, |p| orient(a, b, *p));
            if nxt > cur {
                k = nk;
                cur = nxt;
                steps += 1;
            } else {
                break;
            }
        }
        let span = cur.abs() / len;
        best = best.min(span);
    }
    if best.is_finite() { best } else { 0.0 }
}

fn group_metrics(group: &[usize], infos: &[LoopInfo]) -> (f64, f64) {
    group.iter().fold((0.0, 0.0), |(area, perim), idx| {
        let Some(info) = infos.get(*idx) else {
            return (area, perim);
        };
        let next_area = if info.depth.is_multiple_of(2) {
            area + info.area
        } else {
            area - info.area
        };
        (next_area, perim + info.perim)
    })
}

fn reach_of(from: P2, way: P2, sides: &[(P2, P2)]) -> Option<f64> {
    sides
        .iter()
        .filter_map(|(a, b)| {
            let run = P2::new(b.x - a.x, b.y - a.y);
            let turn = way.x.mul_add(run.y, -(way.y * run.x));
            let off = P2::new(a.x - from.x, a.y - from.y);
            let far = off.x.mul_add(run.y, -(off.y * run.x)) / turn;
            let part = off.x.mul_add(way.y, -(off.y * way.x)) / turn;
            (turn.abs() > HULL_DEDUP && far > HULL_DEDUP && (0.0..=1.0).contains(&part))
                .then_some(far)
        })
        .min_by(f64::total_cmp)
}

fn thickest(group: &[usize], infos: &[LoopInfo]) -> f64 {
    let loops = group.iter().filter_map(|idx| infos.get(*idx));
    let sides: Vec<(P2, P2)> = loops
        .flat_map(|info| {
            let next = info.poly.iter().copied().cycle().skip(1);
            info.poly.iter().copied().zip(next)
        })
        .filter(|(a, b)| a.to(*b) > HULL_DEDUP)
        .collect();
    let inside = |p: P2| {
        let crossed = sides.iter().filter(|(a, b)| {
            (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x).mul_add((p.y - a.y) / (b.y - a.y), a.x)
        });
        crossed.count() % 2 == 1
    };
    let mut most = 0.0_f64;
    for (a, b) in &sides {
        let from = a.mix(*b, 0.5);
        let left = a.way(*b).left();
        for way in [left, P2::new(-left.x, -left.y)] {
            let Some(far) = reach_of(from, way, &sides).filter(|far| *far > most) else {
                continue;
            };
            let middle = from.along(way, far / 2.0);
            if inside(middle) {
                let near = sides
                    .iter()
                    .map(|(a, b)| point_seg_sq(middle, *a, *b))
                    .fold(f64::MAX, f64::min);
                most = most.max(2.0 * near.sqrt());
            }
        }
    }
    most
}

fn group_is_thin(group: &[usize], infos: &[LoopInfo], rule: ThinRule) -> bool {
    let (area, perim) = group_metrics(group, infos);
    let hydraulic = 2.0 * area.max(0.0) / perim.max(1e-9);
    match rule {
        ThinRule::Hydraulic(limit) => {
            if group.len() == 1 {
                let depth = group
                    .first()
                    .and_then(|idx| infos.get(*idx))
                    .map_or(0.0, |info| min_width(&info.poly));
                hydraulic <= limit && depth <= limit
            } else {
                hydraulic <= limit && thickest(group, infos) <= limit + WIDTH_SLACK
            }
        }
        ThinRule::Section {
            hydraulic: limit,
            min_depth,
        } => {
            let outer = group.first().and_then(|idx| infos.get(*idx));
            let depth = outer.map_or(0.0, |info| min_width(&info.poly));
            hydraulic <= limit && depth < min_depth
        }
    }
}

pub(in crate::sheet::hatch) fn is_solid_region(
    infos: &[LoopInfo],
    kind: HatchKind,
    scale: f64,
    solid_limit: f64,
    soft_limit: f64,
) -> bool {
    if infos.is_empty() {
        return false;
    }
    let s = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    let rule = match kind {
        HatchKind::Soft => ThinRule::Section {
            hydraulic: soft_limit / s,
            min_depth: SEAL_SECTION_DEPTH,
        },
        HatchKind::Metal => ThinRule::Hydraulic(solid_limit / s),
    };
    island_indices(infos)
        .into_iter()
        .all(|group| group_is_thin(&group, infos, rule))
}

pub(in crate::sheet::hatch) fn split_thin(
    loops: Vec<Loop>,
    rule: ThinRule,
) -> (Vec<Loop>, Vec<Loop>) {
    if loops.is_empty() {
        return (Vec::new(), Vec::new());
    }
    let infos = inspect(&loops);
    let mut flags = vec![false; loops.len()];
    for group in island_indices(&infos) {
        if group_is_thin(&group, &infos, rule) {
            for idx in group {
                if let Some(flag) = flags.get_mut(idx) {
                    *flag = true;
                }
            }
        }
    }
    let mut thin = Vec::new();
    let mut thick = Vec::new();
    for (item, is_thin) in loops.into_iter().zip(flags) {
        if is_thin {
            thin.push(item);
        } else {
            thick.push(item);
        }
    }
    (thin, thick)
}

fn is_round_island(group_len: usize, area: f64, perim: f64) -> bool {
    let roundness = 4.0 * PI * area.max(0.0) / (perim * perim).max(1e-9);
    group_len == 1 && roundness >= CIRCLE_ROUNDNESS
}

fn large_metal_gap(base_gap: f64, depth: f64, area: f64) -> f64 {
    if depth <= LARGE_METAL_START || area < LARGE_METAL_MIN_AREA {
        return base_gap;
    }
    let t = ((depth - LARGE_METAL_START) / (LARGE_METAL_FULL - LARGE_METAL_START)).clamp(0.0, 1.0);
    let scaled = t.mul_add(MAX_LARGE_GAP - LARGE_METAL_BASE, LARGE_METAL_BASE);
    base_gap.max(scaled).min(MAX_LARGE_GAP)
}

fn island_gap(
    group_len: usize,
    area: f64,
    perim: f64,
    depth: f64,
    (metal_depth, metal_area): (f64, f64),
    base_gap: f64,
    kind: HatchKind,
) -> f64 {
    let gap = match kind {
        HatchKind::Soft if depth > 0.0 && depth <= SMALL_SEAL_PAPER => {
            base_gap.min((depth / 5.0).max(MIN_FINE_GAP))
        }
        HatchKind::Metal => {
            if is_round_island(group_len, area, perim) && depth > 0.0 && depth <= SMALL_METAL_PAPER
            {
                base_gap.min((depth / 6.5).max(MIN_FINE_GAP))
            } else if metal_depth > 0.0 && metal_depth <= SMALL_METAL_PAPER {
                let cap = if base_gap > crate::norm::HATCH.0 + 1e-6 {
                    (metal_depth / 2.8).max(MIN_METAL_GAP)
                } else {
                    (metal_depth / 4.0).max(MIN_METAL_GAP)
                };
                base_gap.min(cap).max(MIN_METAL_GAP)
            } else {
                let (span, cut_area) = if metal_depth > 0.0 {
                    (metal_depth, metal_area)
                } else {
                    (depth, area.max(0.0))
                };
                large_metal_gap(base_gap, span, cut_area).max(MIN_METAL_GAP)
            }
        }
        _ => base_gap,
    };
    (gap * 100.0).round() / 100.0
}

pub(in crate::sheet::hatch) fn resolved_pitches(
    infos: &[LoopInfo],
    fine: f64,
    kind: HatchKind,
    scale: f64,
    base_pitch: f64,
    scales: &[f64; 4],
    (solid_limit, soft_limit): (f64, f64),
) -> Vec<[f64; 4]> {
    let s = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    let rule = match kind {
        HatchKind::Soft => ThinRule::Section {
            hydraulic: soft_limit / s,
            min_depth: SEAL_SECTION_DEPTH,
        },
        HatchKind::Metal => ThinRule::Hydraulic(solid_limit / s),
    };
    let kept: Vec<(usize, f64, f64, f64)> = island_indices(infos)
        .into_iter()
        .filter(|group| !group_is_thin(group, infos, rule))
        .map(|group| {
            let (area, perim) = group_metrics(&group, infos);
            let depth = group
                .first()
                .and_then(|idx| infos.get(*idx))
                .map_or(0.0, |info| min_width(&info.poly));
            (group.len(), area * s * s, perim * s, depth * s)
        })
        .collect();
    if kept.is_empty() {
        return vec![scales.map(|sc| (base_pitch * fine * sc * 100.0).round() / 100.0)];
    }
    let metal_ctx = if kind == HatchKind::Metal {
        kept.iter()
            .filter(|(len, area, perim, _)| !is_round_island(*len, *area, *perim))
            .fold((0.0_f64, 0.0_f64), |(max_d, sum_a), (_, area, _, depth)| {
                (max_d.max(*depth), sum_a + area.max(0.0))
            })
    } else {
        (0.0, 0.0)
    };
    let mut out: Vec<[f64; 4]> = Vec::new();
    for &(len, area, perim, depth) in &kept {
        let row = scales.map(|sc| {
            island_gap(
                len,
                area,
                perim,
                depth,
                metal_ctx,
                base_pitch * fine * sc,
                kind,
            )
        });
        if !out
            .iter()
            .any(|known| known.iter().zip(&row).all(|(a, b)| (*a - *b).abs() < 1e-6))
        {
            out.push(row);
        }
    }
    out
}

pub(in crate::sheet::hatch) fn group_gaps(
    loops: Vec<Loop>,
    base_gap: f64,
    kind: HatchKind,
) -> Vec<(Vec<Loop>, f64)> {
    if loops.is_empty() {
        return Vec::new();
    }
    let infos = inspect(&loops);
    let measured: Vec<(Vec<usize>, f64, f64, f64)> = island_indices(&infos)
        .into_iter()
        .map(|group| {
            let (area, perim) = group_metrics(&group, &infos);
            let depth = group
                .first()
                .and_then(|idx| infos.get(*idx))
                .map_or(0.0, |info| min_width(&info.poly));
            (group, area, perim, depth)
        })
        .collect();
    let metal_ctx = if kind == HatchKind::Metal {
        measured
            .iter()
            .filter(|(group, area, perim, _)| !is_round_island(group.len(), *area, *perim))
            .fold((0.0_f64, 0.0_f64), |(max_d, sum_a), (_, area, _, depth)| {
                (max_d.max(*depth), sum_a + area.max(0.0))
            })
    } else {
        (0.0, 0.0)
    };
    let mut buckets: Vec<(f64, Vec<usize>)> = Vec::new();
    for (group, area, perim, depth) in measured {
        let rounded = island_gap(group.len(), area, perim, depth, metal_ctx, base_gap, kind);
        if let Some((_, list)) = buckets
            .iter_mut()
            .find(|(known, _)| (*known - rounded).abs() < 1e-6)
        {
            list.extend(group);
        } else {
            buckets.push((rounded, group));
        }
    }
    let mut slots: Vec<Option<Loop>> = loops.into_iter().map(Some).collect();
    buckets
        .into_iter()
        .map(|(gap, indices)| {
            let group_loops = indices
                .into_iter()
                .filter_map(|idx| slots.get_mut(idx).and_then(Option::take))
                .collect();
            (group_loops, gap)
        })
        .filter(|(group_loops, _): &(Vec<Loop>, f64)| !group_loops.is_empty())
        .collect()
}
