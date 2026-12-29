use std::collections::BTreeMap;

use crate::calculix::von_mises_stress;
use crate::error::SimError;

pub(crate) struct CsrMatrix {
    row_ptr: Vec<usize>,
    col_idx: Vec<usize>,
    values: Vec<f64>,
    diag: Vec<f64>,
}

impl CsrMatrix {
    pub(crate) fn from_rows(rows: Vec<BTreeMap<usize, f64>>) -> Self {
        let n = rows.len();
        let mut row_ptr = Vec::with_capacity(n + 1);
        row_ptr.push(0);
        let mut col_idx = Vec::new();
        let mut values = Vec::new();
        let mut diag = vec![0.0_f64; n];
        for (ri, row) in rows.into_iter().enumerate() {
            for (ci, val) in row {
                if ri == ci
                    && let Some(d) = diag.get_mut(ri)
                {
                    *d = val;
                }
                col_idx.push(ci);
                values.push(val);
            }
            row_ptr.push(col_idx.len());
        }
        Self {
            row_ptr,
            col_idx,
            values,
            diag,
        }
    }

    fn mul_vec(&self, x: &[f64], y: &mut [f64]) -> Result<(), SimError> {
        let bounds = || SimError::InvalidOutput {
            backend: "c3d10",
            detail: "csr index out of bounds".to_owned(),
        };
        for (ri, dst) in y.iter_mut().enumerate() {
            let start = *self.row_ptr.get(ri).ok_or_else(bounds)?;
            let end = *self.row_ptr.get(ri + 1).ok_or_else(bounds)?;
            let cols = self.col_idx.get(start..end).ok_or_else(bounds)?;
            let vals = self.values.get(start..end).ok_or_else(bounds)?;
            let mut sum = 0.0_f64;
            for (&ci, &val) in cols.iter().zip(vals.iter()) {
                sum += val * *x.get(ci).ok_or_else(bounds)?;
            }
            *dst = sum;
        }
        Ok(())
    }
}

pub(crate) fn add_entry(
    rows: &mut [BTreeMap<usize, f64>],
    fixed_mask: &[bool],
    ri: usize,
    cj: usize,
    val: f64,
) -> Result<(), SimError> {
    if fixed_mask.get(ri).copied().unwrap_or(true) || fixed_mask.get(cj).copied().unwrap_or(true) {
        return Ok(());
    }
    let row = rows.get_mut(ri).ok_or_else(|| SimError::InvalidOutput {
        backend: "c3d10",
        detail: "row index out of bounds".to_owned(),
    })?;
    *row.entry(cj).or_insert(0.0) += val;
    Ok(())
}

fn dot_slice(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b.iter()).map(|(x, y)| x * y).sum()
}

