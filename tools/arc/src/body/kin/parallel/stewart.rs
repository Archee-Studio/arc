use std::f64::consts::PI;

use super::ParallelError;
use crate::body::kin::so3::{Mat3, Quat, Se3, add3, cross3, norm3, scale3, sub3};

const DEG_TO_RAD: f64 = PI / 180.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StewartConfig {
    pub base_anchors: [[f64; 3]; 6],
    pub platform_anchors: [[f64; 3]; 6],
    pub leg_min: f64,
    pub leg_max: f64,
}

impl StewartConfig {
    #[must_use]
    pub fn hexapod(
        base_radius: f64,
        platform_radius: f64,
        base_pair_deg: f64,
        platform_pair_deg: f64,
        leg_min: f64,
        leg_max: f64,
    ) -> Self {
        let mut base_anchors = [[0.0; 3]; 6];
        let mut platform_anchors = [[0.0; 3]; 6];
        let half_b = 0.5 * base_pair_deg * DEG_TO_RAD;
        let half_p = 0.5 * platform_pair_deg * DEG_TO_RAD;
        for (k, (ba, pa)) in base_anchors
            .iter_mut()
            .zip(platform_anchors.iter_mut())
            .enumerate()
        {
            let pair = f64::from(u32::try_from(k / 2).unwrap_or(0));
            let sign = if k % 2 == 0 { -1.0 } else { 1.0 };
            let ab = pair.mul_add(2.0 * PI / 3.0, sign * half_b);
            let ap = pair.mul_add(2.0 * PI / 3.0, PI / 3.0 - sign * half_p);
            let (sb, cb) = ab.sin_cos();
            let (sp, cp) = ap.sin_cos();
            *ba = [base_radius * cb, base_radius * sb, 0.0];
            *pa = [platform_radius * cp, platform_radius * sp, 0.0];
        }
        Self {
            base_anchors,
            platform_anchors,
            leg_min,
            leg_max,
        }
    }

