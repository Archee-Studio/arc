use crate::error::SimError;

use super::block_coarse::CoarseSpace;

pub(crate) type Block3 = [[f64; 3]; 3];

const SSOR_OMEGA: f64 = 1.0;
const COARSE_MIN_NODES: usize = 400;

pub(crate) fn add3([a0, a1, a2]: [f64; 3], [b0, b1, b2]: [f64; 3]) -> [f64; 3] {
    [a0 + b0, a1 + b1, a2 + b2]
}

pub(crate) fn sub3([a0, a1, a2]: [f64; 3], [b0, b1, b2]: [f64; 3]) -> [f64; 3] {
    [a0 - b0, a1 - b1, a2 - b2]
}

pub(crate) fn dot3([a0, a1, a2]: [f64; 3], [b0, b1, b2]: [f64; 3]) -> f64 {
    a0 * b0 + a1 * b1 + a2 * b2
}

pub(crate) fn mul3(m: Block3, [v0, v1, v2]: [f64; 3]) -> [f64; 3] {
    let [[m00, m01, m02], [m10, m11, m12], [m20, m21, m22]] = m;
    [
        m00 * v0 + m01 * v1 + m02 * v2,
        m10 * v0 + m11 * v1 + m12 * v2,
        m20 * v0 + m21 * v1 + m22 * v2,
    ]
}

fn mul3_t(m: Block3, [v0, v1, v2]: [f64; 3]) -> [f64; 3] {
    let [[m00, m01, m02], [m10, m11, m12], [m20, m21, m22]] = m;
    [
        m00 * v0 + m10 * v1 + m20 * v2,
        m01 * v0 + m11 * v1 + m21 * v2,
        m02 * v0 + m12 * v1 + m22 * v2,
    ]
}

pub(crate) fn transpose3([[a00, a01, a02], [a10, a11, a12], [a20, a21, a22]]: Block3) -> Block3 {
    [[a00, a10, a20], [a01, a11, a21], [a02, a12, a22]]
}

fn dot_v3(a: &[[f64; 3]], b: &[[f64; 3]]) -> f64 {
    a.iter().zip(b.iter()).map(|(&u, &v)| dot3(u, v)).sum()
}

pub(crate) struct BlockCsr {
    row_ptr: Vec<usize>,
    col_idx: Vec<usize>,
    blocks: Vec<Block3>,
}

impl BlockCsr {
    pub(crate) fn from_tets<const K: usize>(n_nodes: usize, tets: &[[usize; K]]) -> Self {
        let mut adj: Vec<Vec<usize>> = vec![Vec::new(); n_nodes];
        for tet in tets {
            for &r in tet {
                if let Some(list) = adj.get_mut(r) {
                    for &c in tet {
                        if c >= r {
                            list.push(c);
                        }
                    }
                    if list.len() > 256 {
                        list.sort_unstable();
                        list.dedup();
                    }
                }
            }
        }
        let mut row_ptr = Vec::with_capacity(n_nodes + 1);
        row_ptr.push(0);
        let mut col_idx = Vec::new();
        for mut list in adj {
            list.sort_unstable();
            list.dedup();
            col_idx.append(&mut list);
            row_ptr.push(col_idx.len());
        }
        let blocks = vec![[[0.0_f64; 3]; 3]; col_idx.len()];
        Self { row_ptr, col_idx, blocks }
    }

    pub(crate) fn for_each_upper(&self, mut f: impl FnMut(usize, usize, Block3)) {
        for ri in 0..self.row_ptr.len().saturating_sub(1) {
            let (Some(&start), Some(&end)) = (self.row_ptr.get(ri), self.row_ptr.get(ri + 1))
            else {
                continue;
            };
            let (Some(cols), Some(blks)) =
                (self.col_idx.get(start..end), self.blocks.get(start..end))
            else {
                continue;
            };
            for (&cj, &blk) in cols.iter().zip(blks.iter()) {
                f(ri, cj, blk);
            }
        }
    }