pub(crate) fn solve_pcg(k: &CsrMatrix, rhs: &[f64], tol: f64) -> Result<Vec<f64>, SimError> {
    let n = rhs.len();
    let mut inv_diag = Vec::with_capacity(n);
    for &d in &k.diag {
        if !d.is_finite() || d <= 0.0 {
            return Err(SimError::InvalidSpec {
                field: "fixed",
                detail: "non-positive stiffness diagonal or unconnected node".to_owned(),
            });
        }
        inv_diag.push(1.0 / d);
    }
    let mut x = vec![0.0_f64; n];
    let rhs_norm = dot_slice(rhs, rhs).sqrt();
    if rhs_norm == 0.0 {
        return Ok(x);
    }
    let mut r = rhs.to_vec();
    let mut z: Vec<f64> = r.iter().zip(inv_diag.iter()).map(|(a, b)| a * b).collect();
    let mut p = z.clone();
    let mut rz_old = dot_slice(&r, &z);
    if !rz_old.is_finite() {
        return Err(SimError::InvalidOutput {
            backend: "c3d10",
            detail: "non-finite initial PCG residual".to_owned(),
        });
    }
    let mut ap = vec![0.0_f64; n];
    let target = tol * rhs_norm;
    let max_iter = n.saturating_mul(20).max(4000);
    for _ in 0..max_iter {
        k.mul_vec(&p, &mut ap)?;
        let pap = dot_slice(&p, &ap);
        if !pap.is_finite() || pap <= 0.0 {
            return Err(SimError::InvalidSpec {
                field: "fixed",
                detail: "stiffness matrix not positive definite (check constraints)".to_owned(),
            });
        }
        let alpha = rz_old / pap;
        for (xi, &pi) in x.iter_mut().zip(p.iter()) {
            *xi += alpha * pi;
        }
        for (ri, &api) in r.iter_mut().zip(ap.iter()) {
            *ri -= alpha * api;
        }
        let r_norm = dot_slice(&r, &r).sqrt();
        if !r_norm.is_finite() {
            return Err(SimError::InvalidOutput {
                backend: "c3d10",
                detail: "PCG residual became non-finite".to_owned(),
            });
        }
        if r_norm <= target {
            return Ok(x);
        }
        for ((zi, &ri), &iv) in z.iter_mut().zip(r.iter()).zip(inv_diag.iter()) {
            *zi = ri * iv;
        }
        let rz_new = dot_slice(&r, &z);
        if !rz_new.is_finite() || rz_old == 0.0 {
            return Err(SimError::InvalidOutput {
                backend: "c3d10",
                detail: "PCG breakdown".to_owned(),
            });
        }
        let beta = rz_new / rz_old;
        for (pi, &zi) in p.iter_mut().zip(z.iter()) {
            *pi = zi + beta * *pi;
        }
        rz_old = rz_new;
    }
    Err(SimError::InvalidOutput {
        backend: "c3d10",
        detail: format!("PCG did not converge within {max_iter} iterations"),
    })
}

const GAUSS_ALPHA: f64 = 0.585_410_196_624_968_5;
const GAUSS_BETA: f64 = 0.138_196_601_125_010_5;
const GAUSS_WEIGHT: f64 = 1.0 / 24.0;

pub(crate) const GAUSS_POINTS: [[f64; 3]; 4] = [
    [GAUSS_BETA, GAUSS_BETA, GAUSS_BETA],
    [GAUSS_ALPHA, GAUSS_BETA, GAUSS_BETA],
    [GAUSS_BETA, GAUSS_ALPHA, GAUSS_BETA],
    [GAUSS_BETA, GAUSS_BETA, GAUSS_ALPHA],
];

pub(crate) const CENTROID_POINT: [f64; 3] = [0.25, 0.25, 0.25];

pub(crate) const EDGE_PAIRS: [(usize, usize); 6] = [
    (0, 1),
    (1, 2),
    (2, 0),
    (0, 3),
    (1, 3),
    (2, 3),
];

#[derive(Clone, Copy)]
pub(crate) struct LameParams {
    c11: f64,
    lambda: f64,
    mu: f64,
}

impl LameParams {
    pub(crate) fn new(youngs: f64, nu: f64) -> Self {
        let lambda = youngs * nu / ((1.0 + nu) * (1.0 - 2.0 * nu));
        let mu = youngs / (2.0 * (1.0 + nu));
        Self {
            c11: lambda + 2.0 * mu,
            lambda,
            mu,
        }
    }

    pub(crate) fn stress(self, strain: [f64; 6]) -> [f64; 6] {
        let [exx, eyy, ezz, gxy, gyz, gxz] = strain;
        let trace = self.lambda * (exx + eyy + ezz);
        [
            trace + 2.0 * self.mu * exx,
            trace + 2.0 * self.mu * eyy,
            trace + 2.0 * self.mu * ezz,
            self.mu * gxy,
            self.mu * gyz,
            self.mu * gxz,
        ]
    }

    pub(crate) fn stiffness_block_3x3(self, gi: [f64; 3], gj: [f64; 3]) -> [[f64; 3]; 3] {
        let [ax, ay, az] = gi;
        let [bx, by, bz] = gj;
        [
            [
                ax * self.c11 * bx + ay * self.mu * by + az * self.mu * bz,
                ax * self.lambda * by + ay * self.mu * bx,
                ax * self.lambda * bz + az * self.mu * bx,
            ],
            [
                ay * self.lambda * bx + ax * self.mu * by,
                ay * self.c11 * by + ax * self.mu * bx + az * self.mu * bz,
                ay * self.lambda * bz + az * self.mu * by,
            ],
            [
                az * self.lambda * bx + ax * self.mu * bz,
                az * self.lambda * by + ay * self.mu * bz,
                az * self.c11 * bz + ay * self.mu * by + ax * self.mu * bx,
            ],
        ]
    }
}

