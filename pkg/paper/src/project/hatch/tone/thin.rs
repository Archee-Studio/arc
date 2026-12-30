use crate::ink::apart::BESIDE;
pub(crate) use crate::ink::flat::P2;
use crate::project::hatch::tone::{LoopInfo, inspect, island_indices, orient};
pub(crate) use crate::project::view::section::Loop;

const SMALL_SEAL_PAPER: f64 = 6.0;
const SOFT_MIN_GAP: f64 = 1.05;
const SMALL_METAL_PAPER: f64 = 10.0;
const CLIP_PAPER: f64 = 2.5;
const SEAL_SECTION_DEPTH: f64 = 4.0;
const SHIM: f64 = 1.05;
const SHIM_SHEET: f64 = 60.0;
const SHIM_THICK: f64 = 2.0;
const SHIM_SLENDER: f64 = 5.0;

#[derive(Clone, Copy, Debug)]
pub(crate) enum ThinRule {
    Hydraulic(f64),
    Plate { limit: f64, least: f64, wide: f64 },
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
        ThinRule::Plate { limit, least, wide } => {
            let shim = |most: f64, slender: f64| least <= limit * most && wide >= least * slender;
            let shim = shim(SHIM, SHIM_SLENDER) || shim(SHIM_THICK, SHIM_SHEET);
            let edge = group.iter().filter_map(|idx| infos.get(*idx));
            let depth = edge.map(|info| min_width(&info.poly)).fold(0.0, f64::max);
            (shim && depth <= least * 1.02)
                || group_is_thin(group, infos, ThinRule::Hydraulic(limit))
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
    let mut buckets: Vec<(f64, Vec<usize>)> = Vec::new();
    for (group, area, perim, depth) in measured {
        let gap = match kind {
            HatchKind::Soft if depth > 0.0 && depth <= SMALL_SEAL_PAPER => {
                base_gap.min((depth / 5.0).max(SOFT_MIN_GAP))
            }
            HatchKind::Soft => base_gap.max(SOFT_MIN_GAP),
            HatchKind::Ring if group.len() == 2 && 2.0 * area <= SMALL_METAL_PAPER * perim => {
                base_gap.min((2.0 * area / perim / 6.5).max(BESIDE))
            }
            HatchKind::Metal if depth > 0.0 && depth <= CLIP_PAPER => {
                base_gap.min((depth / 2.0).max(BESIDE))
            }
            _ => base_gap.max(BESIDE),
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
