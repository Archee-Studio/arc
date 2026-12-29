use crate::math::error::MathError;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IncidenceGraph {
    n_eqs: usize,
    n_vars: usize,
    row_ptr: Vec<usize>,
    col_idx: Vec<usize>,
}

impl IncidenceGraph {
    pub fn from_adj(n_eqs: usize, n_vars: usize, adj: &[&[usize]]) -> Result<Self, MathError> {
        if adj.len() != n_eqs {
            return Err(MathError::InvalidDimension {
                expected: n_eqs,
                actual: adj.len(),
            });
        }
        let mut row_ptr = Vec::with_capacity(n_eqs.saturating_add(1));
        let mut col_idx = Vec::new();
        row_ptr.push(0);
        for &vars in adj {
            let mut dedup: Vec<usize> = Vec::with_capacity(vars.len());
            for &v in vars {
                if v >= n_vars {
                    return Err(MathError::GraphIndexOutOfBounds {
                        index: v,
                        limit: n_vars,
                    });
                }
                dedup.push(v);
            }
            dedup.sort_unstable();
            dedup.dedup();
            col_idx.extend_from_slice(&dedup);
            row_ptr.push(col_idx.len());
        }
        Ok(Self {
            n_eqs,
            n_vars,
            row_ptr,
            col_idx,
        })
    }

    pub fn from_csr(
        n_eqs: usize,
        n_vars: usize,
        row_ptr: Vec<usize>,
        col_idx: Vec<usize>,
    ) -> Result<Self, MathError> {
        let expected_rows = n_eqs.saturating_add(1);
        if row_ptr.len() != expected_rows {
            return Err(MathError::InvalidDimension {
                expected: expected_rows,
                actual: row_ptr.len(),
            });
        }
        if row_ptr.first().copied() != Some(0) {
            return Err(MathError::GraphIndexOutOfBounds {
                index: 0,
                limit: col_idx.len(),
            });
        }
        let mut prev = 0usize;
        for &ptr in &row_ptr {
            if ptr < prev || ptr > col_idx.len() {
                return Err(MathError::GraphIndexOutOfBounds {
                    index: ptr,
                    limit: col_idx.len(),
                });
            }
            prev = ptr;
        }
        if prev != col_idx.len() {
            return Err(MathError::GraphIndexOutOfBounds {
                index: prev,
                limit: col_idx.len(),
            });
        }
        for &v in &col_idx {
            if v >= n_vars {
                return Err(MathError::GraphIndexOutOfBounds {
                    index: v,
                    limit: n_vars,
                });
            }
        }
        let mut norm_row_ptr = Vec::with_capacity(expected_rows);
        let mut norm_col_idx = Vec::with_capacity(col_idx.len());
        norm_row_ptr.push(0);
        for eq_idx in 0..n_eqs {
            let start = row_ptr.get(eq_idx).copied().unwrap_or(0);
            let end = row_ptr.get(eq_idx.saturating_add(1)).copied().unwrap_or(start);
            let mut row = col_idx.get(start..end).unwrap_or(&[]).to_vec();
            row.sort_unstable();
            row.dedup();
            norm_col_idx.extend_from_slice(&row);
            norm_row_ptr.push(norm_col_idx.len());
        }
        Ok(Self {
            n_eqs,
            n_vars,
            row_ptr: norm_row_ptr,
            col_idx: norm_col_idx,
        })
    }

    #[must_use]
    pub const fn n_eqs(&self) -> usize {
        self.n_eqs
    }

    #[must_use]
    pub const fn n_vars(&self) -> usize {
        self.n_vars
    }