pub(crate) fn shape_derivs_ref(pt: [f64; 3]) -> [[f64; 3]; 10] {
    let [l1, l2, l3] = pt;
    let l0 = 1.0 - l1 - l2 - l3;
    let d0 = -(4.0 * l0 - 1.0);
    [
        [d0, d0, d0],
        [4.0 * l1 - 1.0, 0.0, 0.0],
        [0.0, 4.0 * l2 - 1.0, 0.0],
        [0.0, 0.0, 4.0 * l3 - 1.0],
        [4.0 * (l0 - l1), -4.0 * l1, -4.0 * l1],
        [4.0 * l2, 4.0 * l1, 0.0],
        [-4.0 * l2, 4.0 * (l0 - l2), -4.0 * l2],
        [-4.0 * l3, -4.0 * l3, 4.0 * (l0 - l3)],
        [4.0 * l3, 0.0, 4.0 * l1],
        [0.0, 4.0 * l3, 4.0 * l2],
    ]
}

fn invert_3x3(m: [[f64; 3]; 3]) -> Result<(f64, [[f64; 3]; 3]), SimError> {
    let [[a00, a01, a02], [a10, a11, a12], [a20, a21, a22]] = m;
    let c00 = a11 * a22 - a12 * a21;
    let c01 = -(a10 * a22 - a12 * a20);
    let c02 = a10 * a21 - a11 * a20;
    let det = a00 * c00 + a01 * c01 + a02 * c02;
    if !det.is_finite() || det <= 0.0 {
        return Err(SimError::InvalidSpec {
            field: "mesh.tets",
            detail: format!("degenerate or inverted c3d10 tetrahedron (det={det})"),
        });
    }
    let inv = 1.0 / det;
    let c10 = -(a01 * a22 - a02 * a21);
    let c11 = a00 * a22 - a02 * a20;
    let c12 = -(a00 * a21 - a01 * a20);
    let c20 = a01 * a12 - a02 * a11;
    let c21 = -(a00 * a12 - a02 * a10);
    let c22 = a00 * a11 - a01 * a10;
    Ok((
        det,
        [
            [c00 * inv, c01 * inv, c02 * inv],
            [c10 * inv, c11 * inv, c12 * inv],
            [c20 * inv, c21 * inv, c22 * inv],
        ],
    ))
}

fn mat_vec_3(m: [[f64; 3]; 3], v: [f64; 3]) -> [f64; 3] {
    let [[m00, m01, m02], [m10, m11, m12], [m20, m21, m22]] = m;
    let [v0, v1, v2] = v;
    [
        m00 * v0 + m01 * v1 + m02 * v2,
        m10 * v0 + m11 * v1 + m12 * v2,
        m20 * v0 + m21 * v1 + m22 * v2,
    ]
}

pub(crate) fn elem_grads_at(
    coords: &[[f64; 3]; 10],
    pt: [f64; 3],
) -> Result<(f64, [[f64; 3]; 10]), SimError> {
    let dref = shape_derivs_ref(pt);
    let mut j00 = 0.0_f64;
    let mut j01 = 0.0_f64;
    let mut j02 = 0.0_f64;
    let mut j10 = 0.0_f64;
    let mut j11 = 0.0_f64;
    let mut j12 = 0.0_f64;
    let mut j20 = 0.0_f64;
    let mut j21 = 0.0_f64;
    let mut j22 = 0.0_f64;
    for (&[x, y, z], &[dxi, deta, dzeta]) in coords.iter().zip(dref.iter()) {
        j00 += x * dxi;
        j01 += x * deta;
        j02 += x * dzeta;
        j10 += y * dxi;
        j11 += y * deta;
        j12 += y * dzeta;
        j20 += z * dxi;
        j21 += z * deta;
        j22 += z * dzeta;
    }
    let (det, j_inv_t) = invert_3x3([[j00, j01, j02], [j10, j11, j12], [j20, j21, j22]])?;
    let mut grads = [[0.0_f64; 3]; 10];
    for (dst, &dr) in grads.iter_mut().zip(dref.iter()) {
        *dst = mat_vec_3(j_inv_t, dr);
    }
    Ok((det, grads))
}

