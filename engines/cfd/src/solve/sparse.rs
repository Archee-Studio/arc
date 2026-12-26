use crate::network::PIVOT_FLOOR;

use super::order::minimum_degree_order;
use super::{CompiledBranch, NodeSlot};

pub(super) struct SparseLdl {
    n: usize,
    perm: Vec<usize>,
    inv_perm: Vec<usize>,
    ap: Vec<usize>,
    ai: Vec<usize>,
    ax: Vec<f64>,
    diag: Vec<f64>,
    branch_ax: Vec<usize>,
    lp: Vec<usize>,
    li: Vec<usize>,
    lx: Vec<f64>,
    d: Vec<f64>,
    parent: Vec<usize>,
    l_count: Vec<usize>,
    y: Vec<f64>,
    pattern: Vec<usize>,
    flag: Vec<usize>,
    rhs_p: Vec<f64>,
}

impl SparseLdl {
    pub(super) fn build(n: usize, branches: &[CompiledBranch]) -> Self {
        let perm = minimum_degree_order(n, branches);
        let mut inv_perm = vec![0usize; n];
        for (k, &orig) in perm.iter().enumerate() {
            if let Some(slot) = inv_perm.get_mut(orig) {
                *slot = k;
            }
        }
        let mut col_lists: Vec<Vec<usize>> = vec![Vec::new(); n];
        for branch in branches {
            if let (NodeSlot::Free(u), NodeSlot::Free(v)) = (branch.from, branch.to)
                && u != v
            {
                let pu = inv_perm.get(u).copied().unwrap_or(0);
                let pv = inv_perm.get(v).copied().unwrap_or(0);
                let (lo, hi) = if pu < pv { (pu, pv) } else { (pv, pu) };
                if let Some(list) = col_lists.get_mut(hi) {
                    list.push(lo);
                }
            }
        }
        let mut ap = vec![0usize; n + 1];
        let mut ai = Vec::new();
        for (hi, list) in col_lists.iter_mut().enumerate() {
            list.sort_unstable();
            list.dedup();
            ai.extend_from_slice(list);
            if let Some(slot) = ap.get_mut(hi + 1) {
                *slot = ai.len();
            }
        }
        let nnz_a = ai.len();
        let no_entry = nnz_a;
        let mut branch_ax = vec![no_entry; branches.len()];
        for (idx, branch) in branches.iter().enumerate() {
            if let (NodeSlot::Free(u), NodeSlot::Free(v)) = (branch.from, branch.to)
                && u != v
            {
                let pu = inv_perm.get(u).copied().unwrap_or(0);
                let pv = inv_perm.get(v).copied().unwrap_or(0);
                let (lo, hi) = if pu < pv { (pu, pv) } else { (pv, pu) };
                let start = ap.get(hi).copied().unwrap_or(0);
                let end = ap.get(hi + 1).copied().unwrap_or(start);
                if let Some(col) = ai.get(start..end)
                    && let Ok(off) = col.binary_search(&lo)
                    && let Some(slot) = branch_ax.get_mut(idx)
                {
                    *slot = start + off;
                }
            }
        }
        let mut parent = vec![n; n];
        let mut flag = vec![n; n];
        let mut lnz = vec![0usize; n];
        for k in 0..n {
            if let Some(f) = flag.get_mut(k) {
                *f = k;
            }
            let start = ap.get(k).copied().unwrap_or(0);
            let end = ap.get(k + 1).copied().unwrap_or(start);
            for p in start..end {
                let mut i = ai.get(p).copied().unwrap_or(n);
                while i < n && flag.get(i).copied().unwrap_or(k) != k {
                    if let Some(par) = parent.get_mut(i)
                        && *par == n
                    {
                        *par = k;
                    }
                    if let Some(c) = lnz.get_mut(i) {
                        *c += 1;
                    }
                    if let Some(f) = flag.get_mut(i) {
                        *f = k;
                    }
                    i = parent.get(i).copied().unwrap_or(n);
                }
            }
        }
        let mut lp = vec![0usize; n + 1];
        for k in 0..n {
            let prev = lp.get(k).copied().unwrap_or(0);
            let count = lnz.get(k).copied().unwrap_or(0);
            if let Some(next) = lp.get_mut(k + 1) {
                *next = prev + count;
            }
        }
        let nnz_l = lp.get(n).copied().unwrap_or(0);
        Self {
            n,
            perm,
            inv_perm,
            ap,
            ai,
            ax: vec![0.0; nnz_a],
            diag: vec![0.0; n],
            branch_ax,
            lp,
            li: vec![0usize; nnz_l],
            lx: vec![0.0; nnz_l],
            d: vec![0.0; n],
            parent,
            l_count: vec![0usize; n],
            y: vec![0.0; n],
            pattern: vec![0usize; n],
            flag,
            rhs_p: vec![0.0; n],
        }
    }

