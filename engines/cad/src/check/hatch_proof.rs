use std::f64::consts::{FRAC_PI_2, PI};

use serde::Serialize;

use super::layout::{sorted_boxes, sweep_pairs};
use crate::flat::{Box2, P2, sampled};
use crate::paper::{Hatch, Item, Sheet};

const ADJACENT_TOL_MM: f64 = 0.5;
const ANGLE_TOL_DEG: f64 = 5.0;
const PITCH_REL_TOL: f64 = 0.10;
const CURVE_STEPS: u32 = 16;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct HatchConflict {
    pub first: usize,
    pub second: usize,
    pub at: [f64; 2],
    pub angle_a_deg: f64,
    pub angle_b_deg: f64,
    pub gap_a: f64,
    pub gap_b: f64,
    pub gap_mm: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct HatchProofReport {
    pub checked_regions: usize,
    pub adjacent_pairs: usize,
    pub conflicts: Vec<HatchConflict>,
}

impl HatchProofReport {
    #[must_use]
    pub const fn is_clean(&self) -> bool {
        self.conflicts.is_empty()
    }
}

struct Region {
    rings: Vec<Vec<P2>>,
    bounds: Box2,
    turn: f64,
    gap: f64,
    cross: bool,
}

fn extract_region(hatch: &Hatch) -> Option<Region> {
    let mut rings = Vec::new();
    let mut pts = Vec::new();
    for raw in &hatch.loops {
        if raw.len() < 3 {
            continue;
        }
        let ring = sampled(raw, CURVE_STEPS);
        if ring.len() >= 3 {
            pts.extend(ring.iter().copied());
            rings.push(ring);
        }
    }
    let bounds = Box2::around(pts)?;
    Some(Region {
        rings,
        bounds,
        turn: hatch.turn,
        gap: hatch.gap,
        cross: hatch.cross,
    })
}

fn point_in_rings(point: P2, rings: &[Vec<P2>]) -> bool {
    let mut inside = false;
    for ring in rings {
        let Some(mut prev) = ring.last().copied() else {
            continue;
        };
        for &curr in ring {
            let straddles = (curr.y > point.y) != (prev.y > point.y);
            if straddles {
                let t = (point.y - curr.y) / (prev.y - curr.y);
                let cross_x = (prev.x - curr.x).mul_add(t, curr.x);
                if point.x < cross_x {
                    inside = !inside;
                }
            }
            prev = curr;
        }
    }
    inside
}

fn closest_on_seg(p: P2, a: P2, b: P2) -> P2 {
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    let len_sq = dx.mul_add(dx, dy * dy);
    if len_sq < 1e-18 {
        return a;
    }
    let t = ((p.x - a.x).mul_add(dx, (p.y - a.y) * dy) / len_sq).clamp(0.0, 1.0);
    P2::new(dx.mul_add(t, a.x), dy.mul_add(t, a.y))
}

fn seg_pair_closest(a1: P2, a2: P2, b1: P2, b2: P2) -> (f64, P2) {
    let (p, q) = (
        P2::new(a2.x - a1.x, a2.y - a1.y),
        P2::new(b2.x - b1.x, b2.y - b1.y),
    );
    let det = p.x.mul_add(q.y, -(p.y * q.x));
    if det.abs() >= 1e-12 {
        let by = P2::new(b1.x - a1.x, b1.y - a1.y);
        let s = by.x.mul_add(q.y, -(by.y * q.x)) / det;
        let t = by.x.mul_add(p.y, -(by.y * p.x)) / det;
        if (0.0..=1.0).contains(&s) && (0.0..=1.0).contains(&t) {
            return (0.0, a1.mix(a2, s));
        }
    }
    let candidates = [
        (a1, closest_on_seg(a1, b1, b2)),
        (a2, closest_on_seg(a2, b1, b2)),
        (b1, closest_on_seg(b1, a1, a2)),
        (b2, closest_on_seg(b2, a1, a2)),
    ];
    let mut best_dist = f64::MAX;
    let mut best_mid = a1.mix(b1, 0.5);
    for (u, v) in candidates {
        let d = u.to(v);
        if d < best_dist {
            best_dist = d;
            best_mid = u.mix(v, 0.5);
        }
    }
    (best_dist, best_mid)
}

fn regions_touch(a: &Region, b: &Region) -> Option<(f64, P2)> {
    let mut best_dist = f64::MAX;
    let mut best_at = None;
    for ra in &a.rings {
        for (a1, a2) in ra.iter().copied().zip(ra.iter().copied().cycle().skip(1)) {
            let sa = Box2::segment(a1, a2).padded(ADJACENT_TOL_MM);
            for rb in &b.rings {
                for (b1, b2) in rb.iter().copied().zip(rb.iter().copied().cycle().skip(1)) {
                    if !sa.meets(Box2::segment(b1, b2)) {
                        continue;
                    }
                    let (d, mid) = seg_pair_closest(a1, a2, b1, b2);
                    if d < best_dist {
                        best_dist = d;
                        best_at = Some(mid);
                    }
                }
            }
        }
    }
    if let Some(at) = best_at
        && best_dist <= ADJACENT_TOL_MM + 1e-9
    {
        return Some((best_dist, at));
    }
    for ra in &a.rings {
        if let Some(&pt) = ra.iter().find(|&&pt| point_in_rings(pt, &b.rings)) {
            return Some((0.0, pt));
        }
    }
    for rb in &b.rings {
        if let Some(&pt) = rb.iter().find(|&&pt| point_in_rings(pt, &a.rings)) {
            return Some((0.0, pt));
        }
    }
    None
}

fn angle_diff_deg(a: f64, b: f64, period: f64) -> f64 {
    let diff = (a - b).rem_euclid(period);
    diff.min(period - diff).to_degrees()
}

fn pitch_matches(gap_a: f64, gap_b: f64) -> bool {
    let max_gap = gap_a.max(gap_b);
    if max_gap <= 1e-12 {
        return true;
    }
    (gap_a - gap_b).abs() / max_gap <= PITCH_REL_TOL + 1e-9
}

fn same_pattern(a: &Region, b: &Region) -> bool {
    if a.gap <= 1e-9 || b.gap <= 1e-9 {
        return false;
    }
    if a.cross != b.cross {
        return false;
    }
    let period = if a.cross { FRAC_PI_2 } else { PI };
    angle_diff_deg(a.turn, b.turn, period) <= ANGLE_TOL_DEG + 1e-9 && pitch_matches(a.gap, b.gap)
}

#[must_use]
pub fn prove_hatch_alternation(sheet: &Sheet) -> HatchProofReport {
    let regions: Vec<Region> = sheet
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Hatch(hatch) => extract_region(hatch),
            _ => None,
        })
        .collect();
    let padded = sorted_boxes(
        regions
            .iter()
            .enumerate()
            .map(|(idx, region)| (idx, region.bounds.padded(ADJACENT_TOL_MM))),
    );
    let mut adjacent_pairs = 0_usize;
    let mut conflicts = Vec::new();
    sweep_pairs(&padded, |i, j| {
        let (first, second) = (i.min(j), i.max(j));
        let (Some(a), Some(b)) = (regions.get(first), regions.get(second)) else {
            return;
        };
        if !a.bounds.padded(ADJACENT_TOL_MM).meets(b.bounds) {
            return;
        }
        let Some((gap_mm, at)) = regions_touch(a, b) else {
            return;
        };
        adjacent_pairs += 1;
        if same_pattern(a, b) {
            conflicts.push(HatchConflict {
                first,
                second,
                at: [at.x, at.y],
                angle_a_deg: a.turn.rem_euclid(PI).to_degrees(),
                angle_b_deg: b.turn.rem_euclid(PI).to_degrees(),
                gap_a: a.gap,
                gap_b: b.gap,
                gap_mm,
            });
        }
    });
    conflicts.sort_by_key(|hit| (hit.first, hit.second));
    HatchProofReport {
        checked_regions: regions.len(),
        adjacent_pairs,
        conflicts,
    }
}
