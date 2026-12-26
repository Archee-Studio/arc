use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OilIsolation {
    Isolated,
    MissingOilRing,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ThermalProofReport {
    pub passed: bool,
    pub loss_power_w: f64,
    pub temp_rise_k: f64,
    pub oil_temp_c: f64,
    pub max_oil_c: f64,
    pub temp_margin_c: f64,
    pub temp_ok: bool,
    pub isolation_ok: bool,
    pub reason: Option<String>,
}

fn thermal_fail(ambient_c: f64, max_oil_c: f64, reason: &'static str) -> ThermalProofReport {
    ThermalProofReport {
        passed: false,
        loss_power_w: 0.0,
        temp_rise_k: 0.0,
        oil_temp_c: ambient_c,
        max_oil_c,
        temp_margin_c: 0.0,
        temp_ok: false,
        isolation_ok: false,
        reason: Some(reason.to_owned()),
    }
}

#[must_use]
pub fn prove_thermal_balance(
    input_power_kw: f64,
    efficiency: f64,
    surface_area_m2: f64,
    h_conv_w_m2k: f64,
    ambient_c: f64,
    max_oil_c: f64,
    isolation: OilIsolation,
) -> ThermalProofReport {
    let inputs = [
        input_power_kw,
        efficiency,
        surface_area_m2,
        h_conv_w_m2k,
        ambient_c,
        max_oil_c,
    ];
    if inputs.iter().any(|v| !v.is_finite()) {
        return thermal_fail(
            ambient_c,
            max_oil_c,
            "thermal balance inputs must be finite",
        );
    }
    if input_power_kw < 0.0 {
        return thermal_fail(ambient_c, max_oil_c, "input_power_kw must be non-negative");
    }
    if !(0.0..=1.0).contains(&efficiency) {
        return thermal_fail(ambient_c, max_oil_c, "efficiency must be within 0.0..=1.0");
    }
    if surface_area_m2 <= 0.0 || h_conv_w_m2k <= 0.0 {
        return thermal_fail(
            ambient_c,
            max_oil_c,
            "surface_area_m2 and h_conv_w_m2k must be positive",
        );
    }

    let loss_power_w = input_power_kw * (1.0 - efficiency) * 1000.0;
    let temp_rise_k = loss_power_w / (h_conv_w_m2k * surface_area_m2);
    let oil_temp_c = ambient_c + temp_rise_k;
    let temp_margin_c = max_oil_c - oil_temp_c;
    let temp_ok = oil_temp_c.is_finite() && oil_temp_c <= max_oil_c;
    let isolation_ok = isolation == OilIsolation::Isolated;

    let mut reasons = Vec::new();
    if !temp_ok {
        reasons.push(format!(
            "steady-state oil temp {oil_temp_c:.2} C > max {max_oil_c:.2} C"
        ));
    }
    if !isolation_ok {
        reasons.push(
            "oil-bath rotary stage with grease-lubricated supports lacks oil-slinger/ring isolation"
                .to_owned(),
        );
    }

    let passed = temp_ok && isolation_ok;
    let reason = if reasons.is_empty() {
        None
    } else {
        Some(reasons.join("; "))
    };

    ThermalProofReport {
        passed,
        loss_power_w,
        temp_rise_k,
        oil_temp_c,
        max_oil_c,
        temp_margin_c,
        temp_ok,
        isolation_ok,
        reason,
    }
}
