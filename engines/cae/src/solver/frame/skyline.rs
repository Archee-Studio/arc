use crate::parts::{BeamTheory, ElementKind, SectionProperties};
use crate::solver::error::SolverError;

pub(super) fn dot3(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub(super) fn cross3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

pub(super) fn norm3(v: [f64; 3]) -> f64 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

pub(super) fn unit3(v: [f64; 3]) -> [f64; 3] {
    let len = norm3(v);
    if len <= 0.0 {
        [0.0, 0.0, 0.0]
    } else {
        [v[0] / len, v[1] / len, v[2] / len]
    }
}

pub(super) fn local_axes(axis: [f64; 3], normal: Option<[f64; 3]>) -> [[f64; 3]; 3] {
    let e = unit3(axis);
    let fallback = || {
        if e[2].abs() > 0.99 {
            [1.0, 0.0, 0.0]
        } else {
            [0.0, 0.0, 1.0]
        }
    };
    let pick = normal.unwrap_or_else(fallback);
    let proj = dot3(pick, e);
    let raw = [
        pick[0] - proj * e[0],
        pick[1] - proj * e[1],
        pick[2] - proj * e[2],
    ];
    let e1 = if norm3(raw) > 1e-12 {
        unit3(raw)
    } else {
        let fb = fallback();
        let fp = dot3(fb, e);
        unit3([fb[0] - fp * e[0], fb[1] - fp * e[1], fb[2] - fp * e[2]])
    };
    let e2 = cross3(e, e1);
    [e, e1, e2]
}

pub(super) fn rotation_12(axes: [[f64; 3]; 3]) -> [[f64; 12]; 12] {
    let mut t = [[0.0; 12]; 12];
    for (row, axis) in axes.iter().enumerate() {
        for block in [0usize, 3, 6, 9] {
            if let Some(target) = t.get_mut(block + row) {
                if let Some(c0) = target.get_mut(block) {
                    *c0 = axis[0];
                }
                if let Some(c1) = target.get_mut(block + 1) {
                    *c1 = axis[1];
                }
                if let Some(c2) = target.get_mut(block + 2) {
                    *c2 = axis[2];
                }
            }
        }
    }
    t
}

pub(super) fn local_stiffness_12(
    length: f64,
    kind: ElementKind,
    theory: BeamTheory,
    e_pa: f64,
    g_pa: f64,
    props: &SectionProperties,
) -> [[f64; 12]; 12] {
    let mut k = [[0.0; 12]; 12];
    let axial = e_pa * props.area_m2 / length;
    k[0][0] = axial;
    k[0][6] = -axial;
    k[6][0] = -axial;
    k[6][6] = axial;
    if kind == ElementKind::Truss {
        return k;
    }
    let torsion = g_pa * props.j_m4 / length;
    k[3][3] = torsion;
    k[3][9] = -torsion;
    k[9][3] = -torsion;
    k[9][9] = torsion;
    let l2 = length * length;
    let l3 = l2 * length;
    let eiz = e_pa * props.iz_m4;
    let phi_z = match theory {
        BeamTheory::EulerBernoulli => 0.0,
        BeamTheory::Timoshenko => 12.0 * eiz / (g_pa * props.shear_area_y_m2 * l2),
    };
    let dz = 1.0 + phi_z;
    let sz = 12.0 * eiz / (l3 * dz);
    let cz = 6.0 * eiz / (l2 * dz);
    let nz = (4.0 + phi_z) * eiz / (length * dz);
    let fz = (2.0 - phi_z) * eiz / (length * dz);
    k[1][1] = sz;
    k[1][5] = cz;
    k[1][7] = -sz;
    k[1][11] = cz;
    k[5][1] = cz;
    k[5][5] = nz;
    k[5][7] = -cz;
    k[5][11] = fz;
    k[7][1] = -sz;
    k[7][5] = -cz;
    k[7][7] = sz;
    k[7][11] = -cz;
    k[11][1] = cz;
    k[11][5] = fz;
    k[11][7] = -cz;
    k[11][11] = nz;

    let eiy = e_pa * props.iy_m4;
    let phi_y = match theory {
        BeamTheory::EulerBernoulli => 0.0,
        BeamTheory::Timoshenko => 12.0 * eiy / (g_pa * props.shear_area_z_m2 * l2),
    };
    let dy = 1.0 + phi_y;
    let sy = 12.0 * eiy / (l3 * dy);
    let cy = 6.0 * eiy / (l2 * dy);
    let ny = (4.0 + phi_y) * eiy / (length * dy);
    let fy = (2.0 - phi_y) * eiy / (length * dy);
    k[2][2] = sy;
    k[2][4] = -cy;
    k[2][8] = -sy;
    k[2][10] = -cy;
    k[4][2] = -cy;
    k[4][4] = ny;
    k[4][8] = cy;
    k[4][10] = fy;
    k[8][2] = -sy;
    k[8][4] = cy;
    k[8][8] = sy;
    k[8][10] = cy;
    k[10][2] = -cy;
    k[10][4] = fy;
    k[10][8] = cy;
    k[10][10] = ny;
    k
}

#[inline]
fn dot_slice(left: &[f64], right: &[f64]) -> f64 {
    let (mut s0, mut s1, mut s2, mut s3) = (0.0, 0.0, 0.0, 0.0);
    let (lc, l_rem) = left.as_chunks::<4>();
    let (rc, r_rem) = right.as_chunks::<4>();
    for ([a0, a1, a2, a3], [b0, b1, b2, b3]) in lc.iter().zip(rc.iter()) {
        s0 += a0 * b0;
        s1 += a1 * b1;
        s2 += a2 * b2;
        s3 += a3 * b3;
    }
    let rem: f64 = l_rem.iter().zip(r_rem.iter()).map(|(a, b)| a * b).sum();
    (s0 + s1) + (s2 + s3) + rem
}

#[inline]
fn dot_self(values: &[f64]) -> f64 {
    let (mut s0, mut s1, mut s2, mut s3) = (0.0, 0.0, 0.0, 0.0);
    let (chunks, rem_slice) = values.as_chunks::<4>();
    for [a0, a1, a2, a3] in chunks {
        s0 += a0 * a0;
        s1 += a1 * a1;
        s2 += a2 * a2;
        s3 += a3 * a3;
    }
    let rem: f64 = rem_slice.iter().map(|v| v * v).sum();
    (s0 + s1) + (s2 + s3) + rem
}

pub(super) fn mat_vec_12(mat: &[[f64; 12]; 12], vec: &[f64; 12]) -> [f64; 12] {
    let mut out = [0.0; 12];
    for (slot, row) in out.iter_mut().zip(mat) {
        *slot = dot_slice(row, vec);
    }
    out
}

#[inline]
fn rot3_congruence(r: [[f64; 3]; 3], b: [[f64; 3]; 3]) -> [[f64; 3]; 3] {
    let mut m = [[0.0; 3]; 3];
    for (m_row, bi) in m.iter_mut().zip(b) {
        m_row[0] = bi[0] * r[0][0] + bi[1] * r[1][0] + bi[2] * r[2][0];
        m_row[1] = bi[0] * r[0][1] + bi[1] * r[1][1] + bi[2] * r[2][1];
        m_row[2] = bi[0] * r[0][2] + bi[1] * r[1][2] + bi[2] * r[2][2];
    }
    let mut out = [[0.0; 3]; 3];
    for (i, o_row) in out.iter_mut().enumerate() {
        let r0 = r[0].get(i).copied().unwrap_or(0.0);
        let r1 = r[1].get(i).copied().unwrap_or(0.0);
        let r2 = r[2].get(i).copied().unwrap_or(0.0);
        o_row[0] = r0 * m[0][0] + r1 * m[1][0] + r2 * m[2][0];
        o_row[1] = r0 * m[0][1] + r1 * m[1][1] + r2 * m[2][1];
        o_row[2] = r0 * m[0][2] + r1 * m[1][2] + r2 * m[2][2];
    }
    out
}

fn block3_at(local: &[[f64; 12]; 12], ri: usize, rj: usize) -> [[f64; 3]; 3] {
    let mut block = [[0.0; 3]; 3];
    for (i, dst_row) in block.iter_mut().enumerate() {
        if let Some(src_row) = local.get(ri + i)
            && let Some(src_slice) = src_row.get(rj..rj + 3)
        {
            dst_row.copy_from_slice(src_slice);
        }
    }
    block
}

pub(super) fn congruence_12(t: &[[f64; 12]; 12], local: &[[f64; 12]; 12]) -> [[f64; 12]; 12] {
    let r = [
        [t[0][0], t[0][1], t[0][2]],
        [t[1][0], t[1][1], t[1][2]],
        [t[2][0], t[2][1], t[2][2]],
    ];
    let mut out = [[0.0; 12]; 12];
    for bi in 0..4usize {
        let ri = bi * 3;
        for bj in bi..4usize {
            let rj = bj * 3;
            let res = rot3_congruence(r, block3_at(local, ri, rj));
            for (i, row_res) in res.iter().enumerate() {
                if let Some(dst_row) = out.get_mut(ri + i)
                    && let Some(dst_slice) = dst_row.get_mut(rj..rj + 3)
                {
                    dst_slice.copy_from_slice(row_res);
                }
                if bj != bi {
                    for (j, &val) in row_res.iter().enumerate() {
                        if let Some(dst_row) = out.get_mut(rj + j)
                            && let Some(slot) = dst_row.get_mut(ri + i)
                        {
                            *slot = val;
                        }
                    }
                }
            }
        }
    }
    out
}

pub(super) struct Skyline {
    size: usize,
    first_col: Vec<usize>,
    row_offset: Vec<usize>,
    data: Vec<f64>,
}

impl Skyline {
    pub(super) fn from_profile(first_col: Vec<usize>) -> Self {
        let size = first_col.len();
        let mut row_offset = Vec::with_capacity(size + 1);
        let mut cursor = 0usize;
        for (row, &fc) in first_col.iter().enumerate() {
            row_offset.push(cursor);
            cursor = cursor
                .saturating_add(row.saturating_sub(fc))
                .saturating_add(1);
        }
        row_offset.push(cursor);
        Self {
            size,
            first_col,
            row_offset,
            data: vec![0.0; cursor],
        }
    }

    fn index(&self, row: usize, col: usize) -> Option<usize> {
        let fc = *self.first_col.get(row)?;
        if col < fc || col > row {
            return None;
        }
        let base = *self.row_offset.get(row)?;
        Some(base + (col - fc))
    }

    pub(super) fn add_lower(&mut self, row: usize, col: usize, value: f64) {
        if row < col {
            return;
        }
        if let Some(idx) = self.index(row, col)
            && let Some(slot) = self.data.get_mut(idx)
        {
            *slot += value;
        }
    }

    pub(super) fn factor_in_place(&mut self) -> Result<(), SolverError> {
        for row in 0..self.size {
            let fc_row = self.first_col.get(row).copied().unwrap_or(row);
            let rb = self.row_offset.get(row).copied().unwrap_or(0);
            let re = self.row_offset.get(row + 1).copied().unwrap_or(rb);
            let (prev, rest) = self.data.split_at_mut(rb);
            let Some(r_slice) = rest.get_mut(..re.saturating_sub(rb)) else {
                return Err(SolverError::UnstableStructure { dof: row });
            };
            for col in fc_row..row {
                let fc_col = self.first_col.get(col).copied().unwrap_or(col);
                let cb = self.row_offset.get(col).copied().unwrap_or(0);
                let ce = self.row_offset.get(col + 1).copied().unwrap_or(cb);
                let Some(c_slice) = prev.get(cb..ce) else {
                    return Err(SolverError::UnstableStructure { dof: col });
                };
                let start = fc_row.max(fc_col);
                let len = col.saturating_sub(start);
                let r_off = start.saturating_sub(fc_row);
                let c_off = start.saturating_sub(fc_col);
                let dot = dot_slice(
                    r_slice.get(r_off..r_off + len).unwrap_or(&[]),
                    c_slice.get(c_off..c_off + len).unwrap_or(&[]),
                );
                let pivot = c_slice.last().copied().unwrap_or(0.0);
                if !pivot.is_finite() || pivot.abs() <= f64::MIN_POSITIVE {
                    return Err(SolverError::UnstableStructure { dof: col });
                }
                if let Some(slot) = r_slice.get_mut(col.saturating_sub(fc_row)) {
                    *slot = (*slot - dot) / pivot;
                }
            }
            let head_len = row.saturating_sub(fc_row);
            let dot = dot_self(r_slice.get(..head_len).unwrap_or(&[]));
            let Some(diag) = r_slice.last_mut() else {
                return Err(SolverError::UnstableStructure { dof: row });
            };
            let rem = *diag - dot;
            if !rem.is_finite() || rem <= 0.0 {
                return Err(SolverError::UnstableStructure { dof: row });
            }
            *diag = rem.sqrt();
        }
        Ok(())
    }

    pub(super) fn solve_factored(&self, rhs: &[f64]) -> Result<Vec<f64>, SolverError> {
        if rhs.len() != self.size {
            return Err(SolverError::DimensionMismatch {
                expected: self.size,
                actual: rhs.len(),
            });
        }
        let mut solution = vec![0.0; self.size];
        for row in 0..self.size {
            let fc = self.first_col.get(row).copied().unwrap_or(row);
            let rb = self.row_offset.get(row).copied().unwrap_or(0);
            let re = self.row_offset.get(row + 1).copied().unwrap_or(rb);
            let r_slice = self.data.get(rb..re).unwrap_or(&[]);
            let Some((&pivot, head)) = r_slice.split_last() else {
                return Err(SolverError::UnstableStructure { dof: row });
            };
            if !pivot.is_finite() || pivot.abs() <= f64::MIN_POSITIVE {
                return Err(SolverError::UnstableStructure { dof: row });
            }
            let dot = dot_slice(head, solution.get(fc..row).unwrap_or(&[]));
            let r_val = rhs.get(row).copied().unwrap_or(0.0);
            if let Some(slot) = solution.get_mut(row) {
                *slot = (r_val - dot) / pivot;
            }
        }
        for row in (0..self.size).rev() {
            let fc = self.first_col.get(row).copied().unwrap_or(row);
            let rb = self.row_offset.get(row).copied().unwrap_or(0);
            let re = self.row_offset.get(row + 1).copied().unwrap_or(rb);
            let r_slice = self.data.get(rb..re).unwrap_or(&[]);
            let Some((&pivot, head)) = r_slice.split_last() else {
                return Err(SolverError::UnstableStructure { dof: row });
            };
            if !pivot.is_finite() || pivot.abs() <= f64::MIN_POSITIVE {
                return Err(SolverError::UnstableStructure { dof: row });
            }
            let value = solution.get(row).copied().unwrap_or(0.0) / pivot;
            if let Some(slot) = solution.get_mut(row) {
                *slot = value;
            }
            if let Some(dst) = solution.get_mut(fc..row) {
                for (s, &lk) in dst.iter_mut().zip(head.iter()) {
                    *s -= lk * value;
                }
            }
        }
        Ok(solution)
    }
}