pub(crate) fn elem_stiffness_blocks(
    coords: &[[f64; 3]; 10],
    lame: LameParams,
) -> Result<[[[[f64; 3]; 3]; 10]; 10], SimError> {
    let mut blocks = [[[[0.0_f64; 3]; 3]; 10]; 10];
    for &pt in &GAUSS_POINTS {
        let (det, grads) = elem_grads_at(coords, pt)?;
        let weight = GAUSS_WEIGHT * det;
        for (i, &gi) in grads.iter().enumerate() {
            if let Some(row) = blocks.get_mut(i) {
                for (j, (&gj, dst)) in grads.iter().zip(row.iter_mut()).enumerate() {
                    if j < i {
                        continue;
                    }
                    let blk = lame.stiffness_block_3x3(gi, gj);
                    for (dst_r, blk_r) in dst.iter_mut().zip(blk.iter()) {
                        for (d, &b) in dst_r.iter_mut().zip(blk_r.iter()) {
                            *d += weight * b;
                        }
                    }
                }
            }
        }
    }
    for i in 0..10 {
        for j in 0..i {
            if let Some(sym) = blocks.get(j).and_then(|r| r.get(i)).copied()
                && let Some(dst) = blocks.get_mut(i).and_then(|r| r.get_mut(j))
            {
                let [[a00, a01, a02], [a10, a11, a12], [a20, a21, a22]] = sym;
                *dst = [[a00, a10, a20], [a01, a11, a21], [a02, a12, a22]];
            }
        }
    }
    Ok(blocks)
}

pub(crate) fn von_mises_at(
    coords: &[[f64; 3]; 10],
    disps: &[[f64; 3]; 10],
    lame: LameParams,
    pt: [f64; 3],
) -> Result<f64, SimError> {
    let (_, grads) = elem_grads_at(coords, pt)?;
    let mut exx = 0.0_f64;
    let mut eyy = 0.0_f64;
    let mut ezz = 0.0_f64;
    let mut gxy = 0.0_f64;
    let mut gyz = 0.0_f64;
    let mut gxz = 0.0_f64;
    for (&[bx, by, bz], &[ux, uy, uz]) in grads.iter().zip(disps.iter()) {
        exx += bx * ux;
        eyy += by * uy;
        ezz += bz * uz;
        gxy += by * ux + bx * uy;
        gyz += bz * uy + by * uz;
        gxz += bz * ux + bx * uz;
    }
    let [sxx, syy, szz, sxy, syz, sxz] = lame.stress([exx, eyy, ezz, gxy, gyz, gxz]);
    Ok(von_mises_stress(sxx, syy, szz, sxy, syz, sxz))
}

pub(crate) fn signed_corner_volume(
    p0: [f64; 3],
    p1: [f64; 3],
    p2: [f64; 3],
    p3: [f64; 3],
) -> f64 {
    let [x0, y0, z0] = p0;
    let [x1, y1, z1] = p1;
    let [x2, y2, z2] = p2;
    let [x3, y3, z3] = p3;
    let (e1x, e1y, e1z) = (x1 - x0, y1 - y0, z1 - z0);
    let (e2x, e2y, e2z) = (x2 - x0, y2 - y0, z2 - z0);
    let (e3x, e3y, e3z) = (x3 - x0, y3 - y0, z3 - z0);
    let cx = e1y * e2z - e1z * e2y;
    let cy = e1z * e2x - e1x * e2z;
    let cz = e1x * e2y - e1y * e2x;
    (cx * e3x + cy * e3y + cz * e3z) / 6.0
}
