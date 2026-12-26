use std::f64::consts::PI;

use super::ParallelError;
use crate::body::kin::so3::{add3, cross3, dot3, norm3, scale3, sub3};

const DEG_TO_RAD: f64 = PI / 180.0;
const RAD_TO_DEG: f64 = 180.0 / PI;
const TWO_PI: f64 = 2.0 * PI;
const SINGULAR_TOL: f64 = 1e-12;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SingularityKind {
    None,
    Type1Serial,
    Type2Parallel,
    Mixed,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DeltaConfig {
    pub base_radius: f64,
    pub platform_radius: f64,
    pub bicep_len: f64,
    pub forearm_len: f64,
    pub arm_angles: [f64; 3],
    pub theta_min: f64,
    pub theta_max: f64,
    pub min_transmission_deg: f64,
}

impl DeltaConfig {
    #[must_use]
    pub fn symmetric(
        base_radius: f64,
        platform_radius: f64,
        bicep_len: f64,
        forearm_len: f64,
        theta_min: f64,
        theta_max: f64,
    ) -> Self {
        Self {
            base_radius,
            platform_radius,
            bicep_len,
            forearm_len,
            arm_angles: [-90.0 * DEG_TO_RAD, 30.0 * DEG_TO_RAD, 150.0 * DEG_TO_RAD],
            theta_min,
            theta_max,
            min_transmission_deg: 30.0,
        }
    }

    pub fn validate(&self) -> Result<DeltaCache, ParallelError> {
        let vals = [
            self.base_radius,
            self.platform_radius,
            self.bicep_len,
            self.forearm_len,
            self.theta_min,
            self.theta_max,
            self.min_transmission_deg,
            self.arm_angles[0],
            self.arm_angles[1],
            self.arm_angles[2],
        ];
        if !vals.iter().all(|v| v.is_finite()) {
            return Err(ParallelError::NonFiniteInput);
        }
        if self.base_radius <= 0.0 || self.platform_radius <= 0.0 {
            return Err(ParallelError::InvalidGeometry("radii must be positive"));
        }
        if self.bicep_len <= 0.0 || self.forearm_len <= 0.0 {
            return Err(ParallelError::InvalidGeometry("lengths must be positive"));
        }
        if self.theta_min >= self.theta_max {
            return Err(ParallelError::InvalidGeometry("theta_min >= theta_max"));
        }
        if self.min_transmission_deg < 0.0 || self.min_transmission_deg >= 90.0 {
            return Err(ParallelError::InvalidGeometry(
                "min_transmission_deg invalid",
            ));
        }
        let [a0, a1, a2] = self.arm_angles;
        Ok(DeltaCache {
            cfg: *self,
            rr: self.base_radius - self.platform_radius,
            l1_sq: self.bicep_len * self.bicep_len,
            l2_sq: self.forearm_len * self.forearm_len,
            two_l1: 2.0 * self.bicep_len,
            inv_l2: 1.0 / self.forearm_len,
            cos_phi: [a0.cos(), a1.cos(), a2.cos()],
            sin_phi: [a0.sin(), a1.sin(), a2.sin()],
            mu_min_rad: self.min_transmission_deg * DEG_TO_RAD,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DeltaCache {
    pub cfg: DeltaConfig,
    pub rr: f64,
    pub l1_sq: f64,
    pub l2_sq: f64,
    pub two_l1: f64,
    pub inv_l2: f64,
    pub cos_phi: [f64; 3],
    pub sin_phi: [f64; 3],
    pub mu_min_rad: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Delta3Result {
    pub pos: [f64; 3],
    pub theta: [f64; 3],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Delta4Config {
    pub base: DeltaConfig,
    pub yaw_min: f64,
    pub yaw_max: f64,
}

impl Delta4Config {
    pub fn validate(&self) -> Result<(), ParallelError> {
        let _ = self.base.validate()?;
        if !self.yaw_min.is_finite() || !self.yaw_max.is_finite() {
            return Err(ParallelError::NonFiniteInput);
        }
        if self.yaw_min >= self.yaw_max {
            return Err(ParallelError::InvalidGeometry("yaw_min >= yaw_max"));
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Delta4Pose {
    pub pos: [f64; 3],
    pub yaw: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Delta4Joints {
    pub theta: [f64; 3],
    pub yaw: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DeltaJacobian {
    pub j_x: [[f64; 3]; 3],
    pub j_q: [f64; 3],
    pub j_fwd: [[f64; 3]; 3],
    pub det_x: f64,
    pub det_q: f64,
    pub singular_values: [f64; 3],
    pub condition_number: f64,
    pub min_transmission_deg: f64,
    pub singularity: SingularityKind,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DeltaSweepSpec {
    pub x_min: f64,
    pub x_max: f64,
    pub y_min: f64,
    pub y_max: f64,
    pub z_min: f64,
    pub z_max: f64,
    pub nx: usize,
    pub ny: usize,
    pub nz: usize,
    pub max_cond: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WorkspacePoint {
    pub pos: [f64; 3],
    pub theta: [f64; 3],
    pub condition_number: f64,
    pub min_transmission_deg: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct WorkspaceEnvelope {
    pub total_samples: usize,
    pub reachable_samples: usize,
    pub type1_singular: usize,
    pub type2_singular: usize,
    pub mixed_singular: usize,
    pub bbox_min: [f64; 3],
    pub bbox_max: [f64; 3],
    pub max_condition_number: f64,
    pub mean_condition_number: f64,
    pub min_transmission_deg: f64,
    pub cloud: Vec<WorkspacePoint>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WorkspaceSummary {
    pub total_samples: usize,
    pub reachable_samples: usize,
    pub checksum_z: f64,
    pub min_transmission_cos_max: f64,
    pub max_condition_number: f64,
}

#[inline]
fn wrap_pi(mut a: f64) -> f64 {
    if a > PI {
        a -= TWO_PI;
    } else if a <= -PI {
        a += TWO_PI;
    }
    if a > PI {
        a -= TWO_PI;
    } else if a <= -PI {
        a += TWO_PI;
    }
    a
}

#[inline]
fn solve_arm_ik(
    x: f64,
    y: f64,
    z: f64,
    c: f64,
    s: f64,
    cache: &DeltaCache,
    leg: usize,
) -> Result<f64, ParallelError> {
    let u = x.mul_add(c, y * s) - cache.rr;
    let w = (-x).mul_add(s, y * c);
    let e = cache.two_l1 * z;
    let f = -cache.two_l1 * u;
    let g = cache.l1_sq + u.mul_add(u, w.mul_add(w, z * z)) - cache.l2_sq;
    let rho = e.mul_add(e, f * f).sqrt();
    if rho < 1e-12 || g.abs() > rho + 1e-9 {
        return Err(ParallelError::Unreachable);
    }
    let psi = f.atan2(e);
    let b = (-g / rho).clamp(-1.0, 1.0).asin();
    let ca = wrap_pi(b - psi);
    let cb = wrap_pi(PI - b - psi);
    let (lo, hi) = (cache.cfg.theta_min, cache.cfg.theta_max);
    let (in_a, in_b) = (ca >= lo && ca <= hi, cb >= lo && cb <= hi);
    match (in_a, in_b) {
        (true, true) => Ok(ca.min(cb)),
        (true, false) => Ok(ca),
        (false, true) => Ok(cb),
        (false, false) => Err(ParallelError::JointLimitExceeded { leg, angle: ca }),
    }
}

#[inline]
pub fn ik_delta3_cached(cache: &DeltaCache, pos: [f64; 3]) -> Result<[f64; 3], ParallelError> {
    let [x, y, z] = pos;
    let [c0, c1, c2] = cache.cos_phi;
    let [s0, s1, s2] = cache.sin_phi;
    Ok([
        solve_arm_ik(x, y, z, c0, s0, cache, 0)?,
        solve_arm_ik(x, y, z, c1, s1, cache, 1)?,
        solve_arm_ik(x, y, z, c2, s2, cache, 2)?,
    ])
}

pub fn ik_delta3(cfg: &DeltaConfig, pos: [f64; 3]) -> Result<[f64; 3], ParallelError> {
    if !pos.iter().all(|v| v.is_finite()) {
        return Err(ParallelError::NonFiniteInput);
    }
    ik_delta3_cached(&cfg.validate()?, pos)
}

#[inline]
fn virtual_center(cache: &DeltaCache, c: f64, s: f64, theta: f64) -> [f64; 3] {
    let (st, ct) = theta.sin_cos();
    let rad = cache.cfg.bicep_len.mul_add(ct, cache.rr);
    [rad * c, rad * s, -cache.cfg.bicep_len * st]
}

#[inline]
pub fn fk_delta3_cached(cache: &DeltaCache, theta: [f64; 3]) -> Result<[f64; 3], ParallelError> {
    let [t0, t1, t2] = theta;
    let [c0, c1, c2] = cache.cos_phi;
    let [s0, s1, s2] = cache.sin_phi;
    let p1 = virtual_center(cache, c0, s0, t0);
    let u2 = sub3(virtual_center(cache, c1, s1, t1), p1);
    let u3 = sub3(virtual_center(cache, c2, s2, t2), p1);
    let d = cross3(u2, u3);
    let d2 = dot3(d, d);
    if !d2.is_finite() || d2 < 1e-18 {
        return Err(ParallelError::SingularJacobian { det: d2 });
    }
    let (g11, g12, g22) = (dot3(u2, u2), dot3(u2, u3), dot3(u3, u3));
    let (r1, r2, inv_d2) = (0.5 * g11, 0.5 * g22, 1.0 / d2);
    let lam1 = r1.mul_add(g22, -(r2 * g12)) * inv_d2;
    let lam2 = r2.mul_add(g11, -(r1 * g12)) * inv_d2;
    let q0 = add3(scale3(u2, lam1), scale3(u3, lam2));
    let rem = cache.l2_sq - dot3(q0, q0);
    if rem < -1e-9 {
        return Err(ParallelError::Unreachable);
    }
    let t = (rem.max(0.0) * inv_d2).sqrt();
    let sign = if d[2] > 0.0 { -t } else { t };
    Ok(add3(add3(p1, q0), scale3(d, sign)))
}

pub fn fk_delta3(cfg: &DeltaConfig, theta: [f64; 3]) -> Result<[f64; 3], ParallelError> {
    if !theta.iter().all(|v| v.is_finite()) {
        return Err(ParallelError::NonFiniteInput);
    }
    fk_delta3_cached(&cfg.validate()?, theta)
}

pub fn ik_delta4(cfg: &Delta4Config, pose: Delta4Pose) -> Result<Delta4Joints, ParallelError> {
    if !pose.yaw.is_finite() || !pose.pos.iter().all(|v| v.is_finite()) {
        return Err(ParallelError::NonFiniteInput);
    }
    cfg.validate()?;
    if pose.yaw < cfg.yaw_min || pose.yaw > cfg.yaw_max {
        return Err(ParallelError::JointLimitExceeded {
            leg: 3,
            angle: pose.yaw,
        });
    }
    Ok(Delta4Joints {
        theta: ik_delta3(&cfg.base, pose.pos)?,
        yaw: pose.yaw,
    })
}

pub fn fk_delta4(cfg: &Delta4Config, joints: Delta4Joints) -> Result<Delta4Pose, ParallelError> {
    if !joints.yaw.is_finite() || !joints.theta.iter().all(|v| v.is_finite()) {
        return Err(ParallelError::NonFiniteInput);
    }
    cfg.validate()?;
    if joints.yaw < cfg.yaw_min || joints.yaw > cfg.yaw_max {
        return Err(ParallelError::JointLimitExceeded {
            leg: 3,
            angle: joints.yaw,
        });
    }
    Ok(Delta4Pose {
        pos: fk_delta3(&cfg.base, joints.theta)?,
        yaw: joints.yaw,
    })
}

#[inline]
fn det3(m: [[f64; 3]; 3]) -> f64 {
    let [r0, r1, r2] = m;
    r0[0] * r1[1].mul_add(r2[2], -(r1[2] * r2[1])) - r0[1] * r1[0].mul_add(r2[2], -(r1[2] * r2[0]))
        + r0[2] * r1[0].mul_add(r2[1], -(r1[1] * r2[0]))
}

#[inline]
fn j_fwd_3x3(j_x: [[f64; 3]; 3], j_q: [f64; 3], det_x: f64) -> [[f64; 3]; 3] {
    let [r0, r1, r2] = j_x;
    let inv = 1.0 / det_x;
    let (b0, b1, b2) = (j_q[0] * inv, j_q[1] * inv, j_q[2] * inv);
    [
        [
            r1[1].mul_add(r2[2], -(r1[2] * r2[1])) * b0,
            r0[2].mul_add(r2[1], -(r0[1] * r2[2])) * b1,
            r0[1].mul_add(r1[2], -(r0[2] * r1[1])) * b2,
        ],
        [
            r1[2].mul_add(r2[0], -(r1[0] * r2[2])) * b0,
            r0[0].mul_add(r2[2], -(r0[2] * r2[0])) * b1,
            r0[2].mul_add(r1[0], -(r0[0] * r1[2])) * b2,
        ],
        [
            r1[0].mul_add(r2[1], -(r1[1] * r2[0])) * b0,
            r0[1].mul_add(r2[0], -(r0[0] * r2[1])) * b1,
            r0[0].mul_add(r1[1], -(r0[1] * r1[0])) * b2,
        ],
    ]
}

#[inline]
fn jacobi_pair(cp: [f64; 3], cq: [f64; 3]) -> Option<([f64; 3], [f64; 3])> {
    let (app, aqq, apq) = (dot3(cp, cp), dot3(cq, cq), dot3(cp, cq));
    if apq.abs() <= 1e-15 * (app * aqq).sqrt() {
        return None;
    }
    let tau = (aqq - app) / (2.0 * apq);
    let h = tau.mul_add(tau, 1.0).sqrt();
    let t = if tau >= 0.0 {
        1.0 / (tau + h)
    } else {
        -1.0 / (-tau + h)
    };
    let c = 1.0 / t.mul_add(t, 1.0).sqrt();
    let s = t * c;
    let np = [
        c.mul_add(cp[0], -(s * cq[0])),
        c.mul_add(cp[1], -(s * cq[1])),
        c.mul_add(cp[2], -(s * cq[2])),
    ];
    let nq = [
        s.mul_add(cp[0], c * cq[0]),
        s.mul_add(cp[1], c * cq[1]),
        s.mul_add(cp[2], c * cq[2]),
    ];
    Some((np, nq))
}

#[must_use]
pub fn svd_3x3_singular_values(m: [[f64; 3]; 3]) -> [f64; 3] {
    let (mut c0, mut c1, mut c2) = (
        [m[0][0], m[1][0], m[2][0]],
        [m[0][1], m[1][1], m[2][1]],
        [m[0][2], m[1][2], m[2][2]],
    );
    for _ in 0..12 {
        let mut moved = false;
        if let Some((a, b)) = jacobi_pair(c0, c1) {
            (c0, c1, moved) = (a, b, true);
        }
        if let Some((a, b)) = jacobi_pair(c0, c2) {
            (c0, c2, moved) = (a, b, true);
        }
        if let Some((a, b)) = jacobi_pair(c1, c2) {
            (c1, c2, moved) = (a, b, true);
        }
        if !moved {
            break;
        }
    }
    let mut s = [norm3(c0), norm3(c1), norm3(c2)];
    if s[0] < s[1] {
        s.swap(0, 1);
    }
    if s[1] < s[2] {
        s.swap(1, 2);
    }
    if s[0] < s[1] {
        s.swap(0, 1);
    }
    s
}

#[inline]
fn delta_arm_row(
    px: f64,
    py: f64,
    pz: f64,
    c: f64,
    s: f64,
    th: f64,
    cache: &DeltaCache,
) -> ([f64; 3], f64, f64) {
    let l1 = cache.cfg.bicep_len;
    let (st, ct) = th.sin_cos();
    let rad = l1.mul_add(ct, cache.rr);
    let lx = rad.mul_add(c, -px);
    let ly = rad.mul_add(s, -py);
    let lz = (-l1).mul_add(st, -pz);
    let bd = l1 * lx.mul_add(-st * c, ly.mul_add(-st * s, -(lz * ct)));
    let cos_val = (lx.mul_add(ct * c, ly.mul_add(ct * s, -(lz * st))) * cache.inv_l2).abs();
    ([lx, ly, lz], bd, cos_val)
}

#[inline]
fn classify_singularity(det_x: f64, det_q: f64) -> SingularityKind {
    match (det_q.abs() <= SINGULAR_TOL, det_x.abs() <= SINGULAR_TOL) {
        (true, true) => SingularityKind::Mixed,
        (true, false) => SingularityKind::Type1Serial,
        (false, true) => SingularityKind::Type2Parallel,
        (false, false) => SingularityKind::None,
    }
}

pub fn analyze_delta_jacobian(cache: &DeltaCache, pos: [f64; 3], theta: [f64; 3]) -> DeltaJacobian {
    let ([px, py, pz], [c0, c1, c2], [s0, s1, s2], [t0, t1, t2]) =
        (pos, cache.cos_phi, cache.sin_phi, theta);
    let (r0, b0, m0) = delta_arm_row(px, py, pz, c0, s0, t0, cache);
    let (r1, b1, m1) = delta_arm_row(px, py, pz, c1, s1, t1, cache);
    let (r2, b2, m2) = delta_arm_row(px, py, pz, c2, s2, t2, cache);
    let (j_x, j_q) = ([r0, r1, r2], [b0, b1, b2]);
    let det_x = det3(j_x);
    let det_q = b0 * b1 * b2;
    let singularity = classify_singularity(det_x, det_q);
    let min_transmission_deg = m0.max(m1).max(m2).clamp(0.0, 1.0).acos() * RAD_TO_DEG;
    if det_x.abs() <= SINGULAR_TOL {
        return DeltaJacobian {
            j_x,
            j_q,
            j_fwd: [[f64::NAN; 3]; 3],
            det_x,
            det_q,
            singular_values: [0.0; 3],
            condition_number: f64::INFINITY,
            min_transmission_deg,
            singularity,
        };
    }
    let j_fwd = j_fwd_3x3(j_x, j_q, det_x);
    let sv = svd_3x3_singular_values(j_fwd);
    let condition_number = if sv[2] > 1e-15 {
        sv[0] / sv[2]
    } else {
        f64::INFINITY
    };
    DeltaJacobian {
        j_x,
        j_q,
        j_fwd,
        det_x,
        det_q,
        singular_values: sv,
        condition_number,
        min_transmission_deg,
        singularity,
    }
}

fn grid_coord(lo: f64, hi: f64, n: usize, idx: usize) -> f64 {
    if n <= 1 {
        return 0.5 * (lo + hi);
    }
    lo + (hi - lo)
        * (u32::try_from(idx).map_or(0.0, f64::from) / u32::try_from(n - 1).map_or(1.0, f64::from))
}

fn validate_sweep(spec: &DeltaSweepSpec) -> Result<(), ParallelError> {
    let vals = [
        spec.x_min,
        spec.x_max,
        spec.y_min,
        spec.y_max,
        spec.z_min,
        spec.z_max,
        spec.max_cond,
    ];
    if !vals.iter().all(|v| v.is_finite()) {
        return Err(ParallelError::NonFiniteInput);
    }
    if spec.nx == 0 || spec.ny == 0 || spec.nz == 0 {
        return Err(ParallelError::InvalidGeometry(
            "grid dimensions must be >= 1",
        ));
    }
    if spec.x_min > spec.x_max || spec.y_min > spec.y_max || spec.z_min > spec.z_max {
        return Err(ParallelError::InvalidGeometry("sweep bounds min > max"));
    }
    Ok(())
}

#[inline]
fn eval_voxel_fast(
    cache: &DeltaCache,
    p: [f64; 3],
    cos_mu_max: f64,
    max_cond: f64,
) -> Option<(f64, f64)> {
    let [x, y, z] = p;
    let ([c0, c1, c2], [s0, s1, s2]) = (cache.cos_phi, cache.sin_phi);
    let t0 = solve_arm_ik(x, y, z, c0, s0, cache, 0).ok()?;
    let (r0, b0, m0) = delta_arm_row(x, y, z, c0, s0, t0, cache);
    if m0 > cos_mu_max {
        return None;
    }
    let t1 = solve_arm_ik(x, y, z, c1, s1, cache, 1).ok()?;
    let (r1, b1, m1) = delta_arm_row(x, y, z, c1, s1, t1, cache);
    if m1 > cos_mu_max {
        return None;
    }
    let t2 = solve_arm_ik(x, y, z, c2, s2, cache, 2).ok()?;
    let (r2, b2, m2) = delta_arm_row(x, y, z, c2, s2, t2, cache);
    if m2 > cos_mu_max {
        return None;
    }
    let (det_x, det_q) = (det3([r0, r1, r2]), b0 * b1 * b2);
    if det_x.abs() <= SINGULAR_TOL || det_q.abs() <= SINGULAR_TOL {
        return None;
    }
    let sv = svd_3x3_singular_values(j_fwd_3x3([r0, r1, r2], [b0, b1, b2], det_x));
    if sv[2] <= 1e-15 {
        return None;
    }
    let cond = sv[0] / sv[2];
    (cond <= max_cond).then(|| (m0.max(m1).max(m2), cond))
}

pub fn sweep_delta_kernel(
    cache: &DeltaCache,
    spec: &DeltaSweepSpec,
) -> Result<WorkspaceSummary, ParallelError> {
    validate_sweep(spec)?;
    let cos_mu_max = cache.mu_min_rad.cos();
    let total_samples = spec.nx.saturating_mul(spec.ny).saturating_mul(spec.nz);
    let (mut reachable_samples, mut checksum_z, mut max_cos, mut max_cond) =
        (0_usize, 0.0, 0.0_f64, 0.0_f64);
    for iz in 0..spec.nz {
        let z = grid_coord(spec.z_min, spec.z_max, spec.nz, iz);
        for iy in 0..spec.ny {
            let y = grid_coord(spec.y_min, spec.y_max, spec.ny, iy);
            for ix in 0..spec.nx {
                let x = grid_coord(spec.x_min, spec.x_max, spec.nx, ix);
                let Some((mc, cond)) = eval_voxel_fast(cache, [x, y, z], cos_mu_max, spec.max_cond)
                else {
                    continue;
                };
                reachable_samples += 1;
                checksum_z += z;
                max_cos = max_cos.max(mc);
                max_cond = max_cond.max(cond);
            }
        }
    }
    Ok(WorkspaceSummary {
        total_samples,
        reachable_samples,
        checksum_z,
        min_transmission_cos_max: max_cos,
        max_condition_number: max_cond,
    })
}

pub fn sweep_delta_workspace(
    cache: &DeltaCache,
    spec: &DeltaSweepSpec,
) -> Result<WorkspaceEnvelope, ParallelError> {
    validate_sweep(spec)?;
    let total_samples = spec.nx.saturating_mul(spec.ny).saturating_mul(spec.nz);
    let mut cloud = Vec::new();
    let (mut bbox_min, mut bbox_max) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    let (mut type1_singular, mut type2_singular, mut mixed_singular) = (0_usize, 0_usize, 0_usize);
    let (mut max_condition_number, mut sum_cond, mut min_transmission_deg) =
        (0.0_f64, 0.0_f64, 90.0_f64);
    for iz in 0..spec.nz {
        let z = grid_coord(spec.z_min, spec.z_max, spec.nz, iz);
        for iy in 0..spec.ny {
            let y = grid_coord(spec.y_min, spec.y_max, spec.ny, iy);
            for ix in 0..spec.nx {
                let pos = [grid_coord(spec.x_min, spec.x_max, spec.nx, ix), y, z];
                let Ok(theta) = ik_delta3_cached(cache, pos) else {
                    continue;
                };
                let jac = analyze_delta_jacobian(cache, pos, theta);
                match jac.singularity {
                    SingularityKind::Type1Serial => {
                        type1_singular += 1;
                        continue;
                    }
                    SingularityKind::Type2Parallel => {
                        type2_singular += 1;
                        continue;
                    }
                    SingularityKind::Mixed => {
                        mixed_singular += 1;
                        continue;
                    }
                    SingularityKind::None => {}
                }
                if jac.min_transmission_deg < cache.cfg.min_transmission_deg
                    || jac.condition_number > spec.max_cond
                {
                    continue;
                }
                for ((lo, hi), p) in bbox_min.iter_mut().zip(bbox_max.iter_mut()).zip(pos) {
                    *lo = lo.min(p);
                    *hi = hi.max(p);
                }
                max_condition_number = max_condition_number.max(jac.condition_number);
                min_transmission_deg = min_transmission_deg.min(jac.min_transmission_deg);
                sum_cond += jac.condition_number;
                cloud.push(WorkspacePoint {
                    pos,
                    theta,
                    condition_number: jac.condition_number,
                    min_transmission_deg: jac.min_transmission_deg,
                });
            }
        }
    }
    let reachable_samples = cloud.len();
    let mean_condition_number = if reachable_samples > 0 {
        sum_cond / u32::try_from(reachable_samples).map_or(1.0, f64::from)
    } else {
        0.0
    };
    Ok(WorkspaceEnvelope {
        total_samples,
        reachable_samples,
        type1_singular,
        type2_singular,
        mixed_singular,
        bbox_min,
        bbox_max,
        max_condition_number,
        mean_condition_number,
        min_transmission_deg,
        cloud,
    })
}
