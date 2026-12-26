mod show;

use std::collections::{BTreeSet, HashMap};

use arc_solid::{Body, Box3, V3};
use serde::Serialize;

use crate::show::steps::Order;

pub(crate) use show::{FindingText, box_gap_and_axis, format_one, show_findings};
#[cfg(test)]
pub(crate) use show::{nearest_body_gap, show, show_order};

pub(crate) const MAX_SHOWN_PARTS: usize = 8;
const MAX_BLOCKERS: usize = 3;
const EPS: f64 = 1e-6;
const RAY_OFFSETS: [f64; 5] = [0.5, 0.3, 0.7, 0.1, 0.9];

#[derive(Clone, Copy)]
enum Axis {
    PosX,
    NegX,
    PosY,
    NegY,
    PosZ,
    NegZ,
}

impl Axis {
    const ALL: [Self; 6] = [
        Self::PosX,
        Self::NegX,
        Self::PosY,
        Self::NegY,
        Self::PosZ,
        Self::NegZ,
    ];

    const fn label(self) -> &'static str {
        match self {
            Self::PosX => "+x",
            Self::NegX => "-x",
            Self::PosY => "+y",
            Self::NegY => "-y",
            Self::PosZ => "+z",
            Self::NegZ => "-z",
        }
    }

    const fn unit(self) -> V3 {
        match self {
            Self::PosX => V3::X,
            Self::NegX => V3::new(-1.0, 0.0, 0.0),
            Self::PosY => V3::Y,
            Self::NegY => V3::new(0.0, -1.0, 0.0),
            Self::PosZ => V3::Z,
            Self::NegZ => V3::new(0.0, 0.0, -1.0),
        }
    }

    const fn index(self) -> usize {
        match self {
            Self::PosX => 0,
            Self::NegX => 1,
            Self::PosY => 2,
            Self::NegY => 3,
            Self::PosZ => 4,
            Self::NegZ => 5,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub(crate) struct BlockerInfo {
    pub(crate) body: String,
    pub(crate) overlap_mm: f64,
    pub(crate) u_axis: &'static str,
    pub(crate) u_overlap_mm: f64,
    pub(crate) v_axis: &'static str,
    pub(crate) v_overlap_mm: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub(crate) struct PartWitness {
    pub(crate) part: String,
    pub(crate) best_axis: &'static str,
    pub(crate) blocker_count: usize,
    pub(crate) blockers: Vec<BlockerInfo>,
    pub(crate) overlap_mm: f64,
    pub(crate) is_sealed_cavity: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) enclosing_body: Option<String>,
}

fn span_overlap_mm(lo_a: f64, hi_a: f64, lo_b: f64, hi_b: f64) -> f64 {
    (hi_a - lo_b).min(hi_b - lo_a)
}

fn spans_overlap(lo_a: f64, hi_a: f64, lo_b: f64, hi_b: f64) -> bool {
    lo_a < hi_b - EPS && lo_b < hi_a - EPS
}

fn box_volume(b: Box3) -> f64 {
    let s = b.size();
    s.x.max(0.0) * s.y.max(0.0) * s.z.max(0.0)
}

fn axis_pair_overlap(
    mover: Box3,
    other: Box3,
    axis: Axis,
) -> Option<(&'static str, f64, &'static str, f64)> {
    let ox = span_overlap_mm(mover.low.x, mover.high.x, other.low.x, other.high.x);
    let oy = span_overlap_mm(mover.low.y, mover.high.y, other.low.y, other.high.y);
    let oz = span_overlap_mm(mover.low.z, mover.high.z, other.low.z, other.high.z);
    match axis {
        Axis::PosX => {
            (oy > EPS && oz > EPS && other.high.x > mover.low.x + EPS).then_some(("y", oy, "z", oz))
        }
        Axis::NegX => {
            (oy > EPS && oz > EPS && other.low.x < mover.high.x - EPS).then_some(("y", oy, "z", oz))
        }
        Axis::PosY => {
            (ox > EPS && oz > EPS && other.high.y > mover.low.y + EPS).then_some(("x", ox, "z", oz))
        }
        Axis::NegY => {
            (ox > EPS && oz > EPS && other.low.y < mover.high.y - EPS).then_some(("x", ox, "z", oz))
        }
        Axis::PosZ => {
            (ox > EPS && oy > EPS && other.high.z > mover.low.z + EPS).then_some(("x", ox, "y", oy))
        }
        Axis::NegZ => {
            (ox > EPS && oy > EPS && other.low.z < mover.high.z - EPS).then_some(("x", ox, "y", oy))
        }
    }
}

fn span_on(b: Box3, u: V3) -> (f64, f64) {
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for corner in b.corners() {
        let p = corner.dot(u);
        lo = lo.min(p);
        hi = hi.max(p);
    }
    (lo, hi)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SweepPass {
    XAxes,
    YzAxes,
}

struct BodyEntry<'a> {
    body: &'a Body,
    bounds: Box3,
}

fn body_blocks_axis(
    mover: &BodyEntry<'_>,
    other: &BodyEntry<'_>,
    axis: Axis,
    mover_spans: &mut Vec<(f64, f64)>,
    other_spans: &mut Vec<(f64, f64)>,
) -> bool {
    let dir = axis.unit();
    let u = dir.normal();
    let v = dir.cross(u);
    let (mu0, mu1) = span_on(mover.bounds, u);
    let (mv0, mv1) = span_on(mover.bounds, v);
    let (ou0, ou1) = span_on(other.bounds, u);
    let (ov0, ov1) = span_on(other.bounds, v);
    let u_lo = mu0.max(ou0);
    let u_hi = mu1.min(ou1);
    let v_lo = mv0.max(ov0);
    let v_hi = mv1.min(ov1);
    if u_hi - u_lo <= EPS || v_hi - v_lo <= EPS {
        return false;
    }
    let (md0, _) = span_on(mover.bounds, dir);
    let (od0, _) = span_on(other.bounds, dir);
    let start = md0.min(od0) - 1.0;
    let u_len = u_hi - u_lo;
    let v_len = v_hi - v_lo;
    for &fu in &RAY_OFFSETS {
        let pu = fu.mul_add(u_len, u_lo);
        for &fv in &RAY_OFFSETS {
            let pv = fv.mul_add(v_len, v_lo);
            let origin = dir * start + u * pu + v * pv;
            mover.body.spans_into(origin, dir, mover_spans);
            let Some(m_lo) = mover_spans.iter().map(|&(lo, _)| lo).reduce(f64::min) else {
                continue;
            };
            other.body.spans_into(origin, dir, other_spans);
            if other_spans.iter().any(|&(_, hi)| hi > m_lo + EPS) {
                return true;
            }
        }
    }
    false
}

fn box_contains(outer: Box3, inner: Box3) -> bool {
    outer.low.x <= inner.low.x + EPS
        && outer.low.y <= inner.low.y + EPS
        && outer.low.z <= inner.low.z + EPS
        && outer.high.x >= inner.high.x - EPS
        && outer.high.y >= inner.high.y - EPS
        && outer.high.z >= inner.high.z - EPS
        && box_volume(outer) > box_volume(inner) + EPS
}

fn find_enclosing(
    items: &[BodyEntry<'_>],
    mover: Box3,
    rows: &[Vec<(usize, BlockerInfo)>; 6],
) -> Option<String> {
    let mut masks: HashMap<usize, u8> = HashMap::new();
    for (di, row) in rows.iter().enumerate() {
        let bit = 1u8 << di;
        for &(other_idx, _) in row {
            let entry = masks.entry(other_idx).or_insert(0);
            *entry |= bit;
        }
    }
    masks
        .into_iter()
        .filter(|&(_, mask)| mask == 0b0011_1111)
        .filter_map(|(idx, _)| items.get(idx))
        .filter(|item| box_contains(item.bounds, mover))
        .min_by(|a, b| {
            box_volume(a.bounds)
                .total_cmp(&box_volume(b.bounds))
                .then_with(|| a.body.path.cmp(&b.body.path))
        })
        .map(|item| item.body.path.clone())
}

fn axis_rank(rows: &[Vec<(usize, BlockerInfo)>; 6], di: usize) -> (usize, f64, f64, usize) {
    let row = rows.get(di).map_or(&[][..], Vec::as_slice);
    let mut max_ov = 0.0_f64;
    let mut sum_ov = 0.0_f64;
    for (_, info) in row {
        max_ov = max_ov.max(info.overlap_mm);
        sum_ov += info.overlap_mm;
    }
    (row.len(), max_ov, sum_ov, di)
}

fn cmp_rank(a: &(usize, f64, f64, usize), b: &(usize, f64, f64, usize)) -> std::cmp::Ordering {
    a.0.cmp(&b.0)
        .then_with(|| a.1.total_cmp(&b.1))
        .then_with(|| a.2.total_cmp(&b.2))
        .then_with(|| a.3.cmp(&b.3))
}

fn record_pair_for_axes(
    mover: &BodyEntry<'_>,
    other_idx: usize,
    other: &BodyEntry<'_>,
    axes: &[Axis],
    rows: &mut [Vec<(usize, BlockerInfo)>; 6],
    mover_spans: &mut Vec<(f64, f64)>,
    other_spans: &mut Vec<(f64, f64)>,
) {
    for &axis in axes {
        let Some((u_axis, u_ov, v_axis, v_ov)) =
            axis_pair_overlap(mover.bounds, other.bounds, axis)
        else {
            continue;
        };
        if !body_blocks_axis(mover, other, axis, mover_spans, other_spans) {
            continue;
        }
        let overlap_mm = u_ov.min(v_ov);
        if let Some(list) = rows.get_mut(axis.index()) {
            list.push((
                other_idx,
                BlockerInfo {
                    body: other.body.path.clone(),
                    overlap_mm,
                    u_axis,
                    u_overlap_mm: u_ov,
                    v_axis,
                    v_overlap_mm: v_ov,
                },
            ));
        }
    }
}

fn sweep_axes(
    items: &[BodyEntry<'_>],
    sorted: &mut [usize],
    stuck_pos: &HashMap<usize, usize>,
    slots: &mut [[Vec<(usize, BlockerInfo)>; 6]],
    pass: SweepPass,
) {
    let x_axes = pass == SweepPass::XAxes;
    sorted.sort_unstable_by(|&a, &b| {
        let va = items.get(a).map_or(0.0, |it| {
            if x_axes {
                it.bounds.low.y
            } else {
                it.bounds.low.x
            }
        });
        let vb = items.get(b).map_or(0.0, |it| {
            if x_axes {
                it.bounds.low.y
            } else {
                it.bounds.low.x
            }
        });
        va.total_cmp(&vb)
    });
    let axes: &[Axis] = if x_axes {
        &[Axis::PosX, Axis::NegX]
    } else {
        &[Axis::PosY, Axis::NegY, Axis::PosZ, Axis::NegZ]
    };
    let mut active: Vec<usize> = Vec::new();
    let mut mover_spans: Vec<(f64, f64)> = Vec::new();
    let mut other_spans: Vec<(f64, f64)> = Vec::new();
    for &ib in sorted.iter() {
        let Some(entry_b) = items.get(ib) else {
            continue;
        };
        let b_lo = if x_axes {
            entry_b.bounds.low.y
        } else {
            entry_b.bounds.low.x
        };
        active.retain(|&ia| {
            items.get(ia).is_some_and(|it| {
                let a_hi = if x_axes {
                    it.bounds.high.y
                } else {
                    it.bounds.high.x
                };
                a_hi > b_lo + EPS
            })
        });
        let b_pos = stuck_pos.get(&ib).copied();
        for &ia in &active {
            let Some(entry_a) = items.get(ia) else {
                continue;
            };
            let a_pos = stuck_pos.get(&ia).copied();
            if a_pos.is_none() && b_pos.is_none() {
                continue;
            }
            if x_axes
                && !spans_overlap(
                    entry_a.bounds.low.z,
                    entry_a.bounds.high.z,
                    entry_b.bounds.low.z,
                    entry_b.bounds.high.z,
                )
            {
                continue;
            }
            if !x_axes
                && !spans_overlap(
                    entry_a.bounds.low.y,
                    entry_a.bounds.high.y,
                    entry_b.bounds.low.y,
                    entry_b.bounds.high.y,
                )
                && !spans_overlap(
                    entry_a.bounds.low.z,
                    entry_a.bounds.high.z,
                    entry_b.bounds.low.z,
                    entry_b.bounds.high.z,
                )
            {
                continue;
            }
            if let Some(pos) = a_pos
                && let Some(rows) = slots.get_mut(pos)
            {
                record_pair_for_axes(
                    entry_a,
                    ib,
                    entry_b,
                    axes,
                    rows,
                    &mut mover_spans,
                    &mut other_spans,
                );
            }
            if let Some(pos) = b_pos
                && let Some(rows) = slots.get_mut(pos)
            {
                record_pair_for_axes(
                    entry_b,
                    ia,
                    entry_a,
                    axes,
                    rows,
                    &mut mover_spans,
                    &mut other_spans,
                );
            }
        }
        active.push(ib);
    }
}

pub(crate) fn stuck_witnesses(bodies: &[Body], order: &Order) -> Vec<PartWitness> {
    if order.stuck.is_empty() {
        return Vec::new();
    }
    let mut stuck_order: Vec<String> = Vec::new();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    for one in &order.stuck {
        if seen.insert(one.nearest.clone()) {
            stuck_order.push(one.nearest.clone());
        }
    }
    for one in &order.stuck {
        for name in &one.bodies {
            if seen.insert(name.clone()) {
                stuck_order.push(name.clone());
            }
        }
    }
    let items: Vec<BodyEntry<'_>> = bodies
        .iter()
        .filter_map(|body| {
            let bounds = body.bounds()?;
            Some(BodyEntry { body, bounds })
        })
        .collect();
    let mut by_path: HashMap<&str, usize> = HashMap::with_capacity(items.len());
    for (idx, item) in items.iter().enumerate() {
        by_path.insert(item.body.path.as_str(), idx);
    }

    let mut stuck_pos: HashMap<usize, usize> = HashMap::with_capacity(MAX_SHOWN_PARTS);
    let mut target_items: Vec<usize> = Vec::new();
    for name in &stuck_order {
        if target_items.len() >= MAX_SHOWN_PARTS {
            break;
        }
        if let Some(&item_idx) = by_path.get(name.as_str()) {
            stuck_pos.insert(item_idx, target_items.len());
            target_items.push(item_idx);
        }
    }
    if target_items.is_empty() {
        return Vec::new();
    }

    let mut sorted: Vec<usize> = (0..items.len()).collect();
    let mut slots: Vec<[Vec<(usize, BlockerInfo)>; 6]> =
        vec![std::array::from_fn(|_| Vec::new()); target_items.len()];
    sweep_axes(
        &items,
        &mut sorted,
        &stuck_pos,
        &mut slots,
        SweepPass::XAxes,
    );
    sweep_axes(
        &items,
        &mut sorted,
        &stuck_pos,
        &mut slots,
        SweepPass::YzAxes,
    );

    let mut out = Vec::with_capacity(target_items.len());
    for (pos, &item_idx) in target_items.iter().enumerate() {
        let (Some(item), Some(rows)) = (items.get(item_idx), slots.get_mut(pos)) else {
            continue;
        };
        let enclosing_body = find_enclosing(&items, item.bounds, rows);
        let is_sealed_cavity = enclosing_body.is_some();
        let best_di = (0..6)
            .min_by(|&a, &b| cmp_rank(&axis_rank(rows, a), &axis_rank(rows, b)))
            .unwrap_or(0);
        let best_axis = Axis::ALL.get(best_di).map_or("+x", |a| a.label());
        let list = rows.get_mut(best_di).map_or(&mut [][..], Vec::as_mut_slice);
        list.sort_by(|a, b| {
            b.1.overlap_mm
                .total_cmp(&a.1.overlap_mm)
                .then_with(|| a.1.body.cmp(&b.1.body))
        });
        let blocker_count = list.len();
        let blockers: Vec<BlockerInfo> = list
            .iter()
            .take(MAX_BLOCKERS)
            .map(|(_, info)| info.clone())
            .collect();
        let overlap_mm = blockers.first().map_or(0.0, |b| b.overlap_mm);
        out.push(PartWitness {
            part: item.body.path.clone(),
            best_axis,
            blocker_count,
            blockers,
            overlap_mm,
            is_sealed_cavity,
            enclosing_body,
        });
    }
    out
}

#[cfg(test)]
#[path = "witness.test.rs"]
mod tests;
