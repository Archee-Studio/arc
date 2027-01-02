use crate::calculix::block_solver::{Block3, BlockCsr, mul3, transpose3};
use crate::calculix::von_mises_stress;
use crate::error::SimError;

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
        Self { c11: lambda + 2.0 * mu, lambda, mu }
    }

    pub(crate) fn stress(self, [exx, eyy, ezz, gxy, gyz, gxz]: [f64; 6]) -> [f64; 6] {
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

    pub(crate) fn stiffness_block_3x3(self, [ax, ay, az]: [f64; 3], [bx, by, bz]: [f64; 3]) -> Block3 {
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

pub(crate) fn shape_derivs_ref([l1, l2, l3]: [f64; 3]) -> [[f64; 3]; 10] {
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

fn invert_3x3(m: Block3) -> Result<(f64, Block3), SimError> {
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

pub(crate) fn elem_grads_at(
    coords: &[[f64; 3]; 10],
    pt: [f64; 3],
) -> Result<(f64, [[f64; 3]; 10]), SimError> {
    let dref = shape_derivs_ref(pt);
    let (mut j00, mut j01, mut j02) = (0.0_f64, 0.0_f64, 0.0_f64);
    let (mut j10, mut j11, mut j12) = (0.0_f64, 0.0_f64, 0.0_f64);
    let (mut j20, mut j21, mut j22) = (0.0_f64, 0.0_f64, 0.0_f64);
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
        *dst = mul3(j_inv_t, dr);
    }
    Ok((det, grads))
}

pub(crate) fn assemble_tet10_upper(
    k: &mut BlockCsr,
    fixed: &[[bool; 3]],
    tet: [usize; 10],
    coords: &[[f64; 3]; 10],
    lame: LameParams,
) -> Result<(), SimError> {
    let mut upper = [[[0.0_f64; 3]; 3]; 55];
    for &pt in &GAUSS_POINTS {
        let (det, grads) = elem_grads_at(coords, pt)?;
        let weight = GAUSS_WEIGHT * det;
        let mut idx = 0_usize;
        for (i, &gi) in grads.iter().enumerate() {
            for &gj in grads.iter().skip(i) {
                let blk = lame.stiffness_block_3x3(gi, gj);
                if let Some(dst) = upper.get_mut(idx) {
                    for (dst_r, blk_r) in dst.iter_mut().zip(blk.iter()) {
                        for (d, &b) in dst_r.iter_mut().zip(blk_r.iter()) {
                            *d += weight * b;
                        }
                    }
                }
                idx += 1;
            }
        }
    }
    let mut idx = 0_usize;
    for (i, &ni) in tet.iter().enumerate() {
        for &nj in tet.iter().skip(i) {
            if let Some(&blk) = upper.get(idx) {
                k.add_block(fixed, ni, nj, blk);
            }
            idx += 1;
        }
    }
    Ok(())
}

pub(crate) fn elem_stiffness_blocks(
    coords: &[[f64; 3]; 10],
    lame: LameParams,
) -> Result<[[Block3; 10]; 10], SimError> {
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
                *dst = transpose3(sym);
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
    let (mut exx, mut eyy, mut ezz) = (0.0_f64, 0.0_f64, 0.0_f64);
    let (mut gxy, mut gyz, mut gxz) = (0.0_f64, 0.0_f64, 0.0_f64);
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
    [x0, y0, z0]: [f64; 3],
    [x1, y1, z1]: [f64; 3],
    [x2, y2, z2]: [f64; 3],
    [x3, y3, z3]: [f64; 3],
) -> f64 {
    let (e1x, e1y, e1z) = (x1 - x0, y1 - y0, z1 - z0);
    let (e2x, e2y, e2z) = (x2 - x0, y2 - y0, z2 - z0);
    let (e3x, e3y, e3z) = (x3 - x0, y3 - y0, z3 - z0);
    let cx = e1y * e2z - e1z * e2y;
    let cy = e1z * e2x - e1x * e2z;
    let cz = e1x * e2y - e1y * e2x;
    (cx * e3x + cy * e3y + cz * e3z) / 6.0
}