    pub(crate) fn add_block(&mut self, fixed: &[[bool; 3]], r: usize, c: usize, blk: Block3) {
        let (ri, cj, b) = if r <= c { (r, c, blk) } else { (c, r, transpose3(blk)) };
        let fr = fixed.get(ri).copied().unwrap_or([true; 3]);
        let fc = fixed.get(cj).copied().unwrap_or([true; 3]);
        if (fr[0] && fr[1] && fr[2]) || (fc[0] && fc[1] && fc[2]) {
            return;
        }
        let (Some(&start), Some(&end)) = (self.row_ptr.get(ri), self.row_ptr.get(ri + 1)) else {
            return;
        };
        let slot_idx = if ri == cj {
            Some(start)
        } else {
            self.col_idx
                .get(start..end)
                .and_then(|cols| cols.binary_search(&cj).ok().map(|off| start + off))
        };
        if let Some(idx) = slot_idx
            && let Some(dst) = self.blocks.get_mut(idx)
        {
            for (dr, (dst_r, src_r)) in dst.iter_mut().zip(b.iter()).enumerate() {
                if fr.get(dr).copied().unwrap_or(true) {
                    continue;
                }
                for (dc, (d, &s)) in dst_r.iter_mut().zip(src_r.iter()).enumerate() {
                    if !fc.get(dc).copied().unwrap_or(true) {
                        *d += s;
                    }
                }
            }
        }
    }

    pub(crate) fn apply_fixed_diag(&mut self, fixed: &[[bool; 3]]) {
        for (ri, &fr) in fixed.iter().enumerate() {
            if !(fr[0] || fr[1] || fr[2]) {
                continue;
            }
            let (Some(&start), Some(&end)) = (self.row_ptr.get(ri), self.row_ptr.get(ri + 1))
            else {
                continue;
            };
            if start < end
                && self.col_idx.get(start).copied() == Some(ri)
                && let Some(dst) = self.blocks.get_mut(start)
            {
                for (d, &on) in fr.iter().enumerate() {
                    if on
                        && let Some(cell) = dst.get_mut(d).and_then(|row| row.get_mut(d))
                    {
                        *cell = 1.0;
                    }
                }
            }
        }
    }

    fn invert_scaled_diag(&self, fixed: &[[bool; 3]], omega: f64) -> Result<Vec<Block3>, SimError> {
        let n = self.row_ptr.len().saturating_sub(1);
        let mut scaled = Vec::with_capacity(n);
        for ri in 0..n {
            let (Some(&start), Some(&end)) = (self.row_ptr.get(ri), self.row_ptr.get(ri + 1))
            else {
                return Err(SimError::InvalidSpec {
                    field: "fixed",
                    detail: "row pointer out of bounds".to_owned(),
                });
            };
            let fr = fixed.get(ri).copied().unwrap_or([false; 3]);
            if start == end {
                if fr[0] && fr[1] && fr[2] {
                    scaled.push([[0.0; 3]; 3]);
                    continue;
                }
                return Err(SimError::InvalidSpec {
                    field: "fixed",
                    detail: "non-positive stiffness diagonal or unconnected node".to_owned(),
                });
            }
            let Some(&blk) = self.blocks.get(start) else {
                return Err(SimError::InvalidSpec {
                    field: "fixed",
                    detail: "missing stiffness diagonal block".to_owned(),
                });
            };
            let inv = invert_spd_3x3(blk)?;
            let mut sblk = [[0.0_f64; 3]; 3];
            for (dr, (srow, irow)) in sblk.iter_mut().zip(inv.iter()).enumerate() {
                let w = if fr.get(dr).copied().unwrap_or(false) { 0.0 } else { omega };
                for (d, &v) in srow.iter_mut().zip(irow.iter()) {
                    *d = w * v;
                }
            }
            scaled.push(sblk);
        }
        Ok(scaled)
    }

