use serde::{Deserialize, Serialize};

use super::ControlError;
use super::mat::{DenseMat, dot_slice, mat_vec_flat, spectral_radius, symmetric_min_eigenvalue};

mod dare;

use dare::{LqrSys, solve_dare, solve_lyap_doubling};

const MAX_STATE: usize = 8;
const MAX_INPUT: usize = 4;
const SYM_TOL: f64 = 1e-9;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LqrProblem {
    pub n: usize,
    pub m: usize,
    pub a: Vec<f64>,
    pub b: Vec<f64>,
    pub q: Vec<f64>,
    pub r: Vec<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LqrSolution {
    pub gain_k: Vec<f64>,
    pub riccati_p: Vec<f64>,
    pub closed_loop_a: Vec<f64>,
    pub iterations: usize,
    pub spectral_radius: f64,
    pub lyapunov_min_eig: f64,
    pub passes_stability: bool,
}

pub fn solve_lqr(problem: &LqrProblem) -> Result<LqrSolution, ControlError> {
    let n = problem.n;
    let m = problem.m;
    if n == 0 || n > MAX_STATE {
        return Err(ControlError::InvalidParameter(
            "LQR state dimension must be in 1..=8",
        ));
    }
    if m == 0 || m > MAX_INPUT {
        return Err(ControlError::InvalidParameter(
            "LQR input dimension must be in 1..=4",
        ));
    }
    let a = DenseMat::from_slice(n, n, &problem.a)?;
    let b = DenseMat::from_slice(n, m, &problem.b)?;
    let mut q = DenseMat::from_slice(n, n, &problem.q)?;
    let mut r = DenseMat::from_slice(m, m, &problem.r)?;
    if !q.is_symmetric(SYM_TOL) || !r.is_symmetric(SYM_TOL) {
        return Err(ControlError::NotSymmetric);
    }
    q.symmetrize();
    r.symmetrize();
    let q_min = symmetric_min_eigenvalue(&q)?;
    let q_scale = q.max_abs().max(1.0);
    if q_min < -1e-10 * q_scale {
        return Err(ControlError::NotPositiveDefinite);
    }
    let r_min = symmetric_min_eigenvalue(&r)?;
    if r_min <= 0.0 {
        return Err(ControlError::NotPositiveDefinite);
    }

    let sys = LqrSys {
        n,
        m,
        a: &a.data,
        b: &b.data,
        q: &q.data,
        r: &r.data,
    };
    let mut p = DenseMat::zeros(n, n);
    let mut gain = DenseMat::zeros(m, n);
    let iterations = solve_dare(&sys, &mut p.data, &mut gain.data)?;

    let a_cl = a.sub(&b.mul(&gain));
    let rho = spectral_radius(&a_cl)?;
    let a_cl_t = a_cl.transpose();
    let (p_cl, lyap_ok) = if rho < 1.0 {
        solve_lyap_doubling(n, &a_cl.data)
    } else {
        (DenseMat::identity(n), false)
    };

    let mut lyap_residual = p_cl.sub(&a_cl_t.mul(&p_cl).mul(&a_cl));
    lyap_residual.symmetrize();
    let lyapunov_min_eig = if lyap_ok {
        symmetric_min_eigenvalue(&lyap_residual)?
    } else {
        -1.0
    };
    let p_cl_min_eig = if lyap_ok {
        symmetric_min_eigenvalue(&p_cl)?
    } else {
        -1.0
    };
    let passes_stability = rho < 1.0 && lyap_ok && lyapunov_min_eig > 0.0 && p_cl_min_eig > 0.0;

    Ok(LqrSolution {
        gain_k: gain.data,
        riccati_p: p.data,
        closed_loop_a: a_cl.data,
        iterations,
        spectral_radius: rho,
        lyapunov_min_eig,
        passes_stability,
    })
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MpcProblem {
    pub n: usize,
    pub m: usize,
    pub horizon: usize,
    pub a: Vec<f64>,
    pub b: Vec<f64>,
    pub q: Vec<f64>,
    pub r: Vec<f64>,
    pub q_terminal: Vec<f64>,
    pub u_max: Vec<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MpcSolution {
    pub u_seq: Vec<f64>,
    pub first_u: Vec<f64>,
    pub x_traj: Vec<f64>,
    pub initial_cost: f64,
    pub final_cost: f64,
    pub iterations: usize,
    pub constraints_satisfied: bool,
    pub cost_decreased: bool,
}

struct MpcMatrices {
    n: usize,
    m: usize,
    horizon: usize,
    a: DenseMat,
    at: DenseMat,
    b: DenseMat,
    bt: DenseMat,
    q: DenseMat,
    r: DenseMat,
    qf: DenseMat,
}

fn rollout_mpc_flat(mats: &MpcMatrices, x0: &[f64], u_seq: &[f64], xs: &mut [f64]) -> f64 {
    let n = mats.n;
    let m = mats.m;
    let mut s1 = [0.0_f64; 8];
    let mut s2 = [0.0_f64; 8];
    if let Some(dst) = xs.get_mut(..n) {
        dst.copy_from_slice(x0);
    }
    let mut cost = 0.0;
    for k in 0..mats.horizon {
        let x_off = k.saturating_mul(n);
        let u_off = k.saturating_mul(m);
        let xk = xs.get(x_off..x_off + n).unwrap_or(x0);
        let uk = u_seq.get(u_off..u_off + m).unwrap_or(&[]);
        if let Some(s1_s) = s1.get_mut(..n) {
            mat_vec_flat(n, &mats.q.data, xk, s1_s);
            cost += dot_slice(xk, s1_s);
        }
        if let Some(s2_s) = s2.get_mut(..m) {
            mat_vec_flat(m, &mats.r.data, uk, s2_s);
            cost += dot_slice(uk, s2_s);
        }
        if let (Some(s1_s), Some(s2_s)) = (s1.get_mut(..n), s2.get_mut(..n)) {
            mat_vec_flat(n, &mats.a.data, xk, s1_s);
            mat_vec_flat(m, &mats.b.data, uk, s2_s);
            let xn_off = x_off.saturating_add(n);
            if let Some(xn) = xs.get_mut(xn_off..xn_off + n) {
                for (dst, (&ax, &bu)) in xn.iter_mut().zip(s1_s.iter().zip(s2_s.iter())) {
                    *dst = ax + bu;
                }
            }
        }
    }
    let end_off = mats.horizon.saturating_mul(n);
    let xn = xs.get(end_off..end_off + n).unwrap_or(x0);
    if let Some(s1_s) = s1.get_mut(..n) {
        mat_vec_flat(n, &mats.qf.data, xn, s1_s);
        cost += dot_slice(xn, s1_s);
    }
    cost
}

fn mpc_gradient(mats: &MpcMatrices, xs: &[f64], u_seq: &[f64], grad: &mut [f64]) {
    let n = mats.n;
    let m = mats.m;
    let mut lambda = [0.0_f64; 8];
    let mut s1 = [0.0_f64; 8];
    let mut s2 = [0.0_f64; 8];
    let mut ru = [0.0_f64; 4];
    let mut btl = [0.0_f64; 4];
    let end_off = mats.horizon.saturating_mul(n);
    if let Some(lam_s) = lambda.get_mut(..n) {
        mat_vec_flat(
            n,
            &mats.qf.data,
            xs.get(end_off..end_off + n).unwrap_or(&[]),
            lam_s,
        );
        for v in lam_s.iter_mut() {
            *v *= 2.0;
        }
    }
    for k in (0..mats.horizon).rev() {
        let x_off = k.saturating_mul(n);
        let u_off = k.saturating_mul(m);
        if let (Some(lam_s), Some(ru_s), Some(btl_s)) =
            (lambda.get(..n), ru.get_mut(..m), btl.get_mut(..m))
        {
            mat_vec_flat(
                m,
                &mats.r.data,
                u_seq.get(u_off..u_off + m).unwrap_or(&[]),
                ru_s,
            );
            mat_vec_flat(n, &mats.bt.data, lam_s, btl_s);
            if let Some(g_s) = grad.get_mut(u_off..u_off + m) {
                for (dst, (&rv, &bv)) in g_s.iter_mut().zip(ru_s.iter().zip(btl_s.iter())) {
                    *dst = 2.0 * rv + bv;
                }
            }
        }
        if let (Some(lam_s), Some(s1_s), Some(s2_s)) =
            (lambda.get_mut(..n), s1.get_mut(..n), s2.get_mut(..n))
        {
            mat_vec_flat(
                n,
                &mats.q.data,
                xs.get(x_off..x_off + n).unwrap_or(&[]),
                s1_s,
            );
            mat_vec_flat(n, &mats.at.data, lam_s, s2_s);
            for (dst, (&qi, &ai)) in lam_s.iter_mut().zip(s1_s.iter().zip(s2_s.iter())) {
                *dst = 2.0 * qi + ai;
            }
        }
    }
}

fn project_box(u_seq: &mut [f64], m: usize, horizon: usize, u_max: &[f64]) {
    for k in 0..horizon {
        let base = k.saturating_mul(m);
        for j in 0..m {
            let lim = u_max.get(j).copied().unwrap_or(0.0);
            if let Some(slot) = u_seq.get_mut(base.saturating_add(j)) {
                *slot = slot.clamp(-lim, lim);
            }
        }
    }
}

pub fn solve_mpc(
    problem: &MpcProblem,
    x0: &[f64],
    max_iters: usize,
) -> Result<MpcSolution, ControlError> {
    let n = problem.n;
    let m = problem.m;
    let horizon = problem.horizon;
    if n == 0 || n > MAX_STATE || m == 0 || m > MAX_INPUT || horizon == 0 {
        return Err(ControlError::InvalidParameter(
            "MPC requires 1<=n<=8, 1<=m<=4, and horizon>=1",
        ));
    }
    if x0.len() != n {
        return Err(ControlError::DimensionMismatch {
            expected: n,
            actual: x0.len(),
        });
    }
    if problem.u_max.len() != m {
        return Err(ControlError::DimensionMismatch {
            expected: m,
            actual: problem.u_max.len(),
        });
    }
    if problem.u_max.iter().any(|&v| !v.is_finite() || v <= 0.0) {
        return Err(ControlError::InvalidParameter(
            "u_max entries must be positive",
        ));
    }
    if x0.iter().any(|v| !v.is_finite()) {
        return Err(ControlError::InvalidParameter(
            "initial state must be finite",
        ));
    }

    let a = DenseMat::from_slice(n, n, &problem.a)?;
    let b = DenseMat::from_slice(n, m, &problem.b)?;
    let mut q = DenseMat::from_slice(n, n, &problem.q)?;
    let mut r = DenseMat::from_slice(m, m, &problem.r)?;
    let mut qf = DenseMat::from_slice(n, n, &problem.q_terminal)?;
    if !q.is_symmetric(SYM_TOL) || !r.is_symmetric(SYM_TOL) || !qf.is_symmetric(SYM_TOL) {
        return Err(ControlError::NotSymmetric);
    }
    q.symmetrize();
    r.symmetrize();
    qf.symmetrize();
    let at = a.transpose();
    let bt = b.transpose();
    let mats = MpcMatrices {
        n,
        m,
        horizon,
        a,
        at,
        b,
        bt,
        q,
        r,
        qf,
    };

    let nu = horizon.saturating_mul(m);
    let nx = horizon.saturating_add(1).saturating_mul(n);
    let mut u_seq = vec![0.0; nu];
    let mut cand = vec![0.0; nu];
    let mut grad = vec![0.0; nu];
    let mut xs = vec![0.0; nx];
    let mut cand_xs = vec![0.0; nx];
    let initial_cost = rollout_mpc_flat(&mats, x0, &u_seq, &mut xs);
    let mut cost = initial_cost;
    let mut iterations = 0usize;

    for iter in 0..max_iters {
        mpc_gradient(&mats, &xs, &u_seq, &mut grad);
        let mut step = 1.0_f64;
        let mut improved = false;
        for _ in 0..32 {
            for (slot, (&u, &g)) in cand.iter_mut().zip(u_seq.iter().zip(grad.iter())) {
                *slot = u - step * g;
            }
            project_box(&mut cand, m, horizon, &problem.u_max);
            let delta_norm: f64 = cand
                .iter()
                .zip(u_seq.iter())
                .map(|(c, u)| (c - u) * (c - u))
                .sum();
            if delta_norm <= 1e-24 {
                break;
            }
            let cand_cost = rollout_mpc_flat(&mats, x0, &cand, &mut cand_xs);
            if cand_cost < cost {
                std::mem::swap(&mut u_seq, &mut cand);
                std::mem::swap(&mut xs, &mut cand_xs);
                cost = cand_cost;
                improved = true;
                break;
            }
            step *= 0.5;
        }
        iterations = iter + 1;
        if !improved {
            break;
        }
    }

    let mut constraints_satisfied = true;
    for k in 0..horizon {
        let base = k.saturating_mul(m);
        for j in 0..m {
            let val = u_seq.get(base.saturating_add(j)).copied().unwrap_or(0.0);
            let lim = problem.u_max.get(j).copied().unwrap_or(0.0);
            if val.abs() > lim + 1e-12 {
                constraints_satisfied = false;
            }
        }
    }

    let first_u = u_seq.get(0..m).map(<[f64]>::to_vec).unwrap_or_default();
    let cost_decreased = cost <= initial_cost + 1e-12;
    Ok(MpcSolution {
        u_seq,
        first_u,
        x_traj: xs,
        initial_cost,
        final_cost: cost,
        iterations,
        constraints_satisfied,
        cost_decreased,
    })
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImpedanceConfig {
    pub virtual_stiffness_n_m: f64,
    pub virtual_damping_ns_m: f64,
    pub motor_inertia_kg_m2: f64,
    pub ratio: f64,
    pub load_inertia_kg_m2: f64,
    pub max_reflected_inertia_kg_m2: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImpedanceCheck {
    pub reflected_inertia_kg_m2: f64,
    pub total_inertia_kg_m2: f64,
    pub omega_n_rad_s: f64,
    pub damping_ratio: f64,
    pub passes_stability: bool,
    pub passes_backdrivability: bool,
    pub passes: bool,
}

impl ImpedanceConfig {
    pub fn verify(&self) -> Result<ImpedanceCheck, ControlError> {
        for val in [
            self.motor_inertia_kg_m2,
            self.ratio,
            self.max_reflected_inertia_kg_m2,
        ] {
            if !val.is_finite() || val <= 0.0 {
                return Err(ControlError::InvalidParameter(
                    "motor inertia, ratio, and max reflected inertia must be positive",
                ));
            }
        }
        if !self.virtual_stiffness_n_m.is_finite()
            || !self.virtual_damping_ns_m.is_finite()
            || !self.load_inertia_kg_m2.is_finite()
            || self.load_inertia_kg_m2 < 0.0
        {
            return Err(ControlError::InvalidParameter(
                "impedance gains must be finite and load inertia non-negative",
            ));
        }
        let reflected_inertia_kg_m2 = self.motor_inertia_kg_m2 * self.ratio * self.ratio;
        let total_inertia_kg_m2 = reflected_inertia_kg_m2 + self.load_inertia_kg_m2;
        let passes_stability = self.virtual_stiffness_n_m > 0.0 && self.virtual_damping_ns_m > 0.0;
        let (omega_n_rad_s, damping_ratio) = if passes_stability {
            let wn = (self.virtual_stiffness_n_m / total_inertia_kg_m2).sqrt();
            let zeta = self.virtual_damping_ns_m
                / (2.0 * (self.virtual_stiffness_n_m * total_inertia_kg_m2).sqrt());
            (wn, zeta)
        } else {
            (0.0, 0.0)
        };
        let passes_backdrivability = reflected_inertia_kg_m2 <= self.max_reflected_inertia_kg_m2;
        Ok(ImpedanceCheck {
            reflected_inertia_kg_m2,
            total_inertia_kg_m2,
            omega_n_rad_s,
            damping_ratio,
            passes_stability,
            passes_backdrivability,
            passes: passes_stability && passes_backdrivability,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ForceControlCheck {
    pub desired_force_n: f64,
    pub measured_force_n: f64,
    pub tracking_error_n: f64,
    pub structural_limit_n: f64,
    pub passes_tracking: bool,
    pub passes_limit: bool,
    pub passes: bool,
}

pub fn check_force_control(
    desired_force_n: f64,
    measured_force_n: f64,
    tolerance_n: f64,
    structural_limit_n: f64,
) -> Result<ForceControlCheck, ControlError> {
    if !desired_force_n.is_finite()
        || !measured_force_n.is_finite()
        || !tolerance_n.is_finite()
        || tolerance_n < 0.0
        || !structural_limit_n.is_finite()
        || structural_limit_n <= 0.0
    {
        return Err(ControlError::InvalidParameter(
            "force control arguments must be finite with positive structural limit",
        ));
    }
    let tracking_error_n = (desired_force_n - measured_force_n).abs();
    let passes_tracking = tracking_error_n <= tolerance_n;
    let passes_limit = measured_force_n.abs() <= structural_limit_n;
    Ok(ForceControlCheck {
        desired_force_n,
        measured_force_n,
        tracking_error_n,
        structural_limit_n,
        passes_tracking,
        passes_limit,
        passes: passes_tracking && passes_limit,
    })
}