    fn assemble_numeric(
        &mut self,
        branches: &[CompiledBranch],
        slopes: &[f64],
        r_head: &[f64],
        r_bal: &[f64],
    ) {
        let no_entry = self.ax.len();
        self.diag.fill(0.0);
        self.ax.fill(0.0);
        for (u, &bal) in r_bal.iter().enumerate() {
            let pu = self.inv_perm.get(u).copied().unwrap_or(0);
            if let Some(slot) = self.rhs_p.get_mut(pu) {
                *slot = bal;
            }
        }
        for (idx, branch) in branches.iter().enumerate() {
            let slope = slopes.get(idx).copied().unwrap_or(1.0);
            let inv_s = 1.0 / slope;
            let r_m = r_head.get(idx).copied().unwrap_or(0.0);
            if let NodeSlot::Free(u) = branch.from {
                let pu = self.inv_perm.get(u).copied().unwrap_or(0);
                if let Some(cell) = self.diag.get_mut(pu) {
                    *cell += inv_s;
                }
                if let Some(cell) = self.rhs_p.get_mut(pu) {
                    *cell -= inv_s * r_m;
                }
            }
            if let NodeSlot::Free(v) = branch.to {
                let pv = self.inv_perm.get(v).copied().unwrap_or(0);
                if let Some(cell) = self.diag.get_mut(pv) {
                    *cell += inv_s;
                }
                if let Some(cell) = self.rhs_p.get_mut(pv) {
                    *cell += inv_s * r_m;
                }
            }
            let ax_pos = self.branch_ax.get(idx).copied().unwrap_or(no_entry);
            if ax_pos < no_entry
                && let Some(cell) = self.ax.get_mut(ax_pos)
            {
                *cell -= inv_s;
            }
        }
    }