    #[must_use]
    pub fn eq_vars(&self, eq_idx: usize) -> &[usize] {
        let Some(&start) = self.row_ptr.get(eq_idx) else {
            return &[];
        };
        let Some(&end) = self.row_ptr.get(eq_idx.saturating_add(1)) else {
            return &[];
        };
        self.col_idx.get(start..end).unwrap_or(&[])
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockKind {
    Scalar,
    Coupled,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BltBlock {
    pub eqs: Vec<usize>,
    pub vars: Vec<usize>,
    pub kind: BlockKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BltStatus {
    Balanced,
    UnderConstrained,
    OverConstrained,
    UnderAndOverConstrained,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BltResult {
    pub status: BltStatus,
    pub blocks: Vec<BltBlock>,
    pub free_vars: Vec<usize>,
    pub redundant_eqs: Vec<usize>,
    pub eq_to_var: Vec<Option<usize>>,
}

fn augment(
    eq_idx: usize,
    graph: &IncidenceGraph,
    visited: &mut [bool],
    var_to_eq: &mut [Option<usize>],
) -> bool {
    for &v in graph.eq_vars(eq_idx) {
        let Some(vis) = visited.get_mut(v) else {
            continue;
        };
        if *vis {
            continue;
        }
        *vis = true;
        let current = var_to_eq.get(v).copied().flatten();
        let can_take = match current {
            None => true,
            Some(prev_eq) => augment(prev_eq, graph, visited, var_to_eq),
        };
        if can_take {
            if let Some(slot) = var_to_eq.get_mut(v) {
                *slot = Some(eq_idx);
            }
            return true;
        }
    }
    false
}

#[derive(Clone, Copy)]
struct TarjanFrame {
    node: usize,
    edge_pos: usize,
}

fn build_dep_csr(
    graph: &IncidenceGraph,
    eq_to_var: &[Option<usize>],
    var_to_eq: &[Option<usize>],
) -> (Vec<usize>, Vec<usize>) {
    let n = graph.n_eqs();
    let mut row_ptr = Vec::with_capacity(n.saturating_add(1));
    let mut col_idx = Vec::new();
    row_ptr.push(0);
    for eq_idx in 0..n {
        if let Some(Some(assigned_var)) = eq_to_var.get(eq_idx).copied() {
            for &v in graph.eq_vars(eq_idx) {
                if v == assigned_var {
                    continue;
                }
                if let Some(Some(dep_eq)) = var_to_eq.get(v).copied() {
                    col_idx.push(dep_eq);
                }
            }
        }
        row_ptr.push(col_idx.len());
    }
    (row_ptr, col_idx)
}

fn tarjan_scc(
    n_eqs: usize,
    eq_to_var: &[Option<usize>],
    dep_row: &[usize],
    dep_col: &[usize],
) -> Vec<Vec<usize>> {
    let mut next_index = 0usize;
    let mut indices: Vec<Option<usize>> = vec![None; n_eqs];
    let mut lowlink: Vec<usize> = vec![0; n_eqs];
    let mut on_stack: Vec<bool> = vec![false; n_eqs];
    let mut tarjan_stack: Vec<usize> = Vec::with_capacity(n_eqs);
    let mut call_stack: Vec<TarjanFrame> = Vec::with_capacity(n_eqs);
    let mut sccs: Vec<Vec<usize>> = Vec::new();

    for start in 0..n_eqs {
        if eq_to_var.get(start).copied().flatten().is_none() {
            continue;
        }
        if indices.get(start).copied().flatten().is_some() {
            continue;
        }
        if let Some(slot) = indices.get_mut(start) {
            *slot = Some(next_index);
        }
        if let Some(slot) = lowlink.get_mut(start) {
            *slot = next_index;
        }
        next_index = next_index.saturating_add(1);
        tarjan_stack.push(start);
        if let Some(slot) = on_stack.get_mut(start) {
            *slot = true;
        }
        let start_pos = dep_row.get(start).copied().unwrap_or(0);
        call_stack.push(TarjanFrame {
            node: start,
            edge_pos: start_pos,
        });

        while let Some(frame) = call_stack.last_mut() {
            let v = frame.node;
            let end_pos = dep_row.get(v.saturating_add(1)).copied().unwrap_or(0);
            if frame.edge_pos < end_pos {
                let w = dep_col.get(frame.edge_pos).copied().unwrap_or(v);
                frame.edge_pos = frame.edge_pos.saturating_add(1);
                if indices.get(w).copied().flatten().is_none() {
                    if let Some(slot) = indices.get_mut(w) {
                        *slot = Some(next_index);
                    }
                    if let Some(slot) = lowlink.get_mut(w) {
                        *slot = next_index;
                    }
                    next_index = next_index.saturating_add(1);
                    tarjan_stack.push(w);
                    if let Some(slot) = on_stack.get_mut(w) {
                        *slot = true;
                    }
                    let w_pos = dep_row.get(w).copied().unwrap_or(0);
                    call_stack.push(TarjanFrame {
                        node: w,
                        edge_pos: w_pos,
                    });
                } else if on_stack.get(w).copied().unwrap_or(false) {
                    let w_idx = indices.get(w).copied().flatten().unwrap_or(usize::MAX);
                    if let Some(lv) = lowlink.get_mut(v) {
                        *lv = (*lv).min(w_idx);
                    }
                }
            } else {
                let _ = call_stack.pop();
                let v_idx = indices.get(v).copied().flatten().unwrap_or(0);
                let v_low = lowlink.get(v).copied().unwrap_or(0);
                if let Some(parent) = call_stack.last() {
                    let p = parent.node;
                    if let Some(lp) = lowlink.get_mut(p) {
                        *lp = (*lp).min(v_low);
                    }
                }
                if v_low == v_idx {
                    let mut comp = Vec::new();
                    while let Some(w) = tarjan_stack.pop() {
                        if let Some(slot) = on_stack.get_mut(w) {
                            *slot = false;
                        }
                        comp.push(w);
                        if w == v {
                            break;
                        }
                    }
                    comp.sort_unstable();
                    sccs.push(comp);
                }
            }
        }
    }
    sccs
}

#[must_use]
pub fn blt_decompose(graph: &IncidenceGraph) -> BltResult {
    let n_eqs = graph.n_eqs();
    let n_vars = graph.n_vars();
    let mut var_to_eq: Vec<Option<usize>> = vec![None; n_vars];
    for eq_idx in 0..n_eqs {
        let mut visited = vec![false; n_vars];
        let _ = augment(eq_idx, graph, &mut visited, &mut var_to_eq);
    }

    let mut eq_to_var: Vec<Option<usize>> = vec![None; n_eqs];
    let mut free_vars: Vec<usize> = Vec::new();
    for (v, &matched_eq) in var_to_eq.iter().enumerate() {
        match matched_eq {
            Some(eq_idx) => {
                if let Some(slot) = eq_to_var.get_mut(eq_idx) {
                    *slot = Some(v);
                }
            }
            None => free_vars.push(v),
        }
    }

    let mut redundant_eqs: Vec<usize> = Vec::new();
    for (eq_idx, &matched_var) in eq_to_var.iter().enumerate() {
        if matched_var.is_none() {
            redundant_eqs.push(eq_idx);
        }
    }

    let (dep_row, dep_col) = build_dep_csr(graph, &eq_to_var, &var_to_eq);
    let sccs = tarjan_scc(n_eqs, &eq_to_var, &dep_row, &dep_col);

    let mut blocks = Vec::with_capacity(sccs.len());
    for eqs in sccs {
        let mut vars = Vec::with_capacity(eqs.len());
        for &eq_idx in &eqs {
            if let Some(Some(v)) = eq_to_var.get(eq_idx).copied() {
                vars.push(v);
            }
        }
        vars.sort_unstable();
        let kind = if eqs.len() <= 1 {
            BlockKind::Scalar
        } else {
            BlockKind::Coupled
        };
        blocks.push(BltBlock { eqs, vars, kind });
    }

    let status = match (free_vars.is_empty(), redundant_eqs.is_empty()) {
        (true, true) => BltStatus::Balanced,
        (false, true) => BltStatus::UnderConstrained,
        (true, false) => BltStatus::OverConstrained,
        (false, false) => BltStatus::UnderAndOverConstrained,
    };

    BltResult {
        status,
        blocks,
        free_vars,
        redundant_eqs,
        eq_to_var,
    }
}
