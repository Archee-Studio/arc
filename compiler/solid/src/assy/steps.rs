use std::cmp::Reverse;
use std::collections::BinaryHeap;

use serde::{Deserialize, Serialize};

use super::witness::{DisassemblyWitness, compute_witnesses};
use super::{EPS, box_finite, box_ordered, push_unique};
use crate::vector::{Box3, V3};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RemoveDir {
    PosX,
    NegX,
    PosY,
    NegY,
    PosZ,
    NegZ,
}

impl RemoveDir {
    pub const ALL: [Self; 6] = [
        Self::PosX,
        Self::NegX,
        Self::PosY,
        Self::NegY,
        Self::PosZ,
        Self::NegZ,
    ];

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

    pub(super) const fn from_index(idx: u8) -> Self {
        match idx {
            0 => Self::PosX,
            1 => Self::NegX,
            2 => Self::PosY,
            3 => Self::NegY,
            4 => Self::PosZ,
            _ => Self::NegZ,
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::PosX => "+x",
            Self::NegX => "-x",
            Self::PosY => "+y",
            Self::NegY => "-y",
            Self::PosZ => "+z",
            Self::NegZ => "-z",
        }
    }

    #[must_use]
    pub const fn unit(self) -> V3 {
        match self {
            Self::PosX => V3::X,
            Self::NegX => V3::new(-1.0, 0.0, 0.0),
            Self::PosY => V3::Y,
            Self::NegY => V3::new(0.0, -1.0, 0.0),
            Self::PosZ => V3::Z,
            Self::NegZ => V3::new(0.0, 0.0, -1.0),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AssyPart {
    pub name: String,
    pub bounds: Box3,
    pub dirs: Vec<RemoveDir>,
    #[serde(default)]
    pub fixed: bool,
    #[serde(default)]
    pub clearance_mm: f64,
}

impl AssyPart {
    #[must_use]
    pub fn removable(
        name: impl Into<String>,
        bounds: Box3,
        dirs: impl Into<Vec<RemoveDir>>,
    ) -> Self {
        Self {
            name: name.into(),
            bounds,
            dirs: dirs.into(),
            fixed: false,
            clearance_mm: 0.0,
        }
    }

    #[must_use]
    pub fn fixed(name: impl Into<String>, bounds: Box3) -> Self {
        Self {
            name: name.into(),
            bounds,
            dirs: Vec::new(),
            fixed: true,
            clearance_mm: 0.0,
        }
    }

    #[must_use]
    pub const fn with_clearance(mut self, clearance_mm: f64) -> Self {
        self.clearance_mm = clearance_mm;
        self
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DisassemblyStep {
    pub order: usize,
    pub part: String,
    pub direction: RemoveDir,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DisassemblyIssue {
    NonFiniteInput,
    InvalidBounds,
    InvalidClearance,
    NoDirections,
    TrappedPart,
    AabbEnclosed,
    Deadlock,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DisassemblyReport {
    pub passed: bool,
    pub steps: Vec<DisassemblyStep>,
    pub trapped: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub witnesses: Vec<DisassemblyWitness>,
    pub fixed_count: usize,
    pub removable_count: usize,
    pub issues: Vec<DisassemblyIssue>,
}

fn blocks_pos(mover_lo: f64, other_hi: f64) -> bool {
    other_hi > mover_lo + EPS
}

fn blocks_neg(mover_hi: f64, other_lo: f64) -> bool {
    other_lo < mover_hi - EPS
}

fn spans_overlap(lo_a: f64, hi_a: f64, lo_b: f64, hi_b: f64, gap: f64) -> bool {
    lo_a < hi_b + gap - EPS && lo_b < hi_a + gap - EPS
}

#[derive(Clone, Copy)]
pub(super) struct DirSet {
    mask: u8,
    order: [u8; 6],
    len: u8,
}

impl DirSet {
    pub(super) fn candidate_indices(&self) -> Vec<usize> {
        if self.len == 0 {
            return (0..6).collect();
        }
        (0..usize::from(self.len))
            .filter_map(|pos| self.order.get(pos).map(|&di| usize::from(di)))
            .collect()
    }
    fn from_dirs(dirs: &[RemoveDir]) -> Self {
        let mut mask = 0u8;
        let mut order = [0u8; 6];
        let mut len = 0u8;
        for &d in dirs {
            let di = d.index();
            let bit = 1u8 << di;
            if mask & bit == 0 {
                mask |= bit;
                if let Some(slot) = order.get_mut(usize::from(len)) {
                    *slot = u8::try_from(di).unwrap_or(0);
                    len += 1;
                }
            }
        }
        Self { mask, order, len }
    }

    const fn empty() -> Self {
        Self {
            mask: 0,
            order: [0; 6],
            len: 0,
        }
    }
}

struct BlockGraph {
    dirs: Vec<DirSet>,
    counts: Vec<[usize; 6]>,
    dependents: Vec<Vec<(usize, u8)>>,
}

impl BlockGraph {
    fn record_edge(&mut self, mover: usize, other: usize, other_part: &AssyPart, di: u8) {
        if let Some(slot) = self
            .counts
            .get_mut(mover)
            .and_then(|row| row.get_mut(usize::from(di)))
        {
            *slot += 1;
        }
        if !other_part.fixed
            && let Some(deps) = self.dependents.get_mut(other)
        {
            deps.push((mover, di));
        }
    }

    fn sweep_x_dirs(&mut self, parts: &[AssyPart], order: &[usize], max_gap: f64) {
        let mut active: Vec<usize> = Vec::new();
        for &b in order {
            let Some(pb) = parts.get(b) else {
                continue;
            };
            let lo_y = pb.bounds.low.y - max_gap;
            active.retain(|&a| parts.get(a).is_some_and(|pa| pa.bounds.high.y > lo_y + EPS));
            let mask_b = self.dirs.get(b).map_or(0, |d| d.mask);
            for &a in &active {
                let Some(pa) = parts.get(a) else {
                    continue;
                };
                let mask_a = self.dirs.get(a).map_or(0, |d| d.mask);
                if ((mask_a | mask_b) & 0b00_0011) == 0 {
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
                if !pa.fixed {
                    if mask_a & 1 != 0 && blocks_pos(pa.bounds.low.x, pb.bounds.high.x) {
                        self.record_edge(a, b, pb, 0);
                    }
                    if mask_a & 2 != 0 && blocks_neg(pa.bounds.high.x, pb.bounds.low.x) {
                        self.record_edge(a, b, pb, 1);
                    }
                }
                if !pb.fixed {
                    if mask_b & 1 != 0 && blocks_pos(pb.bounds.low.x, pa.bounds.high.x) {
                        self.record_edge(b, a, pa, 0);
                    }
                    if mask_b & 2 != 0 && blocks_neg(pb.bounds.high.x, pa.bounds.low.x) {
                        self.record_edge(b, a, pa, 1);
                    }
                }
            }
            active.push(b);
        }
    }

    fn sweep_yz_dirs(&mut self, parts: &[AssyPart], order: &[usize], max_gap: f64) {
        let mut active: Vec<usize> = Vec::new();
        for &b in order {
            let Some(pb) = parts.get(b) else {
                continue;
            };
            let lo_x = pb.bounds.low.x - max_gap;
            active.retain(|&a| parts.get(a).is_some_and(|pa| pa.bounds.high.x > lo_x + EPS));
            let mask_b = self.dirs.get(b).map_or(0, |d| d.mask);
            for &a in &active {
                let Some(pa) = parts.get(a) else {
                    continue;
                };
                let mask_a = self.dirs.get(a).map_or(0, |d| d.mask);
                if ((mask_a | mask_b) & 0b11_1100) == 0 {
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
                let oz = spans_overlap(
                    pa.bounds.low.z,
                    pa.bounds.high.z,
                    pb.bounds.low.z,
                    pb.bounds.high.z,
                    gap,
                );
                if oz {
                    if !pa.fixed {
                        if mask_a & 4 != 0 && blocks_pos(pa.bounds.low.y, pb.bounds.high.y) {
                            self.record_edge(a, b, pb, 2);
                        }
                        if mask_a & 8 != 0 && blocks_neg(pa.bounds.high.y, pb.bounds.low.y) {
                            self.record_edge(a, b, pb, 3);
                        }
                    }
                    if !pb.fixed {
                        if mask_b & 4 != 0 && blocks_pos(pb.bounds.low.y, pa.bounds.high.y) {
                            self.record_edge(b, a, pa, 2);
                        }
                        if mask_b & 8 != 0 && blocks_neg(pb.bounds.high.y, pa.bounds.low.y) {
                            self.record_edge(b, a, pa, 3);
                        }
                    }
                }
                let oy = spans_overlap(
                    pa.bounds.low.y,
                    pa.bounds.high.y,
                    pb.bounds.low.y,
                    pb.bounds.high.y,
                    gap,
                );
                if oy {
                    if !pa.fixed {
                        if mask_a & 16 != 0 && blocks_pos(pa.bounds.low.z, pb.bounds.high.z) {
                            self.record_edge(a, b, pb, 4);
                        }
                        if mask_a & 32 != 0 && blocks_neg(pa.bounds.high.z, pb.bounds.low.z) {
                            self.record_edge(a, b, pb, 5);
                        }
                    }
                    if !pb.fixed {
                        if mask_b & 16 != 0 && blocks_pos(pb.bounds.low.z, pa.bounds.high.z) {
                            self.record_edge(b, a, pa, 4);
                        }
                        if mask_b & 32 != 0 && blocks_neg(pb.bounds.high.z, pa.bounds.low.z) {
                            self.record_edge(b, a, pa, 5);
                        }
                    }
                }
            }
            active.push(b);
        }
    }
}

fn build_block_graph(parts: &[AssyPart], valid: &[bool]) -> BlockGraph {
    let n = parts.len();
    let mut dirs = Vec::with_capacity(n);
    let mut valid_idx = Vec::with_capacity(n);
    let mut max_gap = 0.0_f64;
    let mut need_x = false;
    let mut need_yz = false;
    for (i, (p, &ok)) in parts.iter().zip(valid.iter()).enumerate() {
        let ds = if p.fixed || !ok {
            DirSet::empty()
        } else {
            let set = DirSet::from_dirs(&p.dirs);
            need_x |= (set.mask & 0b00_0011) != 0;
            need_yz |= (set.mask & 0b11_1100) != 0;
            set
        };
        dirs.push(ds);
        if ok {
            max_gap = max_gap.max(p.clearance_mm);
            valid_idx.push(i);
        }
    }
    let mut graph = BlockGraph {
        dirs,
        counts: vec![[0usize; 6]; n],
        dependents: vec![Vec::new(); n],
    };
    if need_x {
        valid_idx.sort_unstable_by(|&a, &b| {
            let ya = parts.get(a).map_or(0.0, |p| p.bounds.low.y);
            let yb = parts.get(b).map_or(0.0, |p| p.bounds.low.y);
            ya.total_cmp(&yb)
        });
        graph.sweep_x_dirs(parts, &valid_idx, max_gap);
    }
    if need_yz {
        valid_idx.sort_unstable_by(|&a, &b| {
            let xa = parts.get(a).map_or(0.0, |p| p.bounds.low.x);
            let xb = parts.get(b).map_or(0.0, |p| p.bounds.low.x);
            xa.total_cmp(&xb)
        });
        graph.sweep_yz_dirs(parts, &valid_idx, max_gap);
    }
    graph
}

fn free_dir(set: &DirSet, row: &[usize; 6]) -> Option<RemoveDir> {
    for pos in 0..usize::from(set.len) {
        let &di = set.order.get(pos)?;
        if row.get(usize::from(di)).copied() == Some(0) {
            return Some(RemoveDir::from_index(di));
        }
    }
    None
}

#[must_use]
pub fn prove_disassembly(parts: &[AssyPart]) -> DisassemblyReport {
    let mut issues = Vec::new();
    let mut valid = vec![true; parts.len()];
    let mut fixed_count = 0usize;
    let mut removable_count = 0usize;

    for (part, flag) in parts.iter().zip(valid.iter_mut()) {
        if !box_finite(part.bounds) || !part.clearance_mm.is_finite() {
            push_unique(&mut issues, DisassemblyIssue::NonFiniteInput);
            *flag = false;
            continue;
        }
        if !box_ordered(part.bounds) {
            push_unique(&mut issues, DisassemblyIssue::InvalidBounds);
            *flag = false;
        }
        if part.clearance_mm < 0.0 {
            push_unique(&mut issues, DisassemblyIssue::InvalidClearance);
            *flag = false;
        }
        if part.fixed {
            fixed_count += 1;
        } else {
            removable_count += 1;
            if part.dirs.is_empty() {
                push_unique(&mut issues, DisassemblyIssue::NoDirections);
            }
        }
    }

    let mut graph = build_block_graph(parts, &valid);
    let mut removed = vec![false; parts.len()];
    let mut queued = vec![false; parts.len()];
    let mut ready: BinaryHeap<Reverse<usize>> = BinaryHeap::new();

    for (i, (((part, &is_valid), set), row)) in parts
        .iter()
        .zip(valid.iter())
        .zip(graph.dirs.iter())
        .zip(graph.counts.iter())
        .enumerate()
    {
        if !part.fixed && is_valid && free_dir(set, row).is_some() {
            ready.push(Reverse(i));
            if let Some(q) = queued.get_mut(i) {
                *q = true;
            }
        }
    }

    let mut steps = Vec::with_capacity(removable_count);
    while let Some(Reverse(i)) = ready.pop() {
        let Some(is_removed) = removed.get_mut(i) else {
            continue;
        };
        if *is_removed {
            continue;
        }
        let (Some(set), Some(row), Some(part)) =
            (graph.dirs.get(i), graph.counts.get(i), parts.get(i))
        else {
            continue;
        };
        let Some(direction) = free_dir(set, row) else {
            continue;
        };
        *is_removed = true;
        steps.push(DisassemblyStep {
            order: steps.len(),
            part: part.name.clone(),
            direction,
        });
        let Some(deps) = graph.dependents.get(i) else {
            continue;
        };
        for &(dep, dep_di) in deps {
            if removed.get(dep).copied().unwrap_or(true) {
                continue;
            }
            if let Some(count) = graph
                .counts
                .get_mut(dep)
                .and_then(|row| row.get_mut(usize::from(dep_di)))
            {
                *count = count.saturating_sub(1);
                if *count == 0
                    && let Some(q) = queued.get_mut(dep)
                    && !*q
                {
                    ready.push(Reverse(dep));
                    *q = true;
                }
            }
        }
    }

    let mut trapped = Vec::new();
    for (part, &is_removed) in parts.iter().zip(removed.iter()) {
        if !part.fixed && !is_removed {
            trapped.push(part.name.clone());
        }
    }
    let witnesses = compute_witnesses(parts, &valid, &removed, &graph.dirs);
    if !trapped.is_empty() {
        let mut genuine_trapped = 0usize;
        let mut saw_enclosed = false;
        for name in &trapped {
            if witnesses
                .iter()
                .any(|w| w.part == *name && w.is_aabb_enclosed)
            {
                saw_enclosed = true;
            } else {
                genuine_trapped += 1;
            }
        }
        if genuine_trapped > 0 {
            push_unique(&mut issues, DisassemblyIssue::TrappedPart);
        }
        if saw_enclosed {
            push_unique(&mut issues, DisassemblyIssue::AabbEnclosed);
        }
        if genuine_trapped > 1 {
            push_unique(&mut issues, DisassemblyIssue::Deadlock);
        }
    }
    let passed = issues.is_empty();
    DisassemblyReport {
        passed,
        steps,
        trapped,
        witnesses,
        fixed_count,
        removable_count,
        issues,
    }
}
