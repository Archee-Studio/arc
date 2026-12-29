use std::f64::consts::PI;

use arc_kernel::geom::Vec3;

use crate::robotics::error::RoboticsError;
use crate::robotics::inertia::sym_eigen_desc;

const ARM_AZIMUTHS: [f64; 3] = [0.0, 2.0 * PI / 3.0, 4.0 * PI / 3.0];
const ZERO_EPS: f64 = 1e-12;
const FD_STEP: f64 = 1e-7;
const SINGULAR_TOL: f64 = 1e-4;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DeltaParams {
    pub base_radius_m: f64,
    pub effector_radius_m: f64,
    pub upper_arm_m: f64,
    pub forearm_m: f64,
    pub z_min_m: f64,
    pub z_max_m: f64,
}

impl DeltaParams {
    pub fn validate(&self) -> Result<(), RoboticsError> {
        if !self.base_radius_m.is_finite() || self.base_radius_m <= 0.0 {
            return Err(RoboticsError::InvalidDeltaParams {
                detail: "base_radius_m must be finite and positive",
            });
        }
        if !self.effector_radius_m.is_finite() || self.effector_radius_m <= 0.0 {
            return Err(RoboticsError::InvalidDeltaParams {
                detail: "effector_radius_m must be finite and positive",
            });
        }
        if self.base_radius_m <= self.effector_radius_m {
            return Err(RoboticsError::InvalidDeltaParams {
                detail: "base_radius_m must exceed effector_radius_m",
            });
        }
        if !self.upper_arm_m.is_finite() || self.upper_arm_m <= 0.0 {
            return Err(RoboticsError::InvalidDeltaParams {
                detail: "upper_arm_m must be finite and positive",
            });
        }
        if !self.forearm_m.is_finite() || self.forearm_m <= self.upper_arm_m {
            return Err(RoboticsError::InvalidDeltaParams {
                detail: "forearm_m must be finite and exceed upper_arm_m",
            });
        }
        if !self.z_min_m.is_finite() || !self.z_max_m.is_finite() || self.z_min_m >= self.z_max_m {
            return Err(RoboticsError::InvalidDeltaParams {
                detail: "require finite z_min_m < z_max_m",
            });
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct DeltaWorkspaceReport {
    pub samples_total: usize,
    pub samples_reachable: usize,
    pub reach_fraction: f64,
    pub max_reachable_radius_m: f64,
    pub estimated_volume_m3: f64,
    pub min_singular_value: f64,
    pub max_condition_number: f64,
    pub singular_points: usize,
    pub max_round_trip_err_m: f64,
}

fn solve_arm_ik(
    params: &DeltaParams,
    x: f64,
    y: f64,
    z: f64,
    phi: f64,
    elbow_out: bool,
) -> Result<f64, RoboticsError> {
    let (s, c) = phi.sin_cos();
    let xi = x * c + y * s;
    let yi = -x * s + y * c;
    let ux = xi - (params.base_radius_m - params.effector_radius_m);
    let uy = yi;
    let uz = z;
    let rf = params.upper_arm_m;
    let re = params.forearm_m;
    let k = (ux * ux + uy * uy + uz * uz + rf * rf - re * re) / (2.0 * rf);
    let amp = ux.hypot(uz);
    if !amp.is_finite() || amp <= ZERO_EPS {
        return Err(RoboticsError::UnreachableTarget {
            x,
            y,
            z,
            detail: "degenerate arm plane projection",
        });
    }
    let ratio = k / amp;
    if !ratio.is_finite() || ratio.abs() > 1.0 + ZERO_EPS {
        return Err(RoboticsError::UnreachableTarget {
            x,
            y,
            z,
            detail: "target outside arm reach sphere",
        });
    }
    let delta = ratio.clamp(-1.0, 1.0).acos();
    let alpha = uz.atan2(ux);
    let theta = if elbow_out {
        -alpha - delta
    } else {
        delta - alpha
    };
    Ok(theta.sin().atan2(theta.cos()))
}

pub fn delta_ik_branch(
    params: &DeltaParams,
    x: f64,
    y: f64,
    z: f64,
    elbow_out: bool,
) -> Result<[f64; 3], RoboticsError> {
    params.validate()?;
    if !x.is_finite() || !y.is_finite() || !z.is_finite() {
        return Err(RoboticsError::UnreachableTarget {
            x,
            y,
            z,
            detail: "target coordinates must be finite",
        });
    }
    let t0 = solve_arm_ik(params, x, y, z, ARM_AZIMUTHS[0], elbow_out)?;
    let t1 = solve_arm_ik(params, x, y, z, ARM_AZIMUTHS[1], elbow_out)?;
    let t2 = solve_arm_ik(params, x, y, z, ARM_AZIMUTHS[2], elbow_out)?;
    Ok([t0, t1, t2])
}

pub fn delta_ik(params: &DeltaParams, x: f64, y: f64, z: f64) -> Result<[f64; 3], RoboticsError> {
    delta_ik_branch(params, x, y, z, true)
}

pub fn delta_fk(params: &DeltaParams, theta: [f64; 3]) -> Result<[f64; 3], RoboticsError> {
    params.validate()?;
    for val in theta {
        if !val.is_finite() {
            return Err(RoboticsError::DeltaSingularity {
                detail: "joint angles must be finite",
            });
        }
    }
    let diff = params.base_radius_m - params.effector_radius_m;
    let rf = params.upper_arm_m;
    let re = params.forearm_m;
    let mut centers = [Vec3::ZERO; 3];
    for i in 0..3 {
        let th = match i {
            0 => theta[0],
            1 => theta[1],
            _ => theta[2],
        };
        let phi = match i {
            0 => ARM_AZIMUTHS[0],
            1 => ARM_AZIMUTHS[1],
            _ => ARM_AZIMUTHS[2],
        };
        let (st, ct) = th.sin_cos();
        let (sp, cp) = phi.sin_cos();
        let rho = diff + rf * ct;
        let pt = Vec3::new(rho * cp, rho * sp, -rf * st);
        if let Some(slot) = centers.get_mut(i) {
            *slot = pt;
        }
    }

    let c0 = centers[0];
    let u = centers[1] - c0;
    let v = centers[2] - c0;
    let n = u.cross(v);
    let n_sq = n.norm_sq();
    if !n_sq.is_finite() || n_sq <= 1e-18 {
        return Err(RoboticsError::DeltaSingularity {
            detail: "shifted elbow centers are collinear",
        });
    }
    let num = (v.scale(u.norm_sq()) - u.scale(v.norm_sq())).cross(n);
    let offset = num.scale(0.5 / n_sq);
    let h_sq = re * re - offset.norm_sq();
    if !h_sq.is_finite() || h_sq < -ZERO_EPS {
        return Err(RoboticsError::UnreachableTarget {
            x: c0.x + offset.x,
            y: c0.y + offset.y,
            z: c0.z + offset.z,
            detail: "forearm spheres do not intersect",
        });
    }
    let h = h_sq.max(0.0).sqrt();
    let n_hat = n.scale(1.0 / n_sq.sqrt());
    let base_pt = c0 + offset;
    let p_pos = base_pt + n_hat.scale(h);
    let p_neg = base_pt - n_hat.scale(h);
    let p = if p_pos.z <= p_neg.z { p_pos } else { p_neg };
    Ok([p.x, p.y, p.z])
}

pub fn delta_jacobian(
    params: &DeltaParams,
    theta: [f64; 3],
) -> Result<[[f64; 3]; 3], RoboticsError> {
    let mut jac = [[0.0_f64; 3]; 3];
    let inv_2h = 0.5 / FD_STEP;
    for col in 0..3 {
        let mut tp = theta;
        let mut tm = theta;
        if let Some(v) = tp.get_mut(col) {
            *v += FD_STEP;
        }
        if let Some(v) = tm.get_mut(col) {
            *v -= FD_STEP;
        }
        let pp = delta_fk(params, tp)?;
        let pm = delta_fk(params, tm)?;
        for row in 0..3 {
            let dp = (pp.get(row).copied().unwrap_or(0.0) - pm.get(row).copied().unwrap_or(0.0))
                * inv_2h;
            if let Some(r) = jac.get_mut(row)
                && let Some(cell) = r.get_mut(col)
            {
                *cell = dp;
            }
        }
    }
    Ok(jac)
}

fn delta_singular_values(jac: &[[f64; 3]; 3]) -> [f64; 3] {
    let mut jjt = [[0.0_f64; 3]; 3];
    for r in 0..3 {
        for c in 0..3 {
            let mut sum = 0.0_f64;
            for k in 0..3 {
                let a = jac.get(r).and_then(|row| row.get(k)).copied().unwrap_or(0.0);
                let b = jac.get(c).and_then(|row| row.get(k)).copied().unwrap_or(0.0);
                sum += a * b;
            }
            if let Some(row) = jjt.get_mut(r)
                && let Some(cell) = row.get_mut(c)
            {
                *cell = sum;
            }
        }
    }
    let eigs = sym_eigen_desc(jjt);
    [
        eigs[0].max(0.0).sqrt(),
        eigs[1].max(0.0).sqrt(),
        eigs[2].max(0.0).sqrt(),
    ]
}

#[must_use]
pub fn delta_manipulability(jac: &[[f64; 3]; 3]) -> f64 {
    let [s0, s1, s2] = delta_singular_values(jac);
    s0 * s1 * s2
}

#[must_use]
pub fn delta_min_singular_value(jac: &[[f64; 3]; 3]) -> f64 {
    delta_singular_values(jac)[2]
}

#[must_use]
pub fn delta_condition_number(jac: &[[f64; 3]; 3]) -> f64 {
    let [s0, _, s2] = delta_singular_values(jac);
    if s2 <= ZERO_EPS {
        f64::INFINITY
    } else {
        s0 / s2
    }
}

pub fn verify_delta_workspace(
    params: &DeltaParams,
    radial_samples: usize,
    angular_samples: usize,
    z_samples: usize,
) -> Result<DeltaWorkspaceReport, RoboticsError> {
    params.validate()?;
    if radial_samples == 0 || angular_samples == 0 || z_samples == 0 {
        return Err(RoboticsError::InvalidDeltaParams {
            detail: "workspace sample counts must be positive",
        });
    }
    let r_probe_max = (params.upper_arm_m + params.forearm_m)
        - (params.base_radius_m - params.effector_radius_m);
    let r_bound = r_probe_max.max(0.05);
    let r_denom = u32::try_from(radial_samples).unwrap_or(1);
    let a_denom = u32::try_from(angular_samples).unwrap_or(1);
    let z_denom = u32::try_from(z_samples.saturating_sub(1).max(1)).unwrap_or(1);
    let dz = (params.z_max_m - params.z_min_m) / f64::from(z_denom);

    let mut samples_total = 0_usize;
    let mut samples_reachable = 0_usize;
    let mut max_reachable_radius_m = 0.0_f64;
    let mut min_sv = f64::INFINITY;
    let mut max_cond = 0.0_f64;
    let mut singular_points = 0_usize;
    let mut max_round_trip_err_m = 0.0_f64;
    let mut volume_acc = 0.0_f64;
    let dr = r_bound / f64::from(r_denom);
    let dtheta = 2.0 * PI / f64::from(a_denom);

    for iz in 0..z_samples {
        let z_idx = u32::try_from(iz).unwrap_or(0);
        let z = if z_samples == 1 {
            0.5 * (params.z_min_m + params.z_max_m)
        } else {
            params.z_min_m + dz * f64::from(z_idx)
        };
        let slice_h = if z_samples == 1 {
            params.z_max_m - params.z_min_m
        } else {
            dz
        };
        for ir in 0..radial_samples {
            let r_idx = u32::try_from(ir).unwrap_or(0);
            let r_inner = dr * f64::from(r_idx);
            let r_mid = r_inner + 0.5 * dr;
            let cell_vol = r_mid * dr * dtheta * slice_h;
            for ia in 0..angular_samples {
                let a_idx = u32::try_from(ia).unwrap_or(0);
                let ang = dtheta * f64::from(a_idx);
                let (sa, ca) = ang.sin_cos();
                let x = r_mid * ca;
                let y = r_mid * sa;
                samples_total = samples_total.saturating_add(1);
                if let Ok(theta) = delta_ik(params, x, y, z)
                    && let Ok(fk) = delta_fk(params, theta)
                {
                    let err = Vec3::new(fk[0] - x, fk[1] - y, fk[2] - z).norm();
                    max_round_trip_err_m = max_round_trip_err_m.max(err);
                    samples_reachable = samples_reachable.saturating_add(1);
                    max_reachable_radius_m = max_reachable_radius_m.max(r_mid);
                    volume_acc += cell_vol;
                    if let Ok(jac) = delta_jacobian(params, theta) {
                        let sv = delta_min_singular_value(&jac);
                        let cond = delta_condition_number(&jac);
                        min_sv = min_sv.min(sv);
                        max_cond = max_cond.max(cond);
                        if sv < SINGULAR_TOL {
                            singular_points = singular_points.saturating_add(1);
                        }
                    }
                }
            }
        }
    }

    let tot_f = u32::try_from(samples_total).map_or(1.0, f64::from);
    let reach_f = u32::try_from(samples_reachable).map_or(0.0, f64::from);
    Ok(DeltaWorkspaceReport {
        samples_total,
        samples_reachable,
        reach_fraction: reach_f / tot_f,
        max_reachable_radius_m,
        estimated_volume_m3: volume_acc,
        min_singular_value: if min_sv.is_finite() { min_sv } else { 0.0 },
        max_condition_number: max_cond,
        singular_points,
        max_round_trip_err_m,
    })
}
