use std::f64::consts::PI;

use serde::{Deserialize, Serialize};

use super::ControlError;

const MIN_BW_RATIO: f64 = 5.0;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BangBang {
    pub setpoint: f64,
    pub hysteresis: f64,
    pub high: f64,
    pub low: f64,
    state_high: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BangBangCheck {
    pub ripple_amplitude: f64,
    pub period_s: f64,
    pub switching_hz: f64,
    pub passes_ripple: bool,
    pub passes_rate: bool,
    pub passes: bool,
}

impl BangBang {
    pub fn new(setpoint: f64, hysteresis: f64, high: f64, low: f64) -> Result<Self, ControlError> {
        if !setpoint.is_finite() || !hysteresis.is_finite() || !high.is_finite() || !low.is_finite()
        {
            return Err(ControlError::InvalidParameter(
                "bang-bang parameters must be finite",
            ));
        }
        if hysteresis <= 0.0 {
            return Err(ControlError::InvalidParameter(
                "hysteresis band must be positive",
            ));
        }
        if high < low {
            return Err(ControlError::InvalidParameter("high output must be >= low"));
        }
        Ok(Self {
            setpoint,
            hysteresis,
            high,
            low,
            state_high: false,
        })
    }

    pub fn step(&mut self, measurement: f64) -> f64 {
        let half = 0.5 * self.hysteresis;
        if measurement < self.setpoint - half {
            self.state_high = true;
        } else if measurement > self.setpoint + half {
            self.state_high = false;
        }
        if self.state_high { self.high } else { self.low }
    }

    pub fn check_limit_cycle(
        &self,
        rise_rate: f64,
        fall_rate: f64,
        max_ripple: f64,
        max_switching_hz: f64,
    ) -> Result<BangBangCheck, ControlError> {
        if !rise_rate.is_finite()
            || rise_rate <= 0.0
            || !fall_rate.is_finite()
            || fall_rate <= 0.0
            || !max_ripple.is_finite()
            || max_ripple < 0.0
            || !max_switching_hz.is_finite()
            || max_switching_hz <= 0.0
        {
            return Err(ControlError::InvalidParameter(
                "limit-cycle rates and limits must be finite and positive",
            ));
        }
        let period_s = self.hysteresis / rise_rate + self.hysteresis / fall_rate;
        let switching_hz = 1.0 / period_s;
        let ripple_amplitude = self.hysteresis;
        let passes_ripple = ripple_amplitude <= max_ripple;
        let passes_rate = switching_hz <= max_switching_hz;
        Ok(BangBangCheck {
            ripple_amplitude,
            period_s,
            switching_hz,
            passes_ripple,
            passes_rate,
            passes: passes_ripple && passes_rate,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PidOutput {
    pub total: f64,
    pub p: f64,
    pub i: f64,
    pub d: f64,
    pub ff: f64,
    pub gravity: f64,
    pub unsaturated: f64,
    pub saturated: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SecondOrderMetrics {
    pub omega_n_rad_s: f64,
    pub natural_hz: f64,
    pub damping_ratio: f64,
    pub overshoot_pct: f64,
    pub settling_time_2pct_s: f64,
    pub stable: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TorqueMarginCheck {
    pub required_nm: f64,
    pub limit_nm: f64,
    pub margin_nm: f64,
    pub utilization_pct: f64,
    pub passes: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PidController {
    pub kp: f64,
    pub ki: f64,
    pub kd: f64,
    pub ff_gain: f64,
    pub derivative_tau_s: f64,
    pub integral_min: f64,
    pub integral_max: f64,
    pub output_min: f64,
    pub output_max: f64,
    integral: f64,
    prev_error: f64,
    deriv_filtered: f64,
    initialized: bool,
}

impl PidController {
    pub fn new(
        kp: f64,
        ki: f64,
        kd: f64,
        ff_gain: f64,
        derivative_tau_s: f64,
        integral_limits: (f64, f64),
        output_limits: (f64, f64),
    ) -> Result<Self, ControlError> {
        let (integral_min, integral_max) = integral_limits;
        let (output_min, output_max) = output_limits;
        for val in [
            kp,
            ki,
            kd,
            ff_gain,
            derivative_tau_s,
            integral_min,
            integral_max,
            output_min,
            output_max,
        ] {
            if !val.is_finite() {
                return Err(ControlError::InvalidParameter("PID values must be finite"));
            }
        }
        if kp < 0.0 || ki < 0.0 || kd < 0.0 || derivative_tau_s < 0.0 {
            return Err(ControlError::InvalidParameter(
                "PID gains and derivative filter time must be non-negative",
            ));
        }
        if integral_min > integral_max || output_min > output_max {
            return Err(ControlError::InvalidParameter(
                "limits must satisfy min <= max",
            ));
        }
        Ok(Self {
            kp,
            ki,
            kd,
            ff_gain,
            derivative_tau_s,
            integral_min,
            integral_max,
            output_min,
            output_max,
            integral: 0.0,
            prev_error: 0.0,
            deriv_filtered: 0.0,
            initialized: false,
        })
    }

    pub fn reset(&mut self) {
        self.integral = 0.0;
        self.prev_error = 0.0;
        self.deriv_filtered = 0.0;
        self.initialized = false;
    }

    pub fn integral_state(&self) -> f64 {
        self.integral
    }

    pub fn step(
        &mut self,
        setpoint: f64,
        measurement: f64,
        dt_s: f64,
        ff_ref: f64,
        gravity_torque: f64,
    ) -> Result<PidOutput, ControlError> {
        if !dt_s.is_finite() || dt_s <= 0.0 {
            return Err(ControlError::InvalidParameter("dt_s must be positive"));
        }
        if !setpoint.is_finite()
            || !measurement.is_finite()
            || !ff_ref.is_finite()
            || !gravity_torque.is_finite()
        {
            return Err(ControlError::InvalidParameter("PID inputs must be finite"));
        }
        let error = setpoint - measurement;
        let p = self.kp * error;
        let raw_deriv = if self.initialized {
            (error - self.prev_error) / dt_s
        } else {
            0.0
        };
        let deriv = if self.derivative_tau_s > 0.0 {
            let alpha = dt_s / (self.derivative_tau_s + dt_s);
            self.deriv_filtered + alpha * (raw_deriv - self.deriv_filtered)
        } else {
            raw_deriv
        };
        self.deriv_filtered = deriv;
        let d = self.kd * deriv;
        let ff = self.ff_gain * ff_ref;

        let candidate_integral =
            (self.integral + error * dt_s).clamp(self.integral_min, self.integral_max);
        let candidate_total = p + self.ki * candidate_integral + d + ff + gravity_torque;
        let blocks_windup = (candidate_total > self.output_max && error > 0.0)
            || (candidate_total < self.output_min && error < 0.0);
        if !blocks_windup {
            self.integral = candidate_integral;
        }
        let i = self.ki * self.integral;
        let unsaturated = p + i + d + ff + gravity_torque;
        let total = unsaturated.clamp(self.output_min, self.output_max);
        let saturated = (total - unsaturated).abs() > 1e-12;
        self.prev_error = error;
        self.initialized = true;
        Ok(PidOutput {
            total,
            p,
            i,
            d,
            ff,
            gravity: gravity_torque,
            unsaturated,
            saturated,
        })
    }

    pub fn analyze_second_order(
        inertia_kg_m2: f64,
        viscous_damping: f64,
        kp: f64,
        kd: f64,
    ) -> Result<SecondOrderMetrics, ControlError> {
        if !inertia_kg_m2.is_finite()
            || inertia_kg_m2 <= 0.0
            || !viscous_damping.is_finite()
            || !kp.is_finite()
            || !kd.is_finite()
        {
            return Err(ControlError::InvalidParameter(
                "inertia must be positive and gains must be finite",
            ));
        }
        if kp <= 0.0 {
            return Err(ControlError::InvalidParameter("kp must be positive"));
        }
        let omega_n = (kp / inertia_kg_m2).sqrt();
        let damping_ratio = (viscous_damping + kd) / (2.0 * (inertia_kg_m2 * kp).sqrt());
        let stable = damping_ratio > 0.0;
        let overshoot_pct = if damping_ratio > 0.0 && damping_ratio < 1.0 {
            100.0 * (-PI * damping_ratio / (1.0 - damping_ratio * damping_ratio).sqrt()).exp()
        } else {
            0.0
        };
        let settling_time_2pct_s = if stable {
            4.0 / (damping_ratio * omega_n)
        } else {
            f64::INFINITY
        };
        Ok(SecondOrderMetrics {
            omega_n_rad_s: omega_n,
            natural_hz: omega_n / (2.0 * PI),
            damping_ratio,
            overshoot_pct,
            settling_time_2pct_s,
            stable,
        })
    }

    pub fn steady_state_error_step(
        kp: f64,
        ki: f64,
        load_disturbance: f64,
    ) -> Result<f64, ControlError> {
        if !kp.is_finite()
            || kp <= 0.0
            || !ki.is_finite()
            || ki < 0.0
            || !load_disturbance.is_finite()
        {
            return Err(ControlError::InvalidParameter(
                "kp must be positive, ki non-negative, and disturbance finite",
            ));
        }
        if ki > 0.0 {
            Ok(0.0)
        } else {
            Ok(load_disturbance / kp)
        }
    }

    pub fn check_peak_torque(
        tau_gravity: f64,
        tau_ff: f64,
        tau_pid: f64,
        tau_motor_peak: f64,
    ) -> Result<TorqueMarginCheck, ControlError> {
        if !tau_gravity.is_finite()
            || !tau_ff.is_finite()
            || !tau_pid.is_finite()
            || !tau_motor_peak.is_finite()
            || tau_motor_peak <= 0.0
        {
            return Err(ControlError::InvalidParameter(
                "torque terms must be finite and motor peak torque positive",
            ));
        }
        let required_nm = (tau_gravity + tau_ff + tau_pid).abs();
        let margin_nm = tau_motor_peak - required_nm;
        Ok(TorqueMarginCheck {
            required_nm,
            limit_nm: tau_motor_peak,
            margin_nm,
            utilization_pct: (required_nm / tau_motor_peak) * 100.0,
            passes: required_nm <= tau_motor_peak,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CascadedLoop {
    pub current_bw_hz: f64,
    pub velocity_bw_hz: f64,
    pub position_bw_hz: f64,
    pub resistance_ohm: f64,
    pub inductance_h: f64,
    pub viscous_damping: f64,
    pub inertia_kg_m2: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CascadedCheck {
    pub electrical_pole_hz: f64,
    pub mechanical_pole_hz: f64,
    pub current_to_vel_ratio: f64,
    pub vel_to_pos_ratio: f64,
    pub passes_current_vel: bool,
    pub passes_vel_pos: bool,
    pub passes_electrical_pole: bool,
}

impl CascadedCheck {
    pub const fn passes(&self) -> bool {
        self.passes_current_vel && self.passes_vel_pos && self.passes_electrical_pole
    }
}

impl CascadedLoop {
    pub fn verify(&self) -> Result<CascadedCheck, ControlError> {
        for val in [
            self.current_bw_hz,
            self.velocity_bw_hz,
            self.position_bw_hz,
            self.resistance_ohm,
            self.inductance_h,
            self.inertia_kg_m2,
        ] {
            if !val.is_finite() || val <= 0.0 {
                return Err(ControlError::InvalidParameter(
                    "cascaded loop parameters must be finite and positive",
                ));
            }
        }
        if !self.viscous_damping.is_finite() || self.viscous_damping < 0.0 {
            return Err(ControlError::InvalidParameter(
                "viscous damping must be finite and non-negative",
            ));
        }
        let electrical_pole_hz = self.resistance_ohm / (2.0 * PI * self.inductance_h);
        let mechanical_pole_hz = self.viscous_damping / (2.0 * PI * self.inertia_kg_m2);
        let current_to_vel_ratio = self.current_bw_hz / self.velocity_bw_hz;
        let vel_to_pos_ratio = self.velocity_bw_hz / self.position_bw_hz;
        let passes_current_vel = current_to_vel_ratio >= MIN_BW_RATIO;
        let passes_vel_pos = vel_to_pos_ratio >= MIN_BW_RATIO;
        let passes_electrical_pole = electrical_pole_hz > mechanical_pole_hz;
        Ok(CascadedCheck {
            electrical_pole_hz,
            mechanical_pole_hz,
            current_to_vel_ratio,
            vel_to_pos_ratio,
            passes_current_vel,
            passes_vel_pos,
            passes_electrical_pole,
        })
    }
}