    pub fn validate(&self) -> Result<(), ParallelError> {
        let finite_anchors = self
            .base_anchors
            .iter()
            .chain(self.platform_anchors.iter())
            .all(|p| p.iter().all(|v| v.is_finite()));
        if !finite_anchors || !self.leg_min.is_finite() || !self.leg_max.is_finite() {
            return Err(ParallelError::NonFiniteInput);
        }
        if self.leg_min <= 0.0 || self.leg_max <= self.leg_min {
            return Err(ParallelError::InvalidGeometry("invalid leg length range"));
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StewartJacobian {
    pub j_inv: [[f64; 6]; 6],
    pub det: f64,
    pub condition_number: f64,
}

fn check_pose_finite(pose: &Se3) -> Result<(), ParallelError> {
    let rot_ok = pose
        .rot
        .rows
        .iter()
        .all(|r| r.iter().all(|v| v.is_finite()));
    let pos_ok = pose.pos.iter().all(|v| v.is_finite());
    if rot_ok && pos_ok {
        Ok(())
    } else {
        Err(ParallelError::NonFiniteInput)
    }
}

pub fn ik_stewart(cfg: &StewartConfig, pose: &Se3) -> Result<[f64; 6], ParallelError> {
    cfg.validate()?;
    check_pose_finite(pose)?;
    let mut legs = [0.0; 6];
    let iter = legs
        .iter_mut()
        .zip(cfg.base_anchors.iter())
        .zip(cfg.platform_anchors.iter());
    for ((out, base), plat) in iter {
        let wp = pose.transform_point(*plat);
        let len = norm3(sub3(wp, *base));
        if !len.is_finite() || len < cfg.leg_min || len > cfg.leg_max {
            return Err(ParallelError::Unreachable);
        }
        *out = len;
    }
    Ok(legs)
}

fn build_stewart_j_and_err(
    cfg: &StewartConfig,
    pose: &Se3,
    target: &[f64; 6],
) -> Result<([[f64; 6]; 6], [f64; 6]), ParallelError> {
    let mut jac = [[0.0; 6]; 6];
    let mut err = [0.0; 6];
    let iter = jac
        .iter_mut()
        .zip(err.iter_mut())
        .zip(cfg.base_anchors.iter())
        .zip(cfg.platform_anchors.iter())
        .zip(target.iter());
    for ((((row, e), base), plat), tgt) in iter {
        let r = pose.rot.mul_vec(*plat);
        let s = sub3(add3(pose.pos, r), *base);
        let len = norm3(s);
        if !len.is_finite() || len < 1e-12 {
            return Err(ParallelError::SingularJacobian { det: len });
        }
        let u = scale3(s, 1.0 / len);
        let m = cross3(r, u);
        *row = [u[0], u[1], u[2], m[0], m[1], m[2]];
        *e = len - *tgt;
    }
    Ok((jac, err))
}

fn lu_solve_6x6(mut mat: [[f64; 6]; 6], mut rhs: [f64; 6]) -> Option<([f64; 6], f64)> {
    let mut det = 1.0_f64;
    for k in 0..6 {
        let mut piv_row = k;
        let mut piv_abs = mat.get(k).and_then(|r| r.get(k)).map_or(0.0, |v| v.abs());
        for i in (k + 1)..6 {
            let cand = mat.get(i).and_then(|r| r.get(k)).map_or(0.0, |v| v.abs());
            if cand > piv_abs {
                piv_abs = cand;
                piv_row = i;
            }
        }
        if !piv_abs.is_finite() || piv_abs < 1e-14 {
            return None;
        }
        if piv_row != k {
            mat.swap(k, piv_row);
            rhs.swap(k, piv_row);
            det = -det;
        }
        let piv = mat.get(k).and_then(|r| r.get(k)).copied()?;
        det *= piv;
        let row_k = mat.get(k).copied()?;
        let rhs_k = rhs.get(k).copied()?;
        for i in (k + 1)..6 {
            let factor = mat.get(i).and_then(|r| r.get(k)).copied()? / piv;
            if let Some(row_i) = mat.get_mut(i) {
                for (dst, src) in row_i.iter_mut().zip(row_k.iter()).skip(k) {
                    *dst = (-factor).mul_add(*src, *dst);
                }
            }
            if let Some(ri) = rhs.get_mut(i) {
                *ri = (-factor).mul_add(rhs_k, *ri);
            }
        }
    }
    let mut x = [0.0; 6];
    for i in (0..6).rev() {
        let row_i = mat.get(i)?;
        let mut sum = rhs.get(i).copied()?;
        for j in (i + 1)..6 {
            let aij = row_i.get(j).copied()?;
            let xj = x.get(j).copied()?;
            sum = (-aij).mul_add(xj, sum);
        }
        let diag = row_i.get(i).copied()?;
        if let Some(xi) = x.get_mut(i) {
            *xi = sum / diag;
        }
    }
    Some((x, det))
}

fn mat6_inf_norm(m: &[[f64; 6]; 6]) -> f64 {
    m.iter()
        .map(|row| row.iter().map(|v| v.abs()).sum::<f64>())
        .fold(0.0_f64, f64::max)
}

fn invert_6x6(m: &[[f64; 6]; 6]) -> Option<([[f64; 6]; 6], f64)> {
    let mut inv = [[0.0; 6]; 6];
    let mut det = 1.0_f64;
    for col in 0..6 {
        let mut e = [0.0; 6];
        if let Some(slot) = e.get_mut(col) {
            *slot = 1.0;
        }
        let (x, d) = lu_solve_6x6(*m, e)?;
        if col == 0 {
            det = d;
        }
        for (dst_row, val) in inv.iter_mut().zip(x.iter()) {
            if let Some(cell) = dst_row.get_mut(col) {
                *cell = *val;
            }
        }
    }
    Some((inv, det))
}

pub fn stewart_inverse_jacobian(
    cfg: &StewartConfig,
    pose: &Se3,
) -> Result<StewartJacobian, ParallelError> {
    cfg.validate()?;
    check_pose_finite(pose)?;
    let zeros = [0.0; 6];
    let (j_inv, _) = build_stewart_j_and_err(cfg, pose, &zeros)?;
    let Some((inv, det)) = invert_6x6(&j_inv) else {
        return Err(ParallelError::SingularJacobian { det: 0.0 });
    };
    let condition_number = mat6_inf_norm(&j_inv) * mat6_inf_norm(&inv);
    Ok(StewartJacobian {
        j_inv,
        det,
        condition_number,
    })
}

fn normal_step(jac: &[[f64; 6]; 6], err: &[f64; 6], lambda: f64) -> Option<[f64; 6]> {
    let mut jtj = [[0.0; 6]; 6];
    let mut rhs = [0.0; 6];
    for i in 0..6 {
        let mut g_i = 0.0_f64;
        for (row, e) in jac.iter().zip(err.iter()) {
            let ji = row.get(i).copied()?;
            g_i = ji.mul_add(*e, g_i);
        }
        if let Some(slot) = rhs.get_mut(i) {
            *slot = -g_i;
        }
        for j in 0..6 {
            let mut acc = if i == j { lambda } else { 0.0 };
            for row in jac {
                let ji = row.get(i).copied()?;
                let jj = row.get(j).copied()?;
                acc = ji.mul_add(jj, acc);
            }
            if let Some(cell) = jtj.get_mut(i).and_then(|r| r.get_mut(j)) {
                *cell = acc;
            }
        }
    }
    lu_solve_6x6(jtj, rhs).map(|(dx, _)| dx)
}

fn err_norm(err: &[f64; 6]) -> f64 {
    err.iter().map(|v| v * v).sum::<f64>().sqrt()
}

fn apply_se3_step(pose: &Se3, dx: &[f64; 6]) -> Se3 {
    let dp = [dx[0], dx[1], dx[2]];
    let w = [dx[3], dx[4], dx[5]];
    let angle = norm3(w);
    let rot = if angle > 1e-15 {
        let d_rot = Mat3::from_axis_angle(w, angle);
        Quat::from_mat3(&d_rot.mul(&pose.rot)).to_mat3()
    } else {
        pose.rot
    };
    Se3 {
        rot,
        pos: add3(pose.pos, dp),
    }
}

pub fn fk_stewart(
    cfg: &StewartConfig,
    target_legs: [f64; 6],
    initial_pose: &Se3,
    max_iters: usize,
    tol: f64,
) -> Result<Se3, ParallelError> {
    cfg.validate()?;
    check_pose_finite(initial_pose)?;
    if !target_legs.iter().all(|v| v.is_finite()) || !tol.is_finite() || tol <= 0.0 {
        return Err(ParallelError::NonFiniteInput);
    }
    if target_legs
        .iter()
        .any(|&l| l < cfg.leg_min || l > cfg.leg_max)
    {
        return Err(ParallelError::Unreachable);
    }
    let mut pose = *initial_pose;
    let mut lambda = 1e-8_f64;
    let mut last_res = f64::INFINITY;
    for _ in 0..max_iters {
        let (jac, err) = build_stewart_j_and_err(cfg, &pose, &target_legs)?;
        let res = err_norm(&err);
        last_res = res;
        if res <= tol {
            return Ok(pose);
        }
        let Some(dx) = normal_step(&jac, &err, lambda) else {
            lambda = (lambda * 10.0).min(1e6);
            continue;
        };
        let cand = apply_se3_step(&pose, &dx);
        let (_, cerr) = build_stewart_j_and_err(cfg, &cand, &target_legs)?;
        let cres = err_norm(&cerr);
        if cres < res {
            pose = cand;
            lambda = (lambda * 0.25).max(1e-12);
            if cres <= tol {
                return Ok(pose);
            }
        } else {
            lambda = (lambda * 10.0).min(1e6);
        }
    }
    Err(ParallelError::NoConvergence {
        iters: max_iters,
        residual: last_res,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AssemblyMode {
    Open,
    Crossed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GrashofClass {
    CrankRocker,
    DoubleCrank,
    DoubleRocker,
    ChangePoint,
    NonGrashof,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FourBarConfig {
    pub ground: f64,
    pub crank: f64,
    pub coupler: f64,
    pub rocker: f64,
    pub min_transmission_deg: f64,
}

impl FourBarConfig {
    pub fn validate(&self) -> Result<(), ParallelError> {
        let vals = [
            self.ground,
            self.crank,
            self.coupler,
            self.rocker,
            self.min_transmission_deg,
        ];
        if !vals.iter().all(|v| v.is_finite()) {
            return Err(ParallelError::NonFiniteInput);
        }
        if self.ground <= 0.0 || self.crank <= 0.0 || self.coupler <= 0.0 || self.rocker <= 0.0 {
            return Err(ParallelError::InvalidGeometry(
                "four-bar lengths must be positive",
            ));
        }
        let max_len = self
            .ground
            .max(self.crank)
            .max(self.coupler)
            .max(self.rocker);
        let sum_other = self.ground + self.crank + self.coupler + self.rocker - max_len;
        if max_len >= sum_other {
            return Err(ParallelError::InvalidGeometry("four-bar cannot assemble"));
        }
        Ok(())
    }

    #[must_use]
    pub fn grashof(&self) -> GrashofClass {
        let mut lens = [self.ground, self.crank, self.coupler, self.rocker];
        lens.sort_by(f64::total_cmp);
        let s = lens[0];
        let l = lens[3];
        let pq = lens[1] + lens[2];
        let diff = (s + l) - pq;
        if diff > 1e-12 {
            return GrashofClass::NonGrashof;
        }
        if diff.abs() <= 1e-12 {
            return GrashofClass::ChangePoint;
        }
        if (s - self.ground).abs() <= 1e-12 {
            GrashofClass::DoubleCrank
        } else if (s - self.crank).abs() <= 1e-12 || (s - self.rocker).abs() <= 1e-12 {
            GrashofClass::CrankRocker
        } else {
            GrashofClass::DoubleRocker
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FourBarState {
    pub theta2: f64,
    pub theta3: f64,
    pub theta4: f64,
    pub joint_b: [f64; 2],
    pub joint_c: [f64; 2],
    pub transmission_deg: f64,
    pub closure_err: f64,
}

fn circle_intersect_2d(
    p0: [f64; 2],
    r0: f64,
    p1: [f64; 2],
    r1: f64,
    mode: AssemblyMode,
) -> Result<[f64; 2], ParallelError> {
    let dx = p1[0] - p0[0];
    let dy = p1[1] - p0[1];
    let d = dx.hypot(dy);
    if !d.is_finite() || d < 1e-12 || d > r0 + r1 + 1e-12 || d < (r0 - r1).abs() - 1e-12 {
        return Err(ParallelError::Unreachable);
    }
    let a = r0.mul_add(r0, d.mul_add(d, -(r1 * r1))) / (2.0 * d);
    let h_sq = (r0 * r0 - a * a).max(0.0);
    let h = h_sq.sqrt();
    let inv_d = 1.0 / d;
    let mx = p0[0] + a * dx * inv_d;
    let my = p0[1] + a * dy * inv_d;
    let sign = match mode {
        AssemblyMode::Open => 1.0,
        AssemblyMode::Crossed => -1.0,
    };
    Ok([mx - sign * h * dy * inv_d, my + sign * h * dx * inv_d])
}

pub fn solve_four_bar(
    cfg: &FourBarConfig,
    theta2: f64,
    mode: AssemblyMode,
) -> Result<FourBarState, ParallelError> {
    cfg.validate()?;
    if !theta2.is_finite() {
        return Err(ParallelError::NonFiniteInput);
    }
    let (s2, c2) = theta2.sin_cos();
    let joint_b = [cfg.crank * c2, cfg.crank * s2];
    let pivot_d = [cfg.ground, 0.0];
    let joint_c = circle_intersect_2d(joint_b, cfg.coupler, pivot_d, cfg.rocker, mode)?;
    let dx3 = joint_c[0] - joint_b[0];
    let dy3 = joint_c[1] - joint_b[1];
    let dx4 = joint_c[0] - cfg.ground;
    let dy4 = joint_c[1];
    let theta3 = dy3.atan2(dx3);
    let theta4 = dy4.atan2(dx4);
    let cos_gamma = ((dx3 * dx4 + dy3 * dy4) / (cfg.coupler * cfg.rocker)).clamp(-1.0, 1.0);
    let raw_deg = cos_gamma.acos() / DEG_TO_RAD;
    let transmission_deg = raw_deg.min(180.0 - raw_deg);
    let err_l3 = (dx3.hypot(dy3) - cfg.coupler).abs();
    let err_l4 = (dx4.hypot(dy4) - cfg.rocker).abs();
    let closure_err = err_l3.max(err_l4);
    if transmission_deg < cfg.min_transmission_deg {
        return Err(ParallelError::ClosureViolated {
            residual: transmission_deg,
        });
    }
    Ok(FourBarState {
        theta2,
        theta3,
        theta4,
        joint_b,
        joint_c,
        transmission_deg,
        closure_err,
    })
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FiveBarConfig {
    pub base_left: [f64; 2],
    pub base_right: [f64; 2],
    pub link1_left: f64,
    pub link2_left: f64,
    pub link1_right: f64,
    pub link2_right: f64,
    pub min_transmission_deg: f64,
}

impl FiveBarConfig {
    pub fn validate(&self) -> Result<(), ParallelError> {
        let vals = [
            self.base_left[0],
            self.base_left[1],
            self.base_right[0],
            self.base_right[1],
            self.link1_left,
            self.link2_left,
            self.link1_right,
            self.link2_right,
            self.min_transmission_deg,
        ];
        if !vals.iter().all(|v| v.is_finite()) {
            return Err(ParallelError::NonFiniteInput);
        }
        if self.link1_left <= 0.0
            || self.link2_left <= 0.0
            || self.link1_right <= 0.0
            || self.link2_right <= 0.0
        {
            return Err(ParallelError::InvalidGeometry(
                "five-bar lengths must be positive",
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FiveBarState {
    pub theta_left: f64,
    pub theta_right: f64,
    pub elbow_left: [f64; 2],
    pub elbow_right: [f64; 2],
    pub end_effector: [f64; 2],
    pub transmission_deg: f64,
    pub closure_err: f64,
}

fn five_bar_state_from_joints(
    cfg: &FiveBarConfig,
    theta_left: f64,
    theta_right: f64,
    elbow_left: [f64; 2],
    elbow_right: [f64; 2],
    end_effector: [f64; 2],
) -> Result<FiveBarState, ParallelError> {
    let vl = [
        end_effector[0] - elbow_left[0],
        end_effector[1] - elbow_left[1],
    ];
    let vr = [
        end_effector[0] - elbow_right[0],
        end_effector[1] - elbow_right[1],
    ];
    let dl = vl[0].hypot(vl[1]);
    let dr = vr[0].hypot(vr[1]);
    let cos_g = ((vl[0] * vr[0] + vl[1] * vr[1]) / (dl * dr)).clamp(-1.0, 1.0);
    let raw_deg = cos_g.acos() / DEG_TO_RAD;
    let transmission_deg = raw_deg.min(180.0 - raw_deg);
    let closure_err = (dl - cfg.link2_left)
        .abs()
        .max((dr - cfg.link2_right).abs());
    if transmission_deg < cfg.min_transmission_deg {
        return Err(ParallelError::ClosureViolated {
            residual: transmission_deg,
        });
    }
    Ok(FiveBarState {
        theta_left,
        theta_right,
        elbow_left,
        elbow_right,
        end_effector,
        transmission_deg,
        closure_err,
    })
}

pub fn fk_five_bar(
    cfg: &FiveBarConfig,
    theta_left: f64,
    theta_right: f64,
    mode: AssemblyMode,
) -> Result<FiveBarState, ParallelError> {
    cfg.validate()?;
    if !theta_left.is_finite() || !theta_right.is_finite() {
        return Err(ParallelError::NonFiniteInput);
    }
    let (sl, cl) = theta_left.sin_cos();
    let (sr, cr) = theta_right.sin_cos();
    let elbow_left = [
        cfg.link1_left.mul_add(cl, cfg.base_left[0]),
        cfg.link1_left.mul_add(sl, cfg.base_left[1]),
    ];
    let elbow_right = [
        cfg.link1_right.mul_add(cr, cfg.base_right[0]),
        cfg.link1_right.mul_add(sr, cfg.base_right[1]),
    ];
    let ee = circle_intersect_2d(
        elbow_left,
        cfg.link2_left,
        elbow_right,
        cfg.link2_right,
        mode,
    )?;
    five_bar_state_from_joints(cfg, theta_left, theta_right, elbow_left, elbow_right, ee)
}

pub fn ik_five_bar(
    cfg: &FiveBarConfig,
    target: [f64; 2],
    left_mode: AssemblyMode,
    right_mode: AssemblyMode,
) -> Result<FiveBarState, ParallelError> {
    cfg.validate()?;
    if !target.iter().all(|v| v.is_finite()) {
        return Err(ParallelError::NonFiniteInput);
    }
    let elbow_left = circle_intersect_2d(
        cfg.base_left,
        cfg.link1_left,
        target,
        cfg.link2_left,
        left_mode,
    )?;
    let elbow_right = circle_intersect_2d(
        cfg.base_right,
        cfg.link1_right,
        target,
        cfg.link2_right,
        right_mode,
    )?;
    let theta_left = (elbow_left[1] - cfg.base_left[1]).atan2(elbow_left[0] - cfg.base_left[0]);
    let theta_right =
        (elbow_right[1] - cfg.base_right[1]).atan2(elbow_right[0] - cfg.base_right[0]);
    five_bar_state_from_joints(
        cfg,
        theta_left,
        theta_right,
        elbow_left,
        elbow_right,
        target,
    )
}
