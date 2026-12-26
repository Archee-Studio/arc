use std::f64::consts::PI;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FitTorqueReport {
    pub passed: bool,
    pub contact_pressure_mpa: f64,
    pub hub_hoop_stress_mpa: f64,
    pub torque_capacity_nm: f64,
    pub required_torque_nm: f64,
    pub margin_nm: f64,
    pub safety_factor: f64,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ThermalPlayReport {
    pub passed: bool,
    pub thermal_expansion_mm: f64,
    pub axial_play_mm: f64,
    pub margin_mm: f64,
    pub reason: Option<String>,
}

fn fit_fail(torque_nm: f64, reason: &'static str) -> FitTorqueReport {
    FitTorqueReport {
        passed: false,
        contact_pressure_mpa: 0.0,
        hub_hoop_stress_mpa: 0.0,
        torque_capacity_nm: 0.0,
        required_torque_nm: torque_nm,
        margin_nm: -torque_nm,
        safety_factor: 0.0,
        reason: Some(reason.to_owned()),
    }
}

#[must_use]
pub fn prove_interference_fit(
    d_mm: f64,
    len_mm: f64,
    min_interference_um: f64,
    mu: f64,
    e_mpa: f64,
    hub_od_mm: f64,
    torque_nm: f64,
) -> FitTorqueReport {
    let inputs = [
        d_mm,
        len_mm,
        min_interference_um,
        mu,
        e_mpa,
        hub_od_mm,
        torque_nm,
    ];
    if inputs.iter().any(|v| !v.is_finite()) {
        return fit_fail(torque_nm, "interference fit inputs must be finite");
    }
    if d_mm <= 0.0 || len_mm <= 0.0 || e_mpa <= 0.0 {
        return fit_fail(torque_nm, "d_mm, len_mm, and e_mpa must be positive");
    }
    if hub_od_mm <= d_mm {
        return fit_fail(torque_nm, "hub_od_mm must be greater than d_mm");
    }
    if min_interference_um < 0.0 || mu < 0.0 || torque_nm < 0.0 {
        return fit_fail(
            torque_nm,
            "min_interference_um, mu, and torque_nm must be non-negative",
        );
    }

    let delta_mm = min_interference_um * 1e-3;
    let ratio = d_mm / hub_od_mm;
    let ratio2 = ratio * ratio;
    let one_minus_r2 = (hub_od_mm - d_mm) * (hub_od_mm + d_mm) / (hub_od_mm * hub_od_mm);
    let radial_scale = e_mpa * delta_mm / (2.0 * d_mm);
    let contact_pressure_mpa = radial_scale * one_minus_r2;
    let hub_hoop_stress_mpa = radial_scale * (1.0 + ratio2);

    let area_mm2 = PI * d_mm * len_mm;
    let normal_force_n = contact_pressure_mpa * area_mm2;
    let friction_force_n = mu * normal_force_n;
    let torque_capacity_nm = friction_force_n * (d_mm * 0.5) * 1e-3;
    let margin_nm = torque_capacity_nm - torque_nm;
    let safety_factor = if torque_nm > 0.0 {
        torque_capacity_nm / torque_nm
    } else {
        f64::INFINITY
    };
    let passed = torque_capacity_nm.is_finite() && torque_capacity_nm >= torque_nm;
    let reason = if passed {
        None
    } else {
        Some(format!(
            "torque capacity {torque_capacity_nm:.2} N*m < required {torque_nm:.2} N*m at min interference {min_interference_um:.2} um"
        ))
    };

    FitTorqueReport {
        passed,
        contact_pressure_mpa,
        hub_hoop_stress_mpa,
        torque_capacity_nm,
        required_torque_nm: torque_nm,
        margin_nm,
        safety_factor,
        reason,
    }
}

#[must_use]
pub fn prove_thermal_play(
    span_mm: f64,
    alpha_per_k: f64,
    delta_t_k: f64,
    axial_play_mm: f64,
) -> ThermalPlayReport {
    let inputs = [span_mm, alpha_per_k, delta_t_k, axial_play_mm];
    if inputs.iter().any(|v| !v.is_finite()) {
        return ThermalPlayReport {
            passed: false,
            thermal_expansion_mm: f64::NAN,
            axial_play_mm,
            margin_mm: f64::NAN,
            reason: Some("thermal play inputs must be finite".to_owned()),
        };
    }
    if span_mm <= 0.0 || alpha_per_k < 0.0 || axial_play_mm < 0.0 {
        return ThermalPlayReport {
            passed: false,
            thermal_expansion_mm: f64::NAN,
            axial_play_mm,
            margin_mm: f64::NAN,
            reason: Some(
                "span_mm must be positive and alpha_per_k, axial_play_mm non-negative".to_owned(),
            ),
        };
    }

    let thermal_expansion_mm = alpha_per_k * span_mm * delta_t_k;
    let margin_mm = axial_play_mm - thermal_expansion_mm;
    let passed = margin_mm.is_finite() && margin_mm > 0.0;
    let reason = if passed {
        None
    } else {
        Some(format!(
            "axial play {axial_play_mm:.4} mm <= thermal expansion {thermal_expansion_mm:.4} mm"
        ))
    };

    ThermalPlayReport {
        passed,
        thermal_expansion_mm,
        axial_play_mm,
        margin_mm,
        reason,
    }
}