    fn factor_column(&mut self, k: usize) -> bool {
        let n = self.n;
        let mut top = n;
        if let Some(slot) = self.y.get_mut(k) {
            *slot = 0.0;
        }
        if let Some(f) = self.flag.get_mut(k) {
            *f = k;
        }
        let p_start = self.ap.get(k).copied().unwrap_or(0);
        let p_end = self.ap.get(k + 1).copied().unwrap_or(p_start);
        for p in p_start..p_end {
            let mut i = self.ai.get(p).copied().unwrap_or(n);
            if i <= k {
                let val = self.ax.get(p).copied().unwrap_or(0.0);
                if let Some(slot) = self.y.get_mut(i) {
                    *slot = val;
                }
                let mut len = 0usize;
                while i < n && self.flag.get(i).copied().unwrap_or(k) != k {
                    if let Some(slot) = self.pattern.get_mut(len) {
                        *slot = i;
                    }
                    len += 1;
                    if let Some(f) = self.flag.get_mut(i) {
                        *f = k;
                    }
                    i = self.parent.get(i).copied().unwrap_or(n);
                }
                while len > 0 {
                    len -= 1;
                    top -= 1;
                    let item = self.pattern.get(len).copied().unwrap_or(0);
                    if let Some(slot) = self.pattern.get_mut(top) {
                        *slot = item;
                    }
                }
            }
        }
        let mut d_k = self.diag.get(k).copied().unwrap_or(0.0);
        while top < n {
            let i = self.pattern.get(top).copied().unwrap_or(0);
            top += 1;
            let yi = self.y.get(i).copied().unwrap_or(0.0);
            if let Some(slot) = self.y.get_mut(i) {
                *slot = 0.0;
            }
            let p_s = self.lp.get(i).copied().unwrap_or(0);
            let cnt = self.l_count.get(i).copied().unwrap_or(0);
            let p_e = p_s + cnt;
            for p in p_s..p_e {
                let row = self.li.get(p).copied().unwrap_or(0);
                let lx_val = self.lx.get(p).copied().unwrap_or(0.0);
                if let Some(slot) = self.y.get_mut(row) {
                    *slot -= lx_val * yi;
                }
            }
            let d_i = self.d.get(i).copied().unwrap_or(0.0);
            let l_ki = yi / d_i;
            d_k -= l_ki * yi;
            if let Some(slot) = self.li.get_mut(p_e) {
                *slot = k;
            }
            if let Some(slot) = self.lx.get_mut(p_e) {
                *slot = l_ki;
            }
            if let Some(slot) = self.l_count.get_mut(i) {
                *slot = cnt + 1;
            }
        }
        if d_k <= PIVOT_FLOOR || !d_k.is_finite() {
            return false;
        }
        if let Some(slot) = self.d.get_mut(k) {
            *slot = d_k;
        }
        true
    }

    fn solve_triangular(&mut self, out_dp: &mut [f64]) {
        let n = self.n;
        for j in 0..n {
            let xj = self.rhs_p.get(j).copied().unwrap_or(0.0);
            let p_s = self.lp.get(j).copied().unwrap_or(0);
            let p_e = self.lp.get(j + 1).copied().unwrap_or(p_s);
            for p in p_s..p_e {
                let row = self.li.get(p).copied().unwrap_or(0);
                let lx_val = self.lx.get(p).copied().unwrap_or(0.0);
                if let Some(slot) = self.rhs_p.get_mut(row) {
                    *slot -= lx_val * xj;
                }
            }
        }
        for j in 0..n {
            let d_j = self.d.get(j).copied().unwrap_or(1.0);
            if let Some(slot) = self.rhs_p.get_mut(j) {
                *slot /= d_j;
            }
        }
        for j in (0..n).rev() {
            let mut sum = self.rhs_p.get(j).copied().unwrap_or(0.0);
            let p_s = self.lp.get(j).copied().unwrap_or(0);
            let p_e = self.lp.get(j + 1).copied().unwrap_or(p_s);
            for p in p_s..p_e {
                let row = self.li.get(p).copied().unwrap_or(0);
                let lx_val = self.lx.get(p).copied().unwrap_or(0.0);
                let xr = self.rhs_p.get(row).copied().unwrap_or(0.0);
                sum -= lx_val * xr;
            }
            if let Some(slot) = self.rhs_p.get_mut(j) {
                *slot = sum;
            }
        }
        for (k, &orig) in self.perm.iter().enumerate() {
            let val = self.rhs_p.get(k).copied().unwrap_or(0.0);
            if let Some(slot) = out_dp.get_mut(orig) {
                *slot = val;
            }
        }
    }

    pub(super) fn factor_and_solve(
        &mut self,
        branches: &[CompiledBranch],
        slopes: &[f64],
        r_head: &[f64],
        r_bal: &[f64],
        out_dp: &mut [f64],
    ) -> bool {
        let n = self.n;
        if n == 0 {
            return true;
        }
        self.assemble_numeric(branches, slopes, r_head, r_bal);
        self.l_count.fill(0);
        self.flag.fill(n);
        for k in 0..n {
            if !self.factor_column(k) {
                return false;
            }
        }
        self.solve_triangular(out_dp);
        true
    }
}

#[cfg(test)]
#[path = "sparse.test.rs"]
mod tests;
