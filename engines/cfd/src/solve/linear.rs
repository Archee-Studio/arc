use std::collections::BTreeMap;

use crate::error::CfdError;
use crate::network::{Network, PIVOT_FLOOR, is_zero};

use super::sparse::SparseLdl;
use super::{CompiledBranch, NodeSlot, Scratch};

pub(super) fn check_reachable(
    network: &Network,
    node_index: &BTreeMap<&str, usize>,
    fixed_nodes: &[usize],
) -> Result<(), CfdError> {
    let n = network.nodes.len();
    let mut degree = vec![0usize; n];
    for branch in &network.branches {
        if let (Some(&u), Some(&v)) = (
            node_index.get(branch.from_node.as_str()),
            node_index.get(branch.to_node.as_str()),
        ) {
            if let Some(d) = degree.get_mut(u) {
                *d += 1;
            }
            if let Some(d) = degree.get_mut(v) {
                *d += 1;
            }
        }
    }
    let mut offsets = vec![0usize; n + 1];
    for i in 0..n {
        let prev = offsets.get(i).copied().unwrap_or(0);
        let deg = degree.get(i).copied().unwrap_or(0);
        if let Some(next) = offsets.get_mut(i + 1) {
            *next = prev + deg;
        }
    }
    let total_edges = offsets.get(n).copied().unwrap_or(0);
    let mut adj = vec![0usize; total_edges];
    let mut cursor = offsets.get(..n).map_or_else(Vec::new, <[usize]>::to_vec);
    for branch in &network.branches {
        if let (Some(&u), Some(&v)) = (
            node_index.get(branch.from_node.as_str()),
            node_index.get(branch.to_node.as_str()),
        ) {
            if let Some(pos) = cursor.get_mut(u) {
                if let Some(cell) = adj.get_mut(*pos) {
                    *cell = v;
                }
                *pos += 1;
            }
            if let Some(pos) = cursor.get_mut(v) {
                if let Some(cell) = adj.get_mut(*pos) {
                    *cell = u;
                }
                *pos += 1;
            }
        }
    }
    let mut seen = vec![0u8; n];
    let mut frontier = Vec::with_capacity(n);
    for &idx in fixed_nodes {
        if seen.get(idx).copied().unwrap_or(1) == 0 {
            if let Some(flag) = seen.get_mut(idx) {
                *flag = 1;
            }
            frontier.push(idx);
        }
    }
    while let Some(u) = frontier.pop() {
        let start = offsets.get(u).copied().unwrap_or(0);
        let end = offsets.get(u + 1).copied().unwrap_or(start);
        if let Some(neighbors) = adj.get(start..end) {
            for &v in neighbors {
                if seen.get(v).copied().unwrap_or(1) == 0 {
                    if let Some(flag) = seen.get_mut(v) {
                        *flag = 1;
                    }
                    frontier.push(v);
                }
            }
        }
    }
    let mut cut = Vec::new();
    for (idx, node) in network.nodes.iter().enumerate() {
        if seen.get(idx).copied().unwrap_or(0) == 0 {
            cut.push(node.id.clone());
        }
    }
    if !cut.is_empty() {
        cut.sort();
        return Err(CfdError::UnreachableNodes { nodes: cut });
    }
    Ok(())
}

fn dense_solve(
    size: usize,
    matrix: &mut [f64],
    rhs: &mut [f64],
    out: &mut [f64],
) -> Result<(), CfdError> {
    if size == 0 {
        return Ok(());
    }
    for col in 0..size {
        let mut pivot_row = col;
        let mut pivot_abs = matrix.get(col * size + col).copied().unwrap_or(0.0).abs();
        for row in (col + 1)..size {
            let candidate = matrix.get(row * size + col).copied().unwrap_or(0.0).abs();
            if candidate > pivot_abs {
                pivot_abs = candidate;
                pivot_row = row;
            }
        }
        if pivot_abs < PIVOT_FLOOR || !pivot_abs.is_finite() {
            return Err(CfdError::SingularSystem);
        }
        if pivot_row != col {
            for k in col..size {
                matrix.swap(col * size + k, pivot_row * size + k);
            }
            rhs.swap(col, pivot_row);
        }
        let split_at = (col + 1) * size;
        let (head, tail) = matrix.split_at_mut(split_at);
        let Some(pivot_slice) = head.get(col * size + col..split_at) else {
            return Err(CfdError::SingularSystem);
        };
        let diag = pivot_slice.first().copied().unwrap_or(0.0);
        let pivot_rhs = rhs.get(col).copied().unwrap_or(0.0);
        let pivot_tail = pivot_slice.get(1..).unwrap_or(&[]);
        for (offset, row_chunk) in tail.chunks_exact_mut(size).enumerate() {
            let row = col + 1 + offset;
            let Some(entry_slot) = row_chunk.get_mut(col) else {
                continue;
            };
            let entry = *entry_slot;
            if is_zero(entry) {
                continue;
            }
            let ratio = entry / diag;
            *entry_slot = 0.0;
            if let Some(dst) = row_chunk.get_mut(col + 1..) {
                for (d, &t) in dst.iter_mut().zip(pivot_tail.iter()) {
                    *d -= ratio * t;
                }
            }
            if let Some(target) = rhs.get_mut(row) {
                *target -= ratio * pivot_rhs;
            }
        }
    }
    for row in (0..size).rev() {
        let mut sum = rhs.get(row).copied().unwrap_or(0.0);
        if let (Some(row_slice), Some(x_slice)) = (
            matrix.get(row * size + row + 1..(row + 1) * size),
            out.get(row + 1..size),
        ) {
            for (&coeff, &x) in row_slice.iter().zip(x_slice.iter()) {
                sum -= coeff * x;
            }
        }
        let diag = matrix.get(row * size + row).copied().unwrap_or(0.0);
        if diag.abs() < PIVOT_FLOOR || !diag.is_finite() {
            return Err(CfdError::SingularSystem);
        }
        if let Some(cell) = out.get_mut(row) {
            *cell = sum / diag;
        }
    }
    Ok(())
}

