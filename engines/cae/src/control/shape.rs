use std::f64::consts::PI;

use serde::{Deserialize, Serialize};

use super::ControlError;
use super::feedback::TorqueMarginCheck;

const GRAVITY_M_S2: f64 = 9.806_65;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProfileSample {
    pub position: f64,
    pub velocity: f64,
    pub acceleration: f64,
    pub jerk: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MotionProfile {
    pub distance: f64,
    pub j_max: f64,
    pub t_j: f64,
    pub t_a: f64,
    pub t_v: f64,
    pub total_time_s: f64,
    pub peak_velocity: f64,
    pub peak_acceleration: f64,
}

impl MotionProfile {
    pub fn plan(distance: f64, v_max: f64, a_max: f64, j_max: f64) -> Result<Self, ControlError> {
        if !distance.is_finite()
            || distance < 0.0
            || !v_max.is_finite()
            || v_max <= 0.0
            || !a_max.is_finite()
            || a_max <= 0.0
            || !j_max.is_finite()
            || j_max <= 0.0
        {
            return Err(ControlError::InvalidParameter(
                "distance must be >= 0 and limits must be finite and positive",
            ));
        }
        if distance == 0.0 {
            return Ok(Self {
                distance: 0.0,
                j_max,
                t_j: 0.0,
                t_a: 0.0,
                t_v: 0.0,
                total_time_s: 0.0,
                peak_velocity: 0.0,
                peak_acceleration: 0.0,
            });
        }

        let v_ramp = a_max * a_max / j_max;
        let (t_j, t_a, t_v, peak_velocity, peak_acceleration) = if v_max >= v_ramp {
            let t_j_full = a_max / j_max;
            let t_a_full = (v_max - v_ramp) / a_max;
            let d_v = v_max * (2.0 * t_j_full + t_a_full);
            if distance >= d_v {
                let t_v = (distance - d_v) / v_max;
                (t_j_full, t_a_full, t_v, v_max, a_max)
            } else {
                let d_a = 2.0 * a_max * a_max * a_max / (j_max * j_max);
                if distance >= d_a {
                    let disc = t_j_full * t_j_full + 4.0 * distance / a_max;
                    let t_a = 0.5 * (disc.sqrt() - 3.0 * t_j_full);
                    let v_peak = a_max * (t_j_full + t_a);
                    (t_j_full, t_a.max(0.0), 0.0, v_peak, a_max)
                } else {
                    let t_j = (distance / (2.0 * j_max)).cbrt();
                    let a_peak = j_max * t_j;
                    let v_peak = j_max * t_j * t_j;
                    (t_j, 0.0, 0.0, v_peak, a_peak)
                }
            }
        } else {
            let t_j_v = (v_max / j_max).sqrt();
            let d_v = 2.0 * v_max * t_j_v;
            if distance >= d_v {
                let t_v = (distance - d_v) / v_max;
                let a_peak = j_max * t_j_v;
                (t_j_v, 0.0, t_v, v_max, a_peak)
            } else {
                let t_j = (distance / (2.0 * j_max)).cbrt();
                let a_peak = j_max * t_j;
                let v_peak = j_max * t_j * t_j;
                (t_j, 0.0, 0.0, v_peak, a_peak)
            }
        };

        let total_time_s = 4.0 * t_j + 2.0 * t_a + t_v;
        Ok(Self {
            distance,
            j_max,
            t_j,
            t_a,
            t_v,
            total_time_s,
            peak_velocity,
            peak_acceleration,
        })
    }

    pub fn sample(&self, t_raw: f64) -> ProfileSample {
        let t = t_raw.clamp(0.0, self.total_time_s);
        let j = self.j_max;
        let tj = self.t_j;
        let ta = self.t_a;
        let tv = self.t_v;

        let segs = [
            (tj, j),
            (ta, 0.0),
            (tj, -j),
            (tv, 0.0),
            (tj, -j),
            (ta, 0.0),
            (tj, j),
        ];

        let mut pos = 0.0;
        let mut vel = 0.0;
        let mut acc = 0.0;
        let mut rem = t;
        let mut active_jerk = 0.0;

        for (dur, j_seg) in segs {
            if rem <= 0.0 {
                break;
            }
            let dt = rem.min(dur);
            if dt > 0.0 {
                active_jerk = j_seg;
                pos += vel * dt + 0.5 * acc * dt * dt + (1.0 / 6.0) * j_seg * dt * dt * dt;
                vel += acc * dt + 0.5 * j_seg * dt * dt;
                acc += j_seg * dt;
                rem -= dt;
            }
        }

        ProfileSample {
            position: pos,
            velocity: vel,
            acceleration: acc,
            jerk: active_jerk,
        }
    }

    pub fn check_torque(
        &self,
        inertia_kg_m2: f64,
        tau_load_nm: f64,
        tau_peak_nm: f64,
    ) -> Result<TorqueMarginCheck, ControlError> {
        if !inertia_kg_m2.is_finite()
            || inertia_kg_m2 <= 0.0
            || !tau_load_nm.is_finite()
            || !tau_peak_nm.is_finite()
            || tau_peak_nm <= 0.0
        {
            return Err(ControlError::InvalidParameter(
                "inertia and peak torque must be positive and load torque finite",
            ));
        }
        let required_nm = inertia_kg_m2 * self.peak_acceleration + tau_load_nm.abs();
        let margin_nm = tau_peak_nm - required_nm;
        Ok(TorqueMarginCheck {
            required_nm,
            limit_nm: tau_peak_nm,
            margin_nm,
            utilization_pct: (required_nm / tau_peak_nm) * 100.0,
            passes: required_nm <= tau_peak_nm,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShaperKind {
    Zv,
    Zvd,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShaperImpulse {
    pub time_s: f64,
    pub amplitude: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InputShaper {
    pub kind: ShaperKind,
    pub omega_n_rad_s: f64,
    pub damping_ratio: f64,
    pub impulses: Vec<ShaperImpulse>,
}

impl InputShaper {
    pub fn design(
        kind: ShaperKind,
        omega_n_rad_s: f64,
        damping_ratio: f64,
    ) -> Result<Self, ControlError> {
        if !omega_n_rad_s.is_finite() || omega_n_rad_s <= 0.0 {
            return Err(ControlError::InvalidParameter(
                "natural frequency must be finite and positive",
            ));
        }
        if !damping_ratio.is_finite() || !(0.0..1.0).contains(&damping_ratio) {
            return Err(ControlError::InvalidParameter(
                "damping ratio must be in [0, 1)",
            ));
        }
        let root = (1.0 - damping_ratio * damping_ratio).sqrt();
        let omega_d = omega_n_rad_s * root;
        let k = (-damping_ratio * PI / root).exp();
        let t_half = PI / omega_d;
        let impulses = match kind {
            ShaperKind::Zv => {
                let denom = 1.0 + k;
                vec![
                    ShaperImpulse {
                        time_s: 0.0,
                        amplitude: 1.0 / denom,
                    },
                    ShaperImpulse {
                        time_s: t_half,
                        amplitude: k / denom,
                    },
                ]
            }
            ShaperKind::Zvd => {
                let denom = (1.0 + k) * (1.0 + k);
                vec![
                    ShaperImpulse {
                        time_s: 0.0,
                        amplitude: 1.0 / denom,
                    },
                    ShaperImpulse {
                        time_s: t_half,
                        amplitude: (2.0 * k) / denom,
                    },
                    ShaperImpulse {
                        time_s: 2.0 * t_half,
                        amplitude: (k * k) / denom,
                    },
                ]
            }
        };
        Ok(Self {
            kind,
            omega_n_rad_s,
            damping_ratio,
            impulses,
        })
    }

    pub fn from_modal_hz(
        kind: ShaperKind,
        frequency_hz: f64,
        damping_ratio: f64,
    ) -> Result<Self, ControlError> {
        if !frequency_hz.is_finite() || frequency_hz <= 0.0 {
            return Err(ControlError::InvalidParameter(
                "modal frequency in Hz must be positive",
            ));
        }
        Self::design(kind, 2.0 * PI * frequency_hz, damping_ratio)
    }

    pub fn residual_vibration(
        &self,
        omega_n_rad_s: f64,
        damping_ratio: f64,
    ) -> Result<f64, ControlError> {
        if !omega_n_rad_s.is_finite() || omega_n_rad_s <= 0.0 {
            return Err(ControlError::InvalidParameter(
                "natural frequency must be finite and positive",
            ));
        }
        if !damping_ratio.is_finite() || !(0.0..1.0).contains(&damping_ratio) {
            return Err(ControlError::InvalidParameter(
                "damping ratio must be in [0, 1)",
            ));
        }
        let omega_d = omega_n_rad_s * (1.0 - damping_ratio * damping_ratio).sqrt();
        let t_last = self.impulses.last().map_or(0.0, |imp| imp.time_s);
        let mut c_sum = 0.0;
        let mut s_sum = 0.0;
        for imp in &self.impulses {
            let decay = (damping_ratio * omega_n_rad_s * imp.time_s).exp();
            let phase = omega_d * imp.time_s;
            c_sum += imp.amplitude * decay * phase.cos();
            s_sum += imp.amplitude * decay * phase.sin();
        }
        let lead = (-damping_ratio * omega_n_rad_s * t_last).exp();
        Ok(lead * c_sum.hypot(s_sum))
    }

    pub fn amplitude_sum(&self) -> f64 {
        self.impulses.iter().map(|imp| imp.amplitude).sum()
    }

    pub fn convolve(&self, reference: &[f64], dt_s: f64) -> Result<Vec<f64>, ControlError> {
        if !dt_s.is_finite() || dt_s <= 0.0 {
            return Err(ControlError::InvalidParameter("dt_s must be positive"));
        }
        if reference.is_empty() {
            return Ok(Vec::new());
        }
        let t_last = self.impulses.last().map_or(0.0, |imp| imp.time_s);
        let mut extra = 0usize;
        while usize_to_f64(extra) * dt_s < t_last {
            extra = extra.saturating_add(1);
            if extra > 1_000_000 {
                return Err(ControlError::InvalidParameter(
                    "convolve output exceeds sample limit",
                ));
            }
        }
        let out_len = reference.len().saturating_add(extra);
        let first_val = reference.first().copied().unwrap_or(0.0);
        let last_val = reference.last().copied().unwrap_or(0.0);
        let mut out = vec![0.0; out_len];
        for (i, slot) in out.iter_mut().enumerate() {
            let t = usize_to_f64(i) * dt_s;
            let mut val = 0.0;
            for imp in &self.impulses {
                let ts = t - imp.time_s;
                let sample = if ts <= 0.0 {
                    first_val
                } else {
                    let pos = ts / dt_s;
                    let idx = floor_index_bounded(pos, reference.len());
                    if idx + 1 >= reference.len() {
                        last_val
                    } else {
                        let frac = (pos - usize_to_f64(idx)).clamp(0.0, 1.0);
                        let v0 = reference.get(idx).copied().unwrap_or(last_val);
                        let v1 = reference.get(idx + 1).copied().unwrap_or(last_val);
                        v0 + frac * (v1 - v0)
                    }
                };
                val += imp.amplitude * sample;
            }
            *slot = val;
        }
        Ok(out)
    }
}

fn usize_to_f64(value: usize) -> f64 {
    f64::from(u32::try_from(value).unwrap_or(u32::MAX))
}

fn floor_index_bounded(pos: f64, len: usize) -> usize {
    let last = len.saturating_sub(1);
    if pos >= usize_to_f64(last) {
        return last;
    }
    let mut lo = 0usize;
    let mut hi = last;
    while lo < hi {
        let mid = lo + (hi - lo).div_ceil(2);
        if usize_to_f64(mid) <= pos {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    lo
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PurePursuit {
    pub lookahead_m: f64,
    pub wheelbase_m: f64,
    pub max_steering_rad: f64,
    pub friction_mu: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PursuitCommand {
    pub curvature_inv_m: f64,
    pub steering_rad: f64,
    pub lateral_accel_m_s2: f64,
    pub grip_limit_m_s2: f64,
    pub passes_steering: bool,
    pub passes_grip: bool,
    pub passes: bool,
}

impl PurePursuit {
    pub fn compute(
        &self,
        target_x_m: f64,
        target_y_m: f64,
        speed_m_s: f64,
    ) -> Result<PursuitCommand, ControlError> {
        if !self.lookahead_m.is_finite()
            || self.lookahead_m <= 0.0
            || !self.wheelbase_m.is_finite()
            || self.wheelbase_m <= 0.0
            || !self.max_steering_rad.is_finite()
            || self.max_steering_rad <= 0.0
            || self.max_steering_rad >= 0.5 * PI
            || !self.friction_mu.is_finite()
            || self.friction_mu <= 0.0
            || !target_x_m.is_finite()
            || !target_y_m.is_finite()
            || !speed_m_s.is_finite()
            || speed_m_s < 0.0
        {
            return Err(ControlError::InvalidParameter(
                "pure pursuit parameters must be finite and within physical bounds",
            ));
        }
        let curvature_inv_m = (2.0 * target_y_m) / (self.lookahead_m * self.lookahead_m);
        let steering_rad = (self.wheelbase_m * curvature_inv_m).atan();
        let lateral_accel_m_s2 = speed_m_s * speed_m_s * curvature_inv_m.abs();
        let grip_limit_m_s2 = self.friction_mu * GRAVITY_M_S2;
        let passes_steering = steering_rad.abs() <= self.max_steering_rad;
        let passes_grip = lateral_accel_m_s2 <= grip_limit_m_s2;
        Ok(PursuitCommand {
            curvature_inv_m,
            steering_rad,
            lateral_accel_m_s2,
            grip_limit_m_s2,
            passes_steering,
            passes_grip,
            passes: passes_steering && passes_grip,
        })
    }
}