    fn mul_vec(&self, x: &[[f64; 3]], y: &mut [[f64; 3]]) -> Result<(), SimError> {
        let n = y.len();
        y.fill([0.0; 3]);
        for ri in 0..n {
            let (Some(&start), Some(&end)) = (self.row_ptr.get(ri), self.row_ptr.get(ri + 1))
            else {
                return Err(SimError::InvalidOutput {
                    backend: "fea",
                    detail: "csr row out of bounds".to_owned(),
                });
            };
            if start >= end {
                continue;
            }
            let Some(&xr) = x.get(ri) else { continue };
            let (head, tail) = y.split_at_mut(ri + 1);
            let Some(yr) = head.last_mut() else { continue };
            if let Some(&diag) = self.blocks.get(start) {
                *yr = add3(*yr, mul3(diag, xr));
            }
            let (Some(cols), Some(blks)) =
                (self.col_idx.get((start + 1)..end), self.blocks.get((start + 1)..end))
            else {
                continue;
            };
            for (&cj, &blk) in cols.iter().zip(blks.iter()) {
                if let Some(&xc) = x.get(cj) {
                    *yr = add3(*yr, mul3(blk, xc));
                }
                if let Some(off) = cj.checked_sub(ri + 1)
                    && let Some(yc) = tail.get_mut(off)
                {
                    *yc = add3(*yc, mul3_t(blk, xr));
                }
            }
        }
        Ok(())
    }

    fn ssor_apply(
        &self,
        scale: &[Block3],
        r: &[[f64; 3]],
        z: &mut [[f64; 3]],
        t: &mut [[f64; 3]],
    ) {
        let n = r.len();
        t.copy_from_slice(r);
        for ri in 0..n {
            let (Some(&start), Some(&end)) = (self.row_ptr.get(ri), self.row_ptr.get(ri + 1))
            else {
                continue;
            };
            let (Some(&si), Some(&ti)) = (scale.get(ri), t.get(ri)) else { continue };
            let zi = mul3(si, ti);
            if let Some(slot) = z.get_mut(ri) {
                *slot = zi;
            }
            if start >= end {
                continue;
            }
            let (Some(cols), Some(blks)) =
                (self.col_idx.get((start + 1)..end), self.blocks.get((start + 1)..end))
            else {
                continue;
            };
            for (&cj, &blk) in cols.iter().zip(blks.iter()) {
                if let Some(tj) = t.get_mut(cj) {
                    *tj = sub3(*tj, mul3_t(blk, zi));
                }
            }
        }
        for ri in (0..n).rev() {
            let (Some(&start), Some(&end)) = (self.row_ptr.get(ri), self.row_ptr.get(ri + 1))
            else {
                continue;
            };
            if start >= end {
                continue;
            }
            let (Some(cols), Some(blks)) =
                (self.col_idx.get((start + 1)..end), self.blocks.get((start + 1)..end))
            else {
                continue;
            };
            let mut acc = [0.0_f64; 3];
            for (&cj, &blk) in cols.iter().zip(blks.iter()) {
                if let Some(&zj) = z.get(cj) {
                    acc = add3(acc, mul3(blk, zj));
                }
            }
            if let (Some(&si), Some(slot)) = (scale.get(ri), z.get_mut(ri)) {
                *slot = sub3(*slot, mul3(si, acc));
            }
        }
    }
}

fn invert_spd_3x3(m: Block3) -> Result<Block3, SimError> {
    let [[a00, a01, a02], [a10, a11, a12], [a20, a21, a22]] = m;
    let c00 = a11 * a22 - a12 * a21;
    let c01 = -(a10 * a22 - a12 * a20);
    let c02 = a10 * a21 - a11 * a20;
    let det = a00 * c00 + a01 * c01 + a02 * c02;
    if !det.is_finite() || det <= 0.0 || a00 <= 0.0 || a11 <= 0.0 || a22 <= 0.0 {
        return Err(SimError::InvalidSpec {
            field: "fixed",
            detail: "non-positive stiffness diagonal or unconnected node".to_owned(),
        });
    }
    let inv = 1.0 / det;
    let c10 = -(a01 * a22 - a02 * a21);
    let c11 = a00 * a22 - a02 * a20;
    let c12 = -(a00 * a21 - a01 * a20);
    let c20 = a01 * a12 - a02 * a11;
    let c21 = -(a00 * a12 - a02 * a10);
    let c22 = a00 * a11 - a01 * a10;
    Ok([
        [c00 * inv, c10 * inv, c20 * inv],
        [c01 * inv, c11 * inv, c21 * inv],
        [c02 * inv, c12 * inv, c22 * inv],
    ])
}

