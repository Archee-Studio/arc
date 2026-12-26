use core::f64::consts::PI;

use serde::{Deserialize, Serialize};

use crate::error::CfdError;

pub const STD_ATM_PA: f64 = 101_325.0;
pub const STD_GRAVITY_M_S2: f64 = 9.806_65;
pub const ISO6358_REF_TEMP_K: f64 = 293.15;
pub const ISO6358_REF_DENSITY_KG_M3: f64 = 1.185;
pub const AIR_GAMMA: f64 = 1.4;
pub const AIR_GAS_CONSTANT_J_KG_K: f64 = 287.058;

const EPS: f64 = 1e-12;
const DEFAULT_CURVE_STEPS: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SizingStatus {
    Pass,
    Fail,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CupOrientation {
    HorizontalSurface,
    VerticalSurface,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SuctionCupSpec {
    pub cup_count: u32,
    pub effective_diameter_m: f64,
    pub vacuum_pa: f64,
    pub friction_mu: f64,
    pub safety_factor: f64,
}

impl SuctionCupSpec {
    pub fn effective_area_m2(&self) -> Result<f64, CfdError> {
        ensure_pos("effective_diameter_m", self.effective_diameter_m)?;
        Ok(0.25 * PI * self.effective_diameter_m * self.effective_diameter_m)
    }

    pub fn total_area_m2(&self) -> Result<f64, CfdError> {
        if self.cup_count == 0 {
            return Err(CfdError::Validation("cup_count must be >= 1".to_owned()));
        }
        Ok(self.effective_area_m2()? * f64::from(self.cup_count))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SuctionLoad {
    pub mass_kg: f64,
    pub accel_x_m_s2: f64,
    pub accel_y_m_s2: f64,
    pub accel_z_m_s2: f64,
    pub gravity_m_s2: f64,
    pub orientation: CupOrientation,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SuctionResult {
    pub effective_area_per_cup_m2: f64,
    pub total_area_m2: f64,
    pub theoretical_normal_n: f64,
    pub theoretical_shear_n: f64,
    pub normal_demand_n: f64,
    pub shear_demand_n: f64,
    pub required_total_normal_n: f64,
    pub achieved_safety_factor: f64,
    pub margin_ratio: f64,
    pub required_vacuum_pa: f64,
    pub required_cup_diameter_m: f64,
    pub min_cup_count: u32,
    pub status: SizingStatus,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GasProcess {
    Isothermal,
    Polytropic { exponent: f64 },
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct CurvePoint {
    pub vacuum_pa: f64,
    pub suction_flow_m3_s: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VenturiSpec {
    pub model: String,
    pub nozzle_mm: f64,
    pub supply_pressure_pa: f64,
    pub max_vacuum_pa: f64,
    pub peak_suction_m3_s: f64,
    pub air_consumption_m3_s: f64,
    pub curve_points: Vec<CurvePoint>,
}

impl VenturiSpec {
    #[must_use]
    pub fn festo_vn10_h() -> Self {
        Self {
            model: "VN-10-H".to_owned(),
            nozzle_mm: 0.95,
            supply_pressure_pa: 600_000.0,
            max_vacuum_pa: 86_000.0,
            peak_suction_m3_s: 5.50e-4,
            air_consumption_m3_s: 7.50e-4,
            curve_points: vec![
                CurvePoint {
                    vacuum_pa: 0.0,
                    suction_flow_m3_s: 5.50e-4,
                },
                CurvePoint {
                    vacuum_pa: 20_000.0,
                    suction_flow_m3_s: 4.35e-4,
                },
                CurvePoint {
                    vacuum_pa: 40_000.0,
                    suction_flow_m3_s: 3.10e-4,
                },
                CurvePoint {
                    vacuum_pa: 60_000.0,
                    suction_flow_m3_s: 1.75e-4,
                },
                CurvePoint {
                    vacuum_pa: 75_000.0,
                    suction_flow_m3_s: 7.20e-5,
                },
                CurvePoint {
                    vacuum_pa: 86_000.0,
                    suction_flow_m3_s: 0.0,
                },
            ],
        }
    }

    #[must_use]
    pub fn festo_vn14_h() -> Self {
        Self {
            model: "VN-14-H".to_owned(),
            nozzle_mm: 1.4,
            supply_pressure_pa: 600_000.0,
            max_vacuum_pa: 88_000.0,
            peak_suction_m3_s: 1.13e-3,
            air_consumption_m3_s: 1.63e-3,
            curve_points: vec![
                CurvePoint {
                    vacuum_pa: 0.0,
                    suction_flow_m3_s: 1.13e-3,
                },
                CurvePoint {
                    vacuum_pa: 20_000.0,
                    suction_flow_m3_s: 9.00e-4,
                },
                CurvePoint {
                    vacuum_pa: 40_000.0,
                    suction_flow_m3_s: 6.45e-4,
                },
                CurvePoint {
                    vacuum_pa: 60_000.0,
                    suction_flow_m3_s: 3.70e-4,
                },
                CurvePoint {
                    vacuum_pa: 78_000.0,
                    suction_flow_m3_s: 1.30e-4,
                },
                CurvePoint {
                    vacuum_pa: 88_000.0,
                    suction_flow_m3_s: 0.0,
                },
            ],
        }
    }

    pub fn suction_flow_at(&self, vacuum_pa: f64) -> Result<f64, CfdError> {
        ensure_finite("vacuum_pa", vacuum_pa)?;
        if vacuum_pa < 0.0 {
            return Err(CfdError::Validation("vacuum_pa must be >= 0".to_owned()));
        }
        if self.max_vacuum_pa <= 0.0 || !self.max_vacuum_pa.is_finite() {
            return Err(CfdError::Validation(
                "max_vacuum_pa must be positive and finite".to_owned(),
            ));
        }
        if vacuum_pa >= self.max_vacuum_pa {
            return Ok(0.0);
        }
        if self.curve_points.len() >= 2 {
            return interpolate_curve(&self.curve_points, vacuum_pa);
        }
        Ok((self.peak_suction_m3_s * (1.0 - vacuum_pa / self.max_vacuum_pa)).max(0.0))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct EvacuationInput {
    pub volume_m3: f64,
    pub target_vacuum_pa: f64,
    pub ambient_pa: f64,
    pub effective_flow_m3_s: f64,
    pub process: GasProcess,
    pub curve_steps: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct EvacuationResult {
    pub process_exponent: f64,
    pub analytical_time_s: f64,
    pub curve_time_s: f64,
    pub analytical_air_m3: f64,
    pub curve_air_m3: f64,
    pub specific_air_ratio: f64,
    pub target_pressure_ratio: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct LeakTestInput {
    pub initial_vacuum_pa: f64,
    pub final_vacuum_pa: f64,
    pub hold_time_s: f64,
    pub max_allowed_drop_pa: f64,
    pub system_volume_m3: f64,
    pub ambient_pa: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct LeakTestResult {
    pub pressure_drop_pa: f64,
    pub decay_rate_pa_s: f64,
    pub equiv_leak_flow_m3_s: f64,
    pub time_to_half_vacuum_s: f64,
    pub margin_pa: f64,
    pub status: SizingStatus,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FlowRegime {
    Zero,
    Choked,
    Subsonic,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Iso6358Input {
    pub sonic_conductance_m3_s_pa: f64,
    pub critical_ratio_b: f64,
    pub upstream_pa: f64,
    pub downstream_pa: f64,
    pub upstream_temp_k: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Iso6358Result {
    pub regime: FlowRegime,
    pub pressure_ratio: f64,
    pub standard_vol_flow_m3_s: f64,
    pub mass_flow_kg_s: f64,
}

fn ensure_finite(name: &str, value: f64) -> Result<(), CfdError> {
    if !value.is_finite() {
        return Err(CfdError::Validation(format!("{name} must be finite")));
    }
    Ok(())
}

fn ensure_pos(name: &str, value: f64) -> Result<(), CfdError> {
    ensure_finite(name, value)?;
    if value <= 0.0 {
        return Err(CfdError::Validation(format!("{name} must be > 0")));
    }
    Ok(())
}

fn ensure_nonneg(name: &str, value: f64) -> Result<(), CfdError> {
    ensure_finite(name, value)?;
    if value < 0.0 {
        return Err(CfdError::Validation(format!("{name} must be >= 0")));
    }
    Ok(())
}

fn validate_suction(spec: &SuctionCupSpec, load: &SuctionLoad) -> Result<f64, CfdError> {
    ensure_pos("vacuum_pa", spec.vacuum_pa)?;
    ensure_pos("friction_mu", spec.friction_mu)?;
    ensure_pos("safety_factor", spec.safety_factor)?;
    ensure_nonneg("mass_kg", load.mass_kg)?;
    ensure_nonneg("gravity_m_s2", load.gravity_m_s2)?;
    ensure_finite("accel_x_m_s2", load.accel_x_m_s2)?;
    ensure_finite("accel_y_m_s2", load.accel_y_m_s2)?;
    ensure_finite("accel_z_m_s2", load.accel_z_m_s2)?;
    spec.effective_area_m2()
}

fn cup_count_from_ratio(ratio: f64) -> u32 {
    if !ratio.is_finite() || ratio <= 0.0 {
        return 0;
    }
    let ceiled = ratio.ceil();
    if ceiled >= f64::from(u32::MAX) {
        return u32::MAX;
    }
    let mut low: u32 = 1;
    let mut high: u32 = 1;
    while f64::from(high) < ceiled && high < u32::MAX {
        high = high.saturating_mul(2);
    }
    while low < high {
        let mid = low + (high - low) / 2;
        if f64::from(mid) >= ceiled {
            high = mid;
        } else {
            low = mid + 1;
        }
    }
    low
}

pub fn size_suction_cups(
    spec: &SuctionCupSpec,
    load: &SuctionLoad,
) -> Result<SuctionResult, CfdError> {
    let area_cup = validate_suction(spec, load)?;
    let total_area = spec.total_area_m2()?;
    let th_normal = total_area * spec.vacuum_pa;
    let th_shear = th_normal * spec.friction_mu;
    let (normal_demand, shear_demand) = match load.orientation {
        CupOrientation::HorizontalSurface => {
            let n_acc = (load.gravity_m_s2 + load.accel_z_m_s2).max(0.0);
            let t_acc = load.accel_x_m_s2.hypot(load.accel_y_m_s2);
            (load.mass_kg * n_acc, load.mass_kg * t_acc)
        }
        CupOrientation::VerticalSurface => {
            let n_acc = load.accel_x_m_s2.abs();
            let t_acc = load
                .accel_y_m_s2
                .hypot((load.gravity_m_s2 + load.accel_z_m_s2).max(0.0));
            (load.mass_kg * n_acc, load.mass_kg * t_acc)
        }
    };
    let unfactored_equiv = normal_demand + shear_demand / spec.friction_mu;
    let required_total = unfactored_equiv * spec.safety_factor;
    let achieved_sf = if unfactored_equiv <= EPS {
        f64::INFINITY
    } else {
        th_normal / unfactored_equiv
    };
    let margin_ratio = if required_total <= EPS {
        f64::INFINITY
    } else {
        th_normal / required_total
    };
    let required_vacuum_pa = required_total / total_area;
    let req_area_per_cup = required_total / (f64::from(spec.cup_count) * spec.vacuum_pa);
    let required_cup_diameter_m = (4.0 * req_area_per_cup / PI).sqrt();
    let single_cup_force = area_cup * spec.vacuum_pa;
    let min_cup_count = cup_count_from_ratio(required_total / single_cup_force);
    let status = if th_normal + EPS >= required_total {
        SizingStatus::Pass
    } else {
        SizingStatus::Fail
    };
    Ok(SuctionResult {
        effective_area_per_cup_m2: area_cup,
        total_area_m2: total_area,
        theoretical_normal_n: th_normal,
        theoretical_shear_n: th_shear,
        normal_demand_n: normal_demand,
        shear_demand_n: shear_demand,
        required_total_normal_n: required_total,
        achieved_safety_factor: achieved_sf,
        margin_ratio,
        required_vacuum_pa,
        required_cup_diameter_m,
        min_cup_count,
        status,
    })
}

fn interpolate_curve(points: &[CurvePoint], vacuum_pa: f64) -> Result<f64, CfdError> {
    let first = points
        .first()
        .ok_or_else(|| CfdError::Validation("curve_points is empty".to_owned()))?;
    if vacuum_pa <= first.vacuum_pa {
        return Ok(first.suction_flow_m3_s.max(0.0));
    }
    for window in points.windows(2) {
        let Some(p0) = window.first() else {
            continue;
        };
        let Some(p1) = window.get(1) else {
            continue;
        };
        if p1.vacuum_pa <= p0.vacuum_pa {
            return Err(CfdError::Validation(
                "curve_points vacuum_pa must be strictly increasing".to_owned(),
            ));
        }
        if vacuum_pa <= p1.vacuum_pa {
            let t = (vacuum_pa - p0.vacuum_pa) / (p1.vacuum_pa - p0.vacuum_pa);
            let q = p0.suction_flow_m3_s + t * (p1.suction_flow_m3_s - p0.suction_flow_m3_s);
            return Ok(q.max(0.0));
        }
    }
    Ok(0.0)
}

fn process_exponent(process: GasProcess) -> Result<f64, CfdError> {
    match process {
        GasProcess::Isothermal => Ok(1.0),
        GasProcess::Polytropic { exponent } => {
            ensure_pos("exponent", exponent)?;
            if !(1.0..=1.67).contains(&exponent) {
                return Err(CfdError::Validation(
                    "polytropic exponent must be in [1.0, 1.67]".to_owned(),
                ));
            }
            Ok(exponent)
        }
    }
}

fn integrate_venturi_curve(
    spec: &VenturiSpec,
    input: &EvacuationInput,
    gamma: f64,
) -> Result<f64, CfdError> {
    let steps = if input.curve_steps == 0 {
        DEFAULT_CURVE_STEPS
    } else {
        input.curve_steps
    };
    let steps_f = u32::try_from(steps)
        .map(f64::from)
        .map_err(|err| CfdError::Validation(format!("curve_steps exceeds u32::MAX: {err}")))?;
    let dp = input.target_vacuum_pa / steps_f;
    let mut sum = 0.0;
    for i in 0..=steps {
        let i_f = u32::try_from(i)
            .map(f64::from)
            .map_err(|err| CfdError::Validation(format!("curve_steps exceeds u32::MAX: {err}")))?;
        let vac = i_f * dp;
        let abs_p = input.ambient_pa - vac;
        let q = spec.suction_flow_at(vac)?;
        if q <= EPS {
            return Err(CfdError::Validation(
                "target_vacuum_pa reaches zero venturi suction flow".to_owned(),
            ));
        }
        let integrand = 1.0 / (abs_p * q);
        let weight = if i == 0 || i == steps { 0.5 } else { 1.0 };
        sum += weight * integrand;
    }
    Ok((input.volume_m3 / gamma) * sum * dp)
}

pub fn evacuation_time(
    venturi: &VenturiSpec,
    input: &EvacuationInput,
) -> Result<EvacuationResult, CfdError> {
    ensure_pos("volume_m3", input.volume_m3)?;
    ensure_pos("ambient_pa", input.ambient_pa)?;
    ensure_pos("effective_flow_m3_s", input.effective_flow_m3_s)?;
    ensure_nonneg("target_vacuum_pa", input.target_vacuum_pa)?;
    ensure_nonneg("air_consumption_m3_s", venturi.air_consumption_m3_s)?;
    if input.target_vacuum_pa >= input.ambient_pa {
        return Err(CfdError::Validation(
            "target_vacuum_pa must be less than ambient_pa".to_owned(),
        ));
    }
    if input.target_vacuum_pa >= venturi.max_vacuum_pa {
        return Err(CfdError::Validation(
            "target_vacuum_pa must be less than venturi max_vacuum_pa".to_owned(),
        ));
    }
    let gamma = process_exponent(input.process)?;
    let ratio = input.ambient_pa / (input.ambient_pa - input.target_vacuum_pa);
    let analytical_time_s = (input.volume_m3 / (gamma * input.effective_flow_m3_s)) * ratio.ln();
    let curve_time_s = if input.target_vacuum_pa <= EPS {
        0.0
    } else {
        integrate_venturi_curve(venturi, input, gamma)?
    };
    let analytical_air_m3 = venturi.air_consumption_m3_s * analytical_time_s;
    let curve_air_m3 = venturi.air_consumption_m3_s * curve_time_s;
    let specific_air_ratio = curve_air_m3 / input.volume_m3;
    Ok(EvacuationResult {
        process_exponent: gamma,
        analytical_time_s,
        curve_time_s,
        analytical_air_m3,
        curve_air_m3,
        specific_air_ratio,
        target_pressure_ratio: (input.ambient_pa - input.target_vacuum_pa) / input.ambient_pa,
    })
}

pub fn leak_test_check(input: &LeakTestInput) -> Result<LeakTestResult, CfdError> {
    ensure_nonneg("initial_vacuum_pa", input.initial_vacuum_pa)?;
    ensure_nonneg("final_vacuum_pa", input.final_vacuum_pa)?;
    ensure_pos("hold_time_s", input.hold_time_s)?;
    ensure_nonneg("max_allowed_drop_pa", input.max_allowed_drop_pa)?;
    ensure_pos("system_volume_m3", input.system_volume_m3)?;
    ensure_pos("ambient_pa", input.ambient_pa)?;
    if input.initial_vacuum_pa >= input.ambient_pa {
        return Err(CfdError::Validation(
            "initial_vacuum_pa must be less than ambient_pa".to_owned(),
        ));
    }
    if input.final_vacuum_pa > input.initial_vacuum_pa + EPS {
        return Err(CfdError::Validation(
            "final_vacuum_pa cannot exceed initial_vacuum_pa".to_owned(),
        ));
    }
    let pressure_drop_pa = (input.initial_vacuum_pa - input.final_vacuum_pa).max(0.0);
    let decay_rate_pa_s = pressure_drop_pa / input.hold_time_s;
    let equiv_leak_flow_m3_s = (input.system_volume_m3 * decay_rate_pa_s) / input.ambient_pa;
    let time_to_half_vacuum_s = if decay_rate_pa_s <= EPS {
        f64::INFINITY
    } else {
        (0.5 * input.initial_vacuum_pa) / decay_rate_pa_s
    };
    let margin_pa = input.max_allowed_drop_pa - pressure_drop_pa;
    let status = if pressure_drop_pa <= input.max_allowed_drop_pa + EPS {
        SizingStatus::Pass
    } else {
        SizingStatus::Fail
    };
    Ok(LeakTestResult {
        pressure_drop_pa,
        decay_rate_pa_s,
        equiv_leak_flow_m3_s,
        time_to_half_vacuum_s,
        margin_pa,
        status,
    })
}

pub fn iso6358_flow(input: &Iso6358Input) -> Result<Iso6358Result, CfdError> {
    ensure_pos("sonic_conductance_m3_s_pa", input.sonic_conductance_m3_s_pa)?;
    ensure_pos("upstream_pa", input.upstream_pa)?;
    ensure_nonneg("downstream_pa", input.downstream_pa)?;
    ensure_pos("upstream_temp_k", input.upstream_temp_k)?;
    ensure_nonneg("critical_ratio_b", input.critical_ratio_b)?;
    if input.critical_ratio_b >= 1.0 {
        return Err(CfdError::Validation(
            "critical_ratio_b must be in [0.0, 1.0)".to_owned(),
        ));
    }
    if input.downstream_pa > input.upstream_pa + EPS {
        return Err(CfdError::Validation(
            "downstream_pa cannot exceed upstream_pa".to_owned(),
        ));
    }
    let pressure_ratio = (input.downstream_pa / input.upstream_pa).min(1.0);
    if 1.0 - pressure_ratio <= EPS {
        return Ok(Iso6358Result {
            regime: FlowRegime::Zero,
            pressure_ratio: 1.0,
            standard_vol_flow_m3_s: 0.0,
            mass_flow_kg_s: 0.0,
        });
    }
    let temp_factor = (ISO6358_REF_TEMP_K / input.upstream_temp_k).sqrt();
    let choked_q = input.sonic_conductance_m3_s_pa * input.upstream_pa * temp_factor;
    let (regime, standard_vol_flow_m3_s) = if pressure_ratio <= input.critical_ratio_b {
        (FlowRegime::Choked, choked_q)
    } else {
        let norm = (pressure_ratio - input.critical_ratio_b) / (1.0 - input.critical_ratio_b);
        let factor = (1.0 - norm * norm).max(0.0).sqrt();
        (FlowRegime::Subsonic, choked_q * factor)
    };
    let mass_flow_kg_s = standard_vol_flow_m3_s * ISO6358_REF_DENSITY_KG_M3;
    Ok(Iso6358Result {
        regime,
        pressure_ratio,
        standard_vol_flow_m3_s,
        mass_flow_kg_s,
    })
}

pub fn orifice_sonic_conductance(diameter_m: f64, discharge_coeff: f64) -> Result<f64, CfdError> {
    ensure_pos("diameter_m", diameter_m)?;
    ensure_pos("discharge_coeff", discharge_coeff)?;
    let area = 0.25 * PI * diameter_m * diameter_m;
    let crit_factor = (2.0 / (AIR_GAMMA + 1.0)).powf((AIR_GAMMA + 1.0) / (AIR_GAMMA - 1.0));
    let choked_coeff =
        (AIR_GAMMA / (AIR_GAS_CONSTANT_J_KG_K * ISO6358_REF_TEMP_K) * crit_factor).sqrt();
    Ok((discharge_coeff * area * choked_coeff) / ISO6358_REF_DENSITY_KG_M3)
}

#[cfg(test)]
#[path = "pneumatic.test.rs"]
mod tests;
