use std::f64::consts::PI;

use crate::ink::apart::BESIDE;
pub(crate) use crate::ink::flat::P2;
use crate::project::hatch::tone::{LoopInfo, inspect, island_indices, orient};
pub(crate) use crate::project::view::section::Loop;

const SMALL_SEAL_PAPER: f64 = 6.0;
const SMALL_METAL_PAPER: f64 = 10.0;
const LARGE_METAL_START: f64 = 20.0;
const LARGE_METAL_FULL: f64 = 55.0;
const LARGE_METAL_BASE: f64 = 2.5;
const LARGE_METAL_MIN_AREA: f64 = 1000.0;
const MAX_LARGE_GAP: f64 = 4.5;
const CIRCLE_ROUNDNESS: f64 = 0.90;
const SEAL_SECTION_DEPTH: f64 = 4.0;
const SHIM_THICK: f64 = 2.0;
const SHIM_SLENDER: f64 = 5.0;

#[derive(Clone, Copy, Debug)]
pub(crate) enum ThinRule {
    Hydraulic(f64),
    Section { hydraulic: f64, min_depth: f64 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HatchKind {
    Metal,
    Ring,
    Soft,
}

fn convex_hull(mut pts: Vec<P2>) -> Vec<P2> {
    pts.sort_by(|a, b| a.x.total_cmp(&b.x).then_with(|| a.y.total_cmp(&b.y)));
    pts.dedup_by(|a, b| a.to(*b) < 1e-6);
    if pts.len() < 3 {
        return pts;
    }
    let mut lower = Vec::with_capacity(pts.len());
    for &p in &pts {
        while let [.., a, b] = lower.as_slice() {
            if orient(*a, *b, p) <= 0.0 {
                lower.pop();
            } else {
                break;
            }
        }
        lower.push(p);
    }
    let mut upper = Vec::with_capacity(pts.len());
    for &p in pts.iter().rev() {
        while let [.., a, b] = upper.as_slice() {
            if orient(*a, *b, p) <= 0.0 {
                upper.pop();
            } else {
                break;
            }
        }
        upper.push(p);
    }
    lower.pop();
    upper.pop();
    lower.extend(upper);
    lower
}

pub(crate) fn longest_patch(loops: &[Loop]) -> f64 {
    inspect(loops)
        .iter()
        .filter_map(|info| info.box2)
        .map(|own| (own.high.x - own.low.x).max(own.high.y - own.low.y))
        .fold(0.0, f64::max)
}

pub(crate) fn min_width(poly: &[P2]) -> f64 {
    let hull = convex_hull(poly.to_vec());
    if hull.len() < 3 {
        return 0.0;
    }
    let mut best = f64::MAX;
    for (a, b) in hull.iter().zip(hull.iter().cycle().skip(1)) {
        let len = a.to(*b);
        if len < 1e-9 {
            continue;
        }
        let span = hull
            .iter()
            .map(|p| orient(*a, *b, *p).abs() / len)
            .fold(0.0, f64::max);
        best = best.min(span);
    }
    if best.is_finite() { best } else { 0.0 }
}

fn longest_side(poly: &[P2]) -> f64 {
    let hull = convex_hull(poly.to_vec());
    hull.iter()
        .flat_map(|a| hull.iter().map(move |b| a.to(*b)))
        .fold(0.0, f64::max)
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

fn group_is_thin(group: &[usize], infos: &[LoopInfo], rule: ThinRule) -> bool {
    let (area, perim) = group_metrics(group, infos);
    let hydraulic = 2.0 * area.max(0.0) / perim.max(1e-9);
    match rule {
        ThinRule::Hydraulic(limit) => {
            if group.len() == 1 {
                let (depth, length) = group
                    .first()
                    .and_then(|idx| infos.get(*idx))
                    .map_or((0.0, 0.0), |info| (min_width(&info.poly), longest_side(&info.poly)));
                (hydraulic <= limit && depth <= limit)
                    || (depth <= limit * SHIM_THICK && length >= depth * SHIM_SLENDER)
            } else {
                hydraulic <= limit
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

pub(crate) fn is_solid_region(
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
        HatchKind::Metal | HatchKind::Ring => ThinRule::Hydraulic(solid_limit / s),
    };
    island_indices(infos)
        .into_iter()
        .all(|group| group_is_thin(&group, infos, rule))
}

pub(crate) fn split_thin(loops: Vec<Loop>, rule: ThinRule) -> (Vec<Loop>, Vec<Loop>) {
    if loops.is_empty() {
        return (Vec::new(), Vec::new());
    }
    let infos = inspect(&loops);
    let islands = island_indices(&infos);
    if islands
        .iter()
        .all(|group| group_is_thin(group, &infos, rule))
    {
        (loops, Vec::new())
    } else {
        (Vec::new(), loops)
    }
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

pub(crate) fn group_gaps(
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
    let (metal_depth, metal_area) = if kind != HatchKind::Soft {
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
        let gap = match kind {
            HatchKind::Soft if depth > 0.0 && depth <= SMALL_SEAL_PAPER => {
                base_gap.min((depth / 5.0).max(BESIDE))
            }
            HatchKind::Ring if group.len() == 2 && 2.0 * area <= SMALL_METAL_PAPER * perim => {
                base_gap.min((2.0 * area / perim / 6.5).max(BESIDE))
            }
            HatchKind::Metal | HatchKind::Ring => {
                if is_round_island(group.len(), area, perim)
                    && depth > 0.0
                    && depth <= SMALL_METAL_PAPER
                {
                    base_gap.min((depth / 6.5).max(BESIDE))
                } else {
                    let (span, cut_area) = if metal_depth > 0.0 {
                        (metal_depth, metal_area)
                    } else {
                        (depth, area.max(0.0))
                    };
                    large_metal_gap(base_gap, span, cut_area).max(BESIDE)
                }
            }
            _ => base_gap,
        };
        let rounded = (gap * 100.0).round() / 100.0;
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