pub(crate) fn solve_ssor_pcg(
    k: &BlockCsr,
    nodes: &[[f64; 3]],
    fixed: &[[bool; 3]],
    rhs: &[[f64; 3]],
    tol: f64,
    backend: &'static str,
) -> Result<Vec<[f64; 3]>, SimError> {
    let n = rhs.len();
    let scale = k.invert_scaled_diag(fixed, SSOR_OMEGA)?;
    let mut x = vec![[0.0_f64; 3]; n];
    let rhs_norm = dot_v3(rhs, rhs).sqrt();
    if rhs_norm == 0.0 {
        return Ok(x);
    }
    let coarse = if n >= COARSE_MIN_NODES { CoarseSpace::build(k, nodes, fixed) } else { None };
    let mut cbuf = vec![0.0_f64; coarse.as_ref().map_or(0, |c| c.size)];
    let mut r = rhs.to_vec();
    let mut z = vec![[0.0_f64; 3]; n];
    let mut scratch = vec![[0.0_f64; 3]; n];
    k.ssor_apply(&scale, &r, &mut z, &mut scratch);
    if let Some(c) = &coarse {
        c.add_correction(fixed, &r, &mut z, &mut cbuf);
    }
    let mut p = z.clone();
    let mut rz_old = dot_v3(&r, &z);
    if !rz_old.is_finite() || rz_old <= 0.0 {
        return Err(SimError::InvalidOutput {
            backend,
            detail: "non-positive initial PCG residual".to_owned(),
        });
    }
    let mut ap = vec![[0.0_f64; 3]; n];
    let target_sq = (tol * rhs_norm) * (tol * rhs_norm);
    let max_iter = n.saturating_mul(18).max(4000);
    for _ in 0..max_iter {
        k.mul_vec(&p, &mut ap)?;
        let pap = dot_v3(&p, &ap);
        if !pap.is_finite() || pap <= 0.0 {
            return Err(SimError::InvalidSpec {
                field: "fixed",
                detail: "stiffness matrix not positive definite (check constraints)".to_owned(),
            });
        }
        let alpha = rz_old / pap;
        for (xi, &pi) in x.iter_mut().zip(p.iter()) {
            *xi = [xi[0] + alpha * pi[0], xi[1] + alpha * pi[1], xi[2] + alpha * pi[2]];
        }
        for (ri, &api) in r.iter_mut().zip(ap.iter()) {
            *ri = [ri[0] - alpha * api[0], ri[1] - alpha * api[1], ri[2] - alpha * api[2]];
        }
        let r_norm_sq = dot_v3(&r, &r);
        if !r_norm_sq.is_finite() {
            return Err(SimError::InvalidOutput {
                backend,
                detail: "PCG residual became non-finite".to_owned(),
            });
        }
        if r_norm_sq <= target_sq {
            return Ok(x);
        }
        k.ssor_apply(&scale, &r, &mut z, &mut scratch);
        if let Some(c) = &coarse {
            c.add_correction(fixed, &r, &mut z, &mut cbuf);
        }
        let rz_new = dot_v3(&r, &z);
        if !rz_new.is_finite() || rz_old == 0.0 {
            return Err(SimError::InvalidOutput {
                backend,
                detail: "PCG breakdown".to_owned(),
            });
        }
        let beta = rz_new / rz_old;
        for (pi, &zi) in p.iter_mut().zip(z.iter()) {
            *pi = [zi[0] + beta * pi[0], zi[1] + beta * pi[1], zi[2] + beta * pi[2]];
        }
        rz_old = rz_new;
    }
    Err(SimError::InvalidOutput {
        backend,
        detail: format!("PCG did not converge within {max_iter} iterations"),
    })
}
