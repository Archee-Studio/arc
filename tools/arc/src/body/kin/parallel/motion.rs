use std::f64::consts::PI;

use super::ParallelError;
use super::delta::{DeltaCache, analyze_delta_jacobian, ik_delta3_cached};
use crate::body::kin::so3::{dot3, scale3, sub3};

const RAD_TO_RPM: f64 = 60.0 / (2.0 * PI);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimeProfile {
    QuinticMinJerk,
    SepticMinSnap,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DynamicsModel {
    PlatformLumped,
    CodoureyFull,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TrajSample {
    pub t: f64,
    pub pos: [f64; 3],
    pub vel: [f64; 3],
    pub acc: [f64; 3],
    pub jerk: [f64; 3],
    pub snap: [f64; 3],
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct BasisEval {
    s: f64,
    ds: f64,
    dds: f64,
    d3s: f64,
    d4s: f64,
}

fn eval_basis(u: f64, profile: TimeProfile) -> BasisEval {
    let u2 = u * u;
    let u3 = u2 * u;
    let u4 = u2 * u2;
    match profile {
        TimeProfile::QuinticMinJerk => {
            let u5 = u4 * u;
            BasisEval {
                s: 10.0 * u3 - 15.0 * u4 + 6.0 * u5,
                ds: 30.0 * u2 - 60.0 * u3 + 30.0 * u4,
                dds: 60.0 * u - 180.0 * u2 + 120.0 * u3,
                d3s: 60.0 - 360.0 * u + 360.0 * u2,
                d4s: -360.0 + 720.0 * u,
            }
        }
        TimeProfile::SepticMinSnap => {
            let u5 = u4 * u;
            let u6 = u3 * u3;
            let u7 = u6 * u;
            BasisEval {
                s: 35.0 * u4 - 84.0 * u5 + 70.0 * u6 - 20.0 * u7,
                ds: 140.0 * u3 - 420.0 * u4 + 420.0 * u5 - 140.0 * u6,
                dds: 420.0 * u2 - 1680.0 * u3 + 2100.0 * u4 - 840.0 * u5,
                d3s: 840.0 * u - 5040.0 * u2 + 8400.0 * u3 - 4200.0 * u4,
                d4s: 840.0 - 10_080.0 * u + 25_200.0 * u2 - 16_800.0 * u3,
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PointToPointTraj {
    pub start: [f64; 3],
    pub goal: [f64; 3],
    pub duration: f64,
    pub profile: TimeProfile,
}

impl PointToPointTraj {
    pub fn sample(&self, t: f64) -> Result<TrajSample, ParallelError> {
        if !t.is_finite()
            || !self.duration.is_finite()
            || !self.start.iter().all(|v| v.is_finite())
            || !self.goal.iter().all(|v| v.is_finite())
        {
            return Err(ParallelError::NonFiniteInput);
        }
        if self.duration <= 0.0 {
            return Err(ParallelError::InvalidTrajectory(
                "duration must be positive",
            ));
        }
        if t <= 0.0 {
            return Ok(TrajSample {
                t: 0.0,
                pos: self.start,
                vel: [0.0; 3],
                acc: [0.0; 3],
                jerk: [0.0; 3],
                snap: [0.0; 3],
            });
        }
        if t >= self.duration {
            return Ok(TrajSample {
                t: self.duration,
                pos: self.goal,
                vel: [0.0; 3],
                acc: [0.0; 3],
                jerk: [0.0; 3],
                snap: [0.0; 3],
            });
        }
        let inv_t = 1.0 / self.duration;
        let inv_t2 = inv_t * inv_t;
        let inv_t3 = inv_t2 * inv_t;
        let inv_t4 = inv_t2 * inv_t2;
        let u = (t * inv_t).clamp(0.0, 1.0);
        let b = eval_basis(u, self.profile);
        let d = sub3(self.goal, self.start);
        Ok(TrajSample {
            t,
            pos: [
                b.s.mul_add(d[0], self.start[0]),
                b.s.mul_add(d[1], self.start[1]),
                b.s.mul_add(d[2], self.start[2]),
            ],
            vel: scale3(d, b.ds * inv_t),
            acc: scale3(d, b.dds * inv_t2),
            jerk: scale3(d, b.d3s * inv_t3),
            snap: scale3(d, b.d4s * inv_t4),
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct MultiWaypointTraj {
    pub waypoints: Vec<[f64; 3]>,
    pub segment_durations: Vec<f64>,
    pub profile: TimeProfile,
}

impl MultiWaypointTraj {
    pub fn validate(&self) -> Result<f64, ParallelError> {
        if self.waypoints.len() < 2 {
            return Err(ParallelError::InvalidTrajectory(
                "need at least 2 waypoints",
            ));
        }
        if self.segment_durations.len() + 1 != self.waypoints.len() {
            return Err(ParallelError::InvalidTrajectory(
                "segment_durations length must equal waypoints.len() - 1",
            ));
        }
        if !self
            .waypoints
            .iter()
            .all(|p| p.iter().all(|v| v.is_finite()))
            || !self.segment_durations.iter().all(|d| d.is_finite())
        {
            return Err(ParallelError::NonFiniteInput);
        }
        let mut total = 0.0_f64;
        for &d in &self.segment_durations {
            if d <= 0.0 {
                return Err(ParallelError::InvalidTrajectory(
                    "segment duration must be positive",
                ));
            }
            total += d;
        }
        Ok(total)
    }

    pub fn sample(&self, t: f64) -> Result<TrajSample, ParallelError> {
        let total = self.validate()?;
        if !t.is_finite() {
            return Err(ParallelError::NonFiniteInput);
        }
        let clamped_t = t.clamp(0.0, total);
        if clamped_t <= 0.0 {
            let start = self.waypoints.first().copied().unwrap_or([0.0; 3]);
            return Ok(TrajSample {
                t: 0.0,
                pos: start,
                vel: [0.0; 3],
                acc: [0.0; 3],
                jerk: [0.0; 3],
                snap: [0.0; 3],
            });
        }
        if clamped_t >= total {
            let goal = self.waypoints.last().copied().unwrap_or([0.0; 3]);
            return Ok(TrajSample {
                t: total,
                pos: goal,
                vel: [0.0; 3],
                acc: [0.0; 3],
                jerk: [0.0; 3],
                snap: [0.0; 3],
            });
        }
        let mut elapsed = 0.0_f64;
        for (idx, &dur) in self.segment_durations.iter().enumerate() {
            let end_t = elapsed + dur;
            if clamped_t <= end_t {
                let start = self.waypoints.get(idx).copied().unwrap_or([0.0; 3]);
                let goal = self.waypoints.get(idx + 1).copied().unwrap_or(start);
                let seg = PointToPointTraj {
                    start,
                    goal,
                    duration: dur,
                    profile: self.profile,
                };
                let mut sample = seg.sample(clamped_t - elapsed)?;
                sample.t = clamped_t;
                return Ok(sample);
            }
            elapsed = end_t;
        }
        let goal = self.waypoints.last().copied().unwrap_or([0.0; 3]);
        Ok(TrajSample {
            t: total,
            pos: goal,
            vel: [0.0; 3],
            acc: [0.0; 3],
            jerk: [0.0; 3],
            snap: [0.0; 3],
        })
    }

    pub fn sample_uniform(&self, dt: f64) -> Result<Vec<TrajSample>, ParallelError> {
        let total = self.validate()?;
        if !dt.is_finite() || dt <= 0.0 {
            return Err(ParallelError::InvalidTrajectory("dt must be positive"));
        }
        let mut out = Vec::new();
        let mut k = 0_u32;
        loop {
            let t = f64::from(k) * dt;
            if t >= total - 1e-12 {
                out.push(self.sample(total)?);
                break;
            }
            out.push(self.sample(t)?);
            k = k.saturating_add(1);
        }
        Ok(out)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DeltaMassProps {
    pub platform_mass_kg: f64,
    pub payload_mass_kg: f64,
    pub forearm_rod_mass_kg: f64,
    pub forearm_joint_mass_kg: f64,
    pub bicep_mass_kg: f64,
    pub bicep_inertia_kgm2: f64,
    pub bicep_com_m: f64,
    pub gravity_mps2: f64,
}

impl DeltaMassProps {
    #[must_use]
    pub fn effective_tcp_mass_kg(&self) -> f64 {
        let forearm_total = 6.0 * (self.forearm_rod_mass_kg + self.forearm_joint_mass_kg);
        self.platform_mass_kg + self.payload_mass_kg + 0.5 * forearm_total
    }

    #[must_use]
    pub fn effective_arm_pair_forearm_kg(&self) -> f64 {
        self.forearm_rod_mass_kg + self.forearm_joint_mass_kg
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ActuatorSpec {
    pub ratio: f64,
    pub motor_inertia_kgm2: f64,
    pub peak_torque_nm: f64,
    pub continuous_torque_nm: f64,
    pub max_output_rpm: f64,
    pub safety_factor: f64,
}

impl ActuatorSpec {
    #[must_use]
    pub fn reflected_inertia_kgm2(&self) -> f64 {
        self.motor_inertia_kgm2 * self.ratio * self.ratio
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DeltaDynamicsSample {
    pub t: f64,
    pub theta: [f64; 3],
    pub theta_dot: [f64; 3],
    pub theta_dd: [f64; 3],
    pub tcp_force_n: [f64; 3],
    pub forearm_pair_forces_n: [f64; 3],
    pub torque_static_ee_nm: [f64; 3],
    pub torque_dynamic_ee_nm: [f64; 3],
    pub torque_static_arm_nm: [f64; 3],
    pub torque_dynamic_arm_nm: [f64; 3],
    pub torque_total_nm: [f64; 3],
    pub torque_envelope_nm: [f64; 3],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SizingResult {
    pub peak_static_torque_nm: f64,
    pub peak_dynamic_torque_nm: f64,
    pub peak_total_torque_nm: f64,
    pub required_peak_torque_nm: f64,
    pub rms_torque_nm: f64,
    pub peak_speed_rpm: f64,
    pub peak_accel_rad_s2: f64,
    pub peak_forearm_pair_force_n: f64,
    pub peak_tcp_force_n: f64,
    pub peak_margin: f64,
    pub continuous_margin: f64,
    pub speed_margin: f64,
    pub passes: bool,
}

fn solve_3x3_cols(cols: [[f64; 3]; 3], rhs: [f64; 3]) -> Result<[f64; 3], ParallelError> {
    let [c0, c1, c2] = cols;
    let r0 = [c0[0], c1[0], c2[0]];
    let r1 = [c0[1], c1[1], c2[1]];
    let r2 = [c0[2], c1[2], c2[2]];
    let det = r0[0] * r1[1].mul_add(r2[2], -(r1[2] * r2[1]))
        - r0[1] * r1[0].mul_add(r2[2], -(r1[2] * r2[0]))
        + r0[2] * r1[0].mul_add(r2[1], -(r1[1] * r2[0]));
    if !det.is_finite() || det.abs() < 1e-12 {
        return Err(ParallelError::SingularJacobian { det });
    }
    let inv = 1.0 / det;
    let num0 = rhs[0] * r1[1].mul_add(r2[2], -(r1[2] * r2[1]))
        - r0[1] * rhs[1].mul_add(r2[2], -(r1[2] * rhs[2]))
        + r0[2] * rhs[1].mul_add(r2[1], -(r1[1] * rhs[2]));
    let num1 = r0[0] * rhs[1].mul_add(r2[2], -(r1[2] * rhs[2]))
        - rhs[0] * r1[0].mul_add(r2[2], -(r1[2] * r2[0]))
        + r0[2] * r1[0].mul_add(rhs[2], -(rhs[1] * r2[0]));
    let num2 = r0[0] * r1[1].mul_add(rhs[2], -(rhs[1] * r2[1]))
        - r0[1] * r1[0].mul_add(rhs[2], -(rhs[1] * r2[0]))
        + rhs[0] * r1[0].mul_add(r2[1], -(r1[1] * r2[0]));
    Ok([num0 * inv, num1 * inv, num2 * inv])
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DeltaJointState {
    pub theta: [f64; 3],
    pub theta_dot: [f64; 3],
    pub theta_dd: [f64; 3],
}

pub fn delta_joint_kinematics(
    cache: &DeltaCache,
    sample: &TrajSample,
) -> Result<DeltaJointState, ParallelError> {
    let theta = ik_delta3_cached(cache, sample.pos)?;
    let jac = analyze_delta_jacobian(cache, sample.pos, theta);
    if jac.det_x.abs() <= 1e-12 || jac.det_q.abs() <= 1e-12 {
        return Err(ParallelError::SingularJacobian {
            det: jac.det_x.abs().min(jac.det_q.abs()),
        });
    }
    let l1 = cache.cfg.bicep_len;
    let mut theta_dot = [0.0; 3];
    let mut theta_dd = [0.0; 3];
    for idx in 0..3 {
        let (Some(li), Some(&bd), Some(&th), Some(&c), Some(&s)) = (
            jac.j_x.get(idx),
            jac.j_q.get(idx),
            theta.get(idx),
            cache.cos_phi.get(idx),
            cache.sin_phi.get(idx),
        ) else {
            continue;
        };
        let thd = dot3(*li, sample.vel) / bd;
        let (st, ct) = th.sin_cos();
        let vhat = [-st * c, -st * s, -ct];
        let rhat = [ct * c, ct * s, -st];
        let v_elbow = scale3(vhat, l1 * thd);
        let rel_v = sub3(v_elbow, sample.vel);
        let num = dot3(*li, sample.acc) - dot3(rel_v, rel_v) + l1 * thd * thd * dot3(*li, rhat);
        let thdd = num / bd;
        if let Some(slot) = theta_dot.get_mut(idx) {
            *slot = thd;
        }
        if let Some(slot) = theta_dd.get_mut(idx) {
            *slot = thdd;
        }
    }
    Ok(DeltaJointState {
        theta,
        theta_dot,
        theta_dd,
    })
}

fn mat3_t_mul_vec(m: &[[f64; 3]; 3], v: [f64; 3]) -> [f64; 3] {
    [
        m[0][0].mul_add(v[0], m[1][0].mul_add(v[1], m[2][0] * v[2])),
        m[0][1].mul_add(v[0], m[1][1].mul_add(v[1], m[2][1] * v[2])),
        m[0][2].mul_add(v[0], m[1][2].mul_add(v[1], m[2][2] * v[2])),
    ]
}

pub fn delta_inverse_dynamics(
    cache: &DeltaCache,
    mass: &DeltaMassProps,
    reflected_inertia_kgm2: f64,
    model: DynamicsModel,
    sample: &TrajSample,
) -> Result<DeltaDynamicsSample, ParallelError> {
    let js = delta_joint_kinematics(cache, sample)?;
    let theta = js.theta;
    let theta_dot = js.theta_dot;
    let theta_dd = js.theta_dd;
    let jac = analyze_delta_jacobian(cache, sample.pos, theta);
    let m_ee = mass.effective_tcp_mass_kg();
    let f_stat = [0.0, 0.0, m_ee * mass.gravity_mps2];
    let f_dyn = scale3(sample.acc, m_ee);
    let f_ee = [
        f_stat[0] + f_dyn[0],
        f_stat[1] + f_dyn[1],
        f_stat[2] + f_dyn[2],
    ];
    let inv_l2 = 1.0 / cache.cfg.forearm_len;
    let l_cols = [
        scale3(jac.j_x[0], -inv_l2),
        scale3(jac.j_x[1], -inv_l2),
        scale3(jac.j_x[2], -inv_l2),
    ];
    let forearm_pair_forces_n = solve_3x3_cols(l_cols, f_ee)?;
    let torque_static_ee_nm = mat3_t_mul_vec(&jac.j_fwd, f_stat);
    let torque_dynamic_ee_nm = mat3_t_mul_vec(&jac.j_fwd, f_dyn);
    let l1 = cache.cfg.bicep_len;
    let (m_elbow, j_elbow) = match model {
        DynamicsModel::PlatformLumped => (0.0, 0.0),
        DynamicsModel::CodoureyFull => {
            let mf = mass.effective_arm_pair_forearm_kg();
            (mf, mf * l1 * l1)
        }
    };
    let arm_grav_coeff = mass.gravity_mps2 * (mass.bicep_mass_kg * mass.bicep_com_m + m_elbow * l1);
    let j_eff = mass.bicep_inertia_kgm2 + j_elbow + reflected_inertia_kgm2;
    let mut torque_static_arm_nm = [0.0; 3];
    let mut torque_dynamic_arm_nm = [0.0; 3];
    let mut torque_total_nm = [0.0; 3];
    let mut torque_envelope_nm = [0.0; 3];
    for idx in 0..3 {
        let (Some(&th), Some(&thdd), Some(&tse), Some(&tde)) = (
            theta.get(idx),
            theta_dd.get(idx),
            torque_static_ee_nm.get(idx),
            torque_dynamic_ee_nm.get(idx),
        ) else {
            continue;
        };
        let tsa = -arm_grav_coeff * th.cos();
        let tda = j_eff * thdd;
        if let Some(s) = torque_static_arm_nm.get_mut(idx) {
            *s = tsa;
        }
        if let Some(s) = torque_dynamic_arm_nm.get_mut(idx) {
            *s = tda;
        }
        if let Some(s) = torque_total_nm.get_mut(idx) {
            *s = tse + tde + tsa + tda;
        }
        if let Some(s) = torque_envelope_nm.get_mut(idx) {
            *s = tse.abs() + tsa.abs() + tde.abs() + tda.abs();
        }
    }
    Ok(DeltaDynamicsSample {
        t: sample.t,
        theta,
        theta_dot,
        theta_dd,
        tcp_force_n: f_ee,
        forearm_pair_forces_n,
        torque_static_ee_nm,
        torque_dynamic_ee_nm,
        torque_static_arm_nm,
        torque_dynamic_arm_nm,
        torque_total_nm,
        torque_envelope_nm,
    })
}

pub fn evaluate_delta_trajectory(
    cache: &DeltaCache,
    mass: &DeltaMassProps,
    reflected_inertia_kgm2: f64,
    model: DynamicsModel,
    samples: &[TrajSample],
) -> Result<Vec<DeltaDynamicsSample>, ParallelError> {
    let mut out = Vec::with_capacity(samples.len());
    for s in samples {
        out.push(delta_inverse_dynamics(
            cache,
            mass,
            reflected_inertia_kgm2,
            model,
            s,
        )?);
    }
    Ok(out)
}

pub fn size_delta_actuator(
    dynamics: &[DeltaDynamicsSample],
    spec: &ActuatorSpec,
) -> Result<SizingResult, ParallelError> {
    if dynamics.is_empty() {
        return Err(ParallelError::InvalidTrajectory("empty dynamics trace"));
    }
    if spec.peak_torque_nm <= 0.0
        || spec.continuous_torque_nm <= 0.0
        || spec.max_output_rpm <= 0.0
        || spec.safety_factor <= 0.0
    {
        return Err(ParallelError::InvalidGeometry(
            "actuator ratings must be positive",
        ));
    }
    let mut peak_stat = 0.0_f64;
    let mut peak_dyn = 0.0_f64;
    let mut peak_speed_rad = 0.0_f64;
    let mut peak_accel = 0.0_f64;
    let mut peak_forearm = 0.0_f64;
    let mut peak_tcp = 0.0_f64;
    let mut sum_sq = [0.0_f64; 3];
    for d in dynamics {
        let tcp_mag = dot3(d.tcp_force_n, d.tcp_force_n).sqrt();
        if tcp_mag > peak_tcp {
            peak_tcp = tcp_mag;
        }
        let rows = d
            .torque_static_ee_nm
            .iter()
            .zip(d.torque_static_arm_nm.iter())
            .zip(d.torque_dynamic_ee_nm.iter())
            .zip(d.torque_dynamic_arm_nm.iter())
            .zip(d.torque_envelope_nm.iter())
            .zip(d.theta_dot.iter())
            .zip(d.theta_dd.iter())
            .zip(d.forearm_pair_forces_n.iter())
            .zip(sum_sq.iter_mut());
        for ((((((((&tse, &tsa), &tde), &tda), &env), &spd), &acc), &ff), sq) in rows {
            let tstat = tse.abs() + tsa.abs();
            let tdyn = tde.abs() + tda.abs();
            if tstat > peak_stat {
                peak_stat = tstat;
            }
            if tdyn > peak_dyn {
                peak_dyn = tdyn;
            }
            if spd.abs() > peak_speed_rad {
                peak_speed_rad = spd.abs();
            }
            if acc.abs() > peak_accel {
                peak_accel = acc.abs();
            }
            if ff.abs() > peak_forearm {
                peak_forearm = ff.abs();
            }
            *sq = env.mul_add(env, *sq);
        }
    }
    let count = u32::try_from(dynamics.len()).map_or(1.0, f64::from);
    let rms_torque_nm = sum_sq
        .iter()
        .map(|s| (s / count).sqrt())
        .fold(0.0_f64, f64::max);
    let peak_total_torque_nm = peak_stat + peak_dyn;
    let required_peak_torque_nm = spec.safety_factor * peak_total_torque_nm;
    let peak_speed_rpm = peak_speed_rad * RAD_TO_RPM;
    let peak_margin = spec.peak_torque_nm / required_peak_torque_nm.max(1e-12);
    let continuous_margin = spec.continuous_torque_nm / rms_torque_nm.max(1e-12);
    let speed_margin = spec.max_output_rpm / peak_speed_rpm.max(1e-12);
    let passes = required_peak_torque_nm <= spec.peak_torque_nm
        && rms_torque_nm <= spec.continuous_torque_nm
        && peak_speed_rpm <= spec.max_output_rpm;
    Ok(SizingResult {
        peak_static_torque_nm: peak_stat,
        peak_dynamic_torque_nm: peak_dyn,
        peak_total_torque_nm,
        required_peak_torque_nm,
        rms_torque_nm,
        peak_speed_rpm,
        peak_accel_rad_s2: peak_accel,
        peak_forearm_pair_force_n: peak_forearm,
        peak_tcp_force_n: peak_tcp,
        peak_margin,
        continuous_margin,
        speed_margin,
        passes,
    })
}
