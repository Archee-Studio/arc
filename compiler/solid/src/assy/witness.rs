use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use super::EPS;
use super::steps::{AssyPart, DirSet, RemoveDir};
use crate::vector::Box3;

const MAX_WITNESS_BLOCKERS: usize = 3;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BlockerWitness {
    pub name: String,
    pub overlap_mm: f64,
    pub u_axis: String,
    pub u_overlap_mm: f64,
    pub v_axis: String,
    pub v_overlap_mm: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DisassemblyWitness {
    pub part: String,
    pub best_axis: RemoveDir,
    pub best_axis_label: String,
    pub blocker_count: usize,
    pub blockers: Vec<BlockerWitness>,
    pub overlap_mm: f64,
    #[serde(default)]
    pub is_aabb_enclosed: bool,
    pub is_sealed_cavity: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enclosing_body: Option<String>,
}

fn span_overlap_mm(lo_a: f64, hi_a: f64, lo_b: f64, hi_b: f64, gap: f64) -> f64 {
    ((hi_a + gap) - lo_b).min((hi_b + gap) - lo_a)
}

fn spans_overlap(lo_a: f64, hi_a: f64, lo_b: f64, hi_b: f64, gap: f64) -> bool {
    lo_a < hi_b + gap - EPS && lo_b < hi_a + gap - EPS
}

fn record_blocker(
    slots: &mut [[Vec<(usize, BlockerWitness)>; 6]],
    mover_pos: usize,
    other_idx: usize,
    other_name: &str,
    di: usize,
    u: (&'static str, f64),
    v: (&'static str, f64),
) {
    let overlap_mm = u.1.min(v.1);
    if let Some(list) = slots.get_mut(mover_pos).and_then(|row| row.get_mut(di)) {
        list.push((
            other_idx,
            BlockerWitness {
                name: other_name.to_owned(),
                overlap_mm,
                u_axis: u.0.to_owned(),
                u_overlap_mm: u.1,
                v_axis: v.0.to_owned(),
                v_overlap_mm: v.1,
            },
        ));
    }
}

fn sweep_x_blockers(
    parts: &[AssyPart],
    order: &[usize],
    max_gap: f64,
    pos_map: &[Option<usize>],
    slots: &mut [[Vec<(usize, BlockerWitness)>; 6]],
) {
    let mut active: Vec<usize> = Vec::new();
    for &ib in order {
        let Some(pb) = parts.get(ib) else {
            continue;
        };
        let lo_y = pb.bounds.low.y - max_gap;
        active.retain(|&ia| {
            parts
                .get(ia)
                .is_some_and(|pa| pa.bounds.high.y > lo_y + EPS)
        });
        let pos_b = pos_map.get(ib).copied().flatten();
        for &ia in &active {
            let Some(pa) = parts.get(ia) else {
                continue;
            };
            let pos_a = pos_map.get(ia).copied().flatten();
            if pos_a.is_none() && pos_b.is_none() {
                continue;
            }
            let gap = pa.clearance_mm.max(pb.clearance_mm);
            if !spans_overlap(
                pa.bounds.low.y,
                pa.bounds.high.y,
                pb.bounds.low.y,
                pb.bounds.high.y,
                gap,
            ) || !spans_overlap(
                pa.bounds.low.z,
                pa.bounds.high.z,
                pb.bounds.low.z,
                pb.bounds.high.z,
                gap,
            ) {
                continue;
            }
            let oy = span_overlap_mm(
                pa.bounds.low.y,
                pa.bounds.high.y,
                pb.bounds.low.y,
                pb.bounds.high.y,
                gap,
            );
            let oz = span_overlap_mm(
                pa.bounds.low.z,
                pa.bounds.high.z,
                pb.bounds.low.z,
                pb.bounds.high.z,
                gap,
            );
            if let Some(pa_pos) = pos_a {
                if pb.bounds.high.x > pa.bounds.low.x + EPS {
                    record_blocker(slots, pa_pos, ib, &pb.name, 0, ("y", oy), ("z", oz));
                }
                if pb.bounds.low.x < pa.bounds.high.x - EPS {
                    record_blocker(slots, pa_pos, ib, &pb.name, 1, ("y", oy), ("z", oz));
                }
            }
            if let Some(pb_pos) = pos_b {
                if pa.bounds.high.x > pb.bounds.low.x + EPS {
                    record_blocker(slots, pb_pos, ia, &pa.name, 0, ("y", oy), ("z", oz));
                }
                if pa.bounds.low.x < pb.bounds.high.x - EPS {
                    record_blocker(slots, pb_pos, ia, &pa.name, 1, ("y", oy), ("z", oz));
                }
            }
        }
        active.push(ib);
    }
}

fn sweep_yz_blockers(
    parts: &[AssyPart],
    order: &[usize],
    max_gap: f64,
    pos_map: &[Option<usize>],
    slots: &mut [[Vec<(usize, BlockerWitness)>; 6]],
) {
    let mut active: Vec<usize> = Vec::new();
    for &ib in order {
        let Some(pb) = parts.get(ib) else {
            continue;
        };
        let lo_x = pb.bounds.low.x - max_gap;
        active.retain(|&ia| {
            parts
                .get(ia)
                .is_some_and(|pa| pa.bounds.high.x > lo_x + EPS)
        });
        let pos_b = pos_map.get(ib).copied().flatten();
        for &ia in &active {
            let Some(pa) = parts.get(ia) else {
                continue;
            };
            let pos_a = pos_map.get(ia).copied().flatten();
            if pos_a.is_none() && pos_b.is_none() {
                continue;
            }
            let gap = pa.clearance_mm.max(pb.clearance_mm);
            if !spans_overlap(
                pa.bounds.low.x,
                pa.bounds.high.x,
                pb.bounds.low.x,
                pb.bounds.high.x,
                gap,
            ) {
                continue;
            }
            let ox = span_overlap_mm(
                pa.bounds.low.x,
                pa.bounds.high.x,
                pb.bounds.low.x,
                pb.bounds.high.x,
                gap,
            );
            if spans_overlap(
                pa.bounds.low.z,
                pa.bounds.high.z,
                pb.bounds.low.z,
                pb.bounds.high.z,
                gap,
            ) {
                let oz = span_overlap_mm(
                    pa.bounds.low.z,
                    pa.bounds.high.z,
                    pb.bounds.low.z,
                    pb.bounds.high.z,
                    gap,
                );
                if let Some(pa_pos) = pos_a {
                    if pb.bounds.high.y > pa.bounds.low.y + EPS {
                        record_blocker(slots, pa_pos, ib, &pb.name, 2, ("x", ox), ("z", oz));
                    }
                    if pb.bounds.low.y < pa.bounds.high.y - EPS {
                        record_blocker(slots, pa_pos, ib, &pb.name, 3, ("x", ox), ("z", oz));
                    }
                }
                if let Some(pb_pos) = pos_b {
                    if pa.bounds.high.y > pb.bounds.low.y + EPS {
                        record_blocker(slots, pb_pos, ia, &pa.name, 2, ("x", ox), ("z", oz));
                    }
                    if pa.bounds.low.y < pb.bounds.high.y - EPS {
                        record_blocker(slots, pb_pos, ia, &pa.name, 3, ("x", ox), ("z", oz));
                    }
                }
            }
            if spans_overlap(
                pa.bounds.low.y,
                pa.bounds.high.y,
                pb.bounds.low.y,
                pb.bounds.high.y,
                gap,
            ) {
                let oy = span_overlap_mm(
                    pa.bounds.low.y,
                    pa.bounds.high.y,
                    pb.bounds.low.y,
                    pb.bounds.high.y,
                    gap,
                );
                if let Some(pa_pos) = pos_a {
                    if pb.bounds.high.z > pa.bounds.low.z + EPS {
                        record_blocker(slots, pa_pos, ib, &pb.name, 4, ("x", ox), ("y", oy));
                    }
                    if pb.bounds.low.z < pa.bounds.high.z - EPS {
                        record_blocker(slots, pa_pos, ib, &pb.name, 5, ("x", ox), ("y", oy));
                    }
                }
                if let Some(pb_pos) = pos_b {
                    if pa.bounds.high.z > pb.bounds.low.z + EPS {
                        record_blocker(slots, pb_pos, ia, &pa.name, 4, ("x", ox), ("y", oy));
                    }
                    if pa.bounds.low.z < pb.bounds.high.z - EPS {
                        record_blocker(slots, pb_pos, ia, &pa.name, 5, ("x", ox), ("y", oy));
                    }
                }
            }
        }
        active.push(ib);
    }
}

fn box_volume(b: &Box3) -> f64 {
    let dx = (b.high.x - b.low.x).max(0.0);
    let dy = (b.high.y - b.low.y).max(0.0);
    let dz = (b.high.z - b.low.z).max(0.0);
    dx * dy * dz
}

fn box_contains(outer: &Box3, inner: &Box3) -> bool {
    outer.low.x <= inner.low.x + EPS
        && outer.low.y <= inner.low.y + EPS
        && outer.low.z <= inner.low.z + EPS
        && outer.high.x >= inner.high.x - EPS
        && outer.high.y >= inner.high.y - EPS
        && outer.high.z >= inner.high.z - EPS
        && box_volume(outer) > box_volume(inner) + EPS
}

fn find_enclosing(
    parts: &[AssyPart],
    mover: &Box3,
    rows: &[Vec<(usize, BlockerWitness)>; 6],
) -> Option<String> {
    let mut counts: HashMap<usize, u8> = HashMap::new();
    for (di, row) in rows.iter().enumerate() {
        let bit = 1u8 << di;
        for &(other_idx, _) in row {
            let entry = counts.entry(other_idx).or_insert(0);
            *entry |= bit;
        }
    }
    counts
        .into_iter()
        .filter(|&(_, mask)| mask == 0b0011_1111)
        .filter_map(|(idx, _)| parts.get(idx))
        .filter(|p| box_contains(&p.bounds, mover))
        .min_by(|a, b| {
            box_volume(&a.bounds)
                .total_cmp(&box_volume(&b.bounds))
                .then_with(|| a.name.cmp(&b.name))
        })
        .map(|p| p.name.clone())
}

fn rank_direction(rows: &[Vec<(usize, BlockerWitness)>; 6], di: usize) -> (usize, f64, f64, usize) {
    let row = rows.get(di).map_or(&[][..], Vec::as_slice);
    let mut max_ov = 0.0_f64;
    let mut sum_ov = 0.0_f64;
    for (_, bw) in row {
        max_ov = max_ov.max(bw.overlap_mm);
        sum_ov += bw.overlap_mm;
    }
    (row.len(), max_ov, sum_ov, di)
}

fn cmp_rank(a: &(usize, f64, f64, usize), b: &(usize, f64, f64, usize)) -> std::cmp::Ordering {
    a.0.cmp(&b.0)
        .then_with(|| a.1.total_cmp(&b.1))
        .then_with(|| a.2.total_cmp(&b.2))
        .then_with(|| a.3.cmp(&b.3))
}

pub(super) fn compute_witnesses(
    parts: &[AssyPart],
    valid: &[bool],
    removed: &[bool],
    graph_dirs: &[DirSet],
) -> Vec<DisassemblyWitness> {
    let mut stuck_indices: Vec<usize> = Vec::new();
    let mut pos_map: Vec<Option<usize>> = vec![None; parts.len()];
    for (i, ((part, &ok), &rem)) in parts
        .iter()
        .zip(valid.iter())
        .zip(removed.iter())
        .enumerate()
    {
        if !part.fixed && ok && !rem {
            if let Some(slot) = pos_map.get_mut(i) {
                *slot = Some(stuck_indices.len());
            }
            stuck_indices.push(i);
        }
    }
    if stuck_indices.is_empty() {
        return Vec::new();
    }

    let mut max_gap = 0.0_f64;
    let mut order: Vec<usize> = Vec::with_capacity(parts.len());
    for (i, ((part, &ok), &rem)) in parts
        .iter()
        .zip(valid.iter())
        .zip(removed.iter())
        .enumerate()
    {
        if ok && (part.fixed || !rem) {
            max_gap = max_gap.max(part.clearance_mm);
            order.push(i);
        }
    }

    let mut slots: Vec<[Vec<(usize, BlockerWitness)>; 6]> =
        vec![std::array::from_fn(|_| Vec::new()); stuck_indices.len()];

    order.sort_unstable_by(|&a, &b| {
        let ya = parts.get(a).map_or(0.0, |p| p.bounds.low.y);
        let yb = parts.get(b).map_or(0.0, |p| p.bounds.low.y);
        ya.total_cmp(&yb)
    });
    sweep_x_blockers(parts, &order, max_gap, &pos_map, &mut slots);

    order.sort_unstable_by(|&a, &b| {
        let xa = parts.get(a).map_or(0.0, |p| p.bounds.low.x);
        let xb = parts.get(b).map_or(0.0, |p| p.bounds.low.x);
        xa.total_cmp(&xb)
    });
    sweep_yz_blockers(parts, &order, max_gap, &pos_map, &mut slots);

    let mut out = Vec::with_capacity(stuck_indices.len());
    for (pos, &idx) in stuck_indices.iter().enumerate() {
        let (Some(part), Some(rows), Some(ds)) =
            (parts.get(idx), slots.get_mut(pos), graph_dirs.get(idx))
        else {
            continue;
        };
        let enclosing_body = find_enclosing(parts, &part.bounds, rows);
        let is_aabb_enclosed = enclosing_body.is_some();
        let is_sealed_cavity = false;
        let candidates = ds.candidate_indices();
        let best_di = candidates
            .into_iter()
            .min_by(|&a, &b| cmp_rank(&rank_direction(rows, a), &rank_direction(rows, b)))
            .unwrap_or(0);
        let best_axis = RemoveDir::from_index(u8::try_from(best_di).unwrap_or(0));
        let blocker_list = rows.get_mut(best_di).map_or(&mut [][..], Vec::as_mut_slice);
        blocker_list.sort_by(|a, b| {
            b.1.overlap_mm
                .total_cmp(&a.1.overlap_mm)
                .then_with(|| a.1.name.cmp(&b.1.name))
        });
        let blocker_count = blocker_list.len();
        let blockers: Vec<BlockerWitness> = blocker_list
            .iter()
            .take(MAX_WITNESS_BLOCKERS)
            .map(|(_, bw)| bw.clone())
            .collect();
        let overlap_mm = blockers.first().map_or(0.0, |b| b.overlap_mm);
        out.push(DisassemblyWitness {
            part: part.name.clone(),
            best_axis,
            best_axis_label: best_axis.label().to_owned(),
            blocker_count,
            blockers,
            overlap_mm,
            is_aabb_enclosed,
            is_sealed_cavity,
            enclosing_body,
        });
    }
    out
}

#[cfg(test)]
#[path = "witness.test.rs"]
mod tests;