fn solve_step_dense(
    branches: &[CompiledBranch],
    free_count: usize,
    scratch: &mut Scratch,
) -> Result<(), CfdError> {
    let count = branches.len();
    let mut matrix = vec![0.0; free_count * free_count];
    let mut rhs = scratch
        .current
        .get(count..)
        .map_or_else(Vec::new, <[f64]>::to_vec);
    for (idx, branch) in branches.iter().enumerate() {
        let slope = scratch.slopes.get(idx).copied().unwrap_or(1.0);
        let inv_slope = 1.0 / slope;
        let r_m = scratch.current.get(idx).copied().unwrap_or(0.0);
        if let NodeSlot::Free(from) = branch.from {
            if let Some(cell) = matrix.get_mut(from * free_count + from) {
                *cell += inv_slope;
            }
            if let Some(cell) = rhs.get_mut(from) {
                *cell -= inv_slope * r_m;
            }
        }
        if let NodeSlot::Free(to) = branch.to {
            if let Some(cell) = matrix.get_mut(to * free_count + to) {
                *cell += inv_slope;
            }
            if let Some(cell) = rhs.get_mut(to) {
                *cell += inv_slope * r_m;
            }
        }
        if let (NodeSlot::Free(from), NodeSlot::Free(to)) = (branch.from, branch.to) {
            if let Some(cell) = matrix.get_mut(from * free_count + to) {
                *cell -= inv_slope;
            }
            if let Some(cell) = matrix.get_mut(to * free_count + from) {
                *cell -= inv_slope;
            }
        }
    }
    dense_solve(free_count, &mut matrix, &mut rhs, &mut scratch.step_p)
}

pub(super) fn solve_step_schur(
    branches: &[CompiledBranch],
    free_count: usize,
    ldl: &mut SparseLdl,
    scratch: &mut Scratch,
) -> Result<(), CfdError> {
    let count = branches.len();
    for slope in &scratch.slopes {
        if slope.abs() < PIVOT_FLOOR || !slope.is_finite() {
            return Err(CfdError::SingularSystem);
        }
    }
    let solved = if let (Some(r_head), Some(r_bal)) =
        (scratch.current.get(..count), scratch.current.get(count..))
    {
        ldl.factor_and_solve(
            branches,
            &scratch.slopes,
            r_head,
            r_bal,
            &mut scratch.step_p,
        )
    } else {
        false
    };
    if !solved {
        solve_step_dense(branches, free_count, scratch)?;
    }
    for (idx, branch) in branches.iter().enumerate() {
        let dp_from = match branch.from {
            NodeSlot::Fixed(_) => 0.0,
            NodeSlot::Free(u) => scratch.step_p.get(u).copied().unwrap_or(0.0),
        };
        let dp_to = match branch.to {
            NodeSlot::Fixed(_) => 0.0,
            NodeSlot::Free(u) => scratch.step_p.get(u).copied().unwrap_or(0.0),
        };
        let r_m = scratch.current.get(idx).copied().unwrap_or(0.0);
        let slope = scratch.slopes.get(idx).copied().unwrap_or(1.0);
        if let Some(cell) = scratch.step_m.get_mut(idx) {
            *cell = (dp_from - dp_to + r_m) / slope;
        }
    }
    Ok(())
}
