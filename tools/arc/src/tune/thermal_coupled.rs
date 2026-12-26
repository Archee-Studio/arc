use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const DEFAULT_ENCLOSURE_DENSITY_KG_M3: f64 = 2700.0;

const GRAVITY_M_S2: f64 = 9.80665;
const AIR_DENSITY_KG_M3: f64 = 1.18;
const AIR_CP_J_KGK: f64 = 1005.0;
const VENT_DISCHARGE_COEFF: f64 = 0.62;

const WALL_MM_CANDIDATES: [f64; 13] = [
    1.5, 2.0, 2.5, 3.0, 3.5, 4.0, 5.0, 6.0, 8.0, 10.0, 12.0, 15.0, 20.0,
];
const FIN_COUNT_CANDIDATES: [u32; 10] = [0, 4, 6, 8, 12, 16, 20, 24, 32, 40];
const FIN_HEIGHT_MM_CANDIDATES: [f64; 8] = [5.0, 10.0, 15.0, 20.0, 25.0, 30.0, 40.0, 50.0];
const VENT_FRAC_CANDIDATES: [f64; 7] = [0.0, 0.02, 0.05, 0.10, 0.15, 0.20, 0.25];

const ROARK_BETA_TABLE: [(f64, f64); 6] = [
    (1.0, 0.2874),
    (1.2, 0.3762),
    (1.5, 0.4872),
    (2.0, 0.6102),
    (3.0, 0.7134),
    (5.0, 0.7500),
];

#[derive(Clone, Debug, Error, PartialEq)]
pub enum ThermalCoupledError {
    #[error("parameter {field} must be finite, got {value}")]
    NonFinite { field: &'static str, value: f64 },
    #[error("parameter {field} must be positive, got {value}")]
    NotPositive { field: &'static str, value: f64 },
    #[error("parameter {field} must not be negative, got {value}")]
    Negative { field: &'static str, value: f64 },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EnclosureLoadSpec {
    pub power_w: f64,
    pub ambient_c: f64,
    pub max_internal_c: f64,
    pub clamp_load_n: f64,
    pub inner_l_mm: f64,
    pub inner_w_mm: f64,
    pub inner_h_mm: f64,
    pub material_k_w_mk: f64,
    pub yield_mpa: f64,
    pub target_sf: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CoupledEnclosurePlan {
    pub wall_mm: f64,
    pub fin_count: u32,
    pub fin_height_mm: f64,
    pub vent_area_mm2: f64,
    pub junction_temp_c: f64,
    pub max_stress_mpa: f64,
    pub safety_factor: f64,
    pub mass_kg: f64,
    pub feasible: bool,
    pub notes: Vec<String>,
}

struct CandidateEval {
    wall_mm: f64,
    fin_count: u32,
    fin_height_mm: f64,
    vent_area_mm2: f64,
    junction_temp_c: f64,
    max_stress_mpa: f64,
    safety_factor: f64,
    mass_kg: f64,
    feasible: bool,
    violation: f64,
}

fn check_finite(field: &'static str, value: f64) -> Result<(), ThermalCoupledError> {
    if !value.is_finite() {
        return Err(ThermalCoupledError::NonFinite { field, value });
    }
    Ok(())
}

fn check_positive(field: &'static str, value: f64) -> Result<(), ThermalCoupledError> {
    check_finite(field, value)?;
    if value <= 0.0 {
        return Err(ThermalCoupledError::NotPositive { field, value });
    }
    Ok(())
}

fn check_non_negative(field: &'static str, value: f64) -> Result<(), ThermalCoupledError> {
    check_finite(field, value)?;
    if value < 0.0 {
        return Err(ThermalCoupledError::Negative { field, value });
    }
    Ok(())
}

fn validate_spec(spec: &EnclosureLoadSpec, density_kg_m3: f64) -> Result<(), ThermalCoupledError> {
    check_non_negative("power_w", spec.power_w)?;
    check_finite("ambient_c", spec.ambient_c)?;
    check_finite("max_internal_c", spec.max_internal_c)?;
    check_non_negative("clamp_load_n", spec.clamp_load_n)?;
    check_positive("inner_l_mm", spec.inner_l_mm)?;
    check_positive("inner_w_mm", spec.inner_w_mm)?;
    check_positive("inner_h_mm", spec.inner_h_mm)?;
    check_positive("material_k_w_mk", spec.material_k_w_mk)?;
    check_positive("yield_mpa", spec.yield_mpa)?;
    check_positive("target_sf", spec.target_sf)?;
    check_positive("density_kg_m3", density_kg_m3)?;
    Ok(())
}

fn roark_beta1(aspect: f64) -> f64 {
    if aspect <= 1.0 {
        return 0.2874;
    }
    for pair in ROARK_BETA_TABLE.windows(2) {
        if let [lo, hi] = pair
            && aspect <= hi.0
        {
            let span = (hi.0 - lo.0).max(1e-9);
            let frac = (aspect - lo.0) / span;
            return lo.1 + (hi.1 - lo.1) * frac;
        }
    }
    0.7500
}

fn convection_coeff_w_m2k(dt_k: f64) -> f64 {
    let frac = ((dt_k - 10.0) / 50.0).clamp(0.0, 1.0);
    (8.0 + 4.0 * frac).clamp(8.0, 12.0)
}

fn solve_junction_temp(
    spec: &EnclosureLoadSpec,
    t_m: f64,
    fin_count: u32,
    fin_h_m: f64,
    fin_thick_m: f64,
    a_vent_m2: f64,
) -> f64 {
    if spec.power_w <= 0.0 {
        return spec.ambient_c;
    }
    let l_m = spec.inner_l_mm * 1e-3;
    let w_m = spec.inner_w_mm * 1e-3;
    let h_m = spec.inner_h_mm * 1e-3;
    let lo_m = l_m + 2.0 * t_m;
    let wo_m = w_m + 2.0 * t_m;
    let ho_m = h_m + 2.0 * t_m;
    let a_box = 2.0 * (lo_m * wo_m + lo_m * ho_m + wo_m * ho_m);
    let a_ext = (a_box - a_vent_m2).max(0.25 * a_box);
    let a_inner = (2.0 * (l_m * w_m + l_m * h_m + w_m * h_m)).max(1e-6);
    let r_cond = t_m / (spec.material_k_w_mk * a_inner);
    let n_fins_f = f64::from(fin_count);
    let a_fin_base = n_fins_f * lo_m * fin_thick_m;
    let a_fin_surf = n_fins_f * lo_m * (2.0 * fin_h_m + fin_thick_m);
    let a_base_exposed = (a_ext - a_fin_base).max(0.0);
    let lc_m = fin_h_m + 0.5 * fin_thick_m;
    let t_abs = (spec.ambient_c + 273.15).max(200.0);

    let mut dt = (spec.max_internal_c - spec.ambient_c).clamp(5.0, 80.0);
    for _ in 0..6 {
        let h_conv = convection_coeff_w_m2k(dt);
        let eta_f = if fin_count == 0 || fin_h_m <= 0.0 {
            1.0
        } else {
            let m = (2.0 * h_conv / (spec.material_k_w_mk * fin_thick_m)).sqrt();
            let ml = m * lc_m;
            if ml < 1e-4 { 1.0 } else { ml.tanh() / ml }
        };
        let a_eff = a_base_exposed + eta_f * a_fin_surf;
        let r_shell = r_cond + 1.0 / (h_conv * a_eff.max(1e-6));
        let g_vent = if a_vent_m2 > 0.0 {
            let v_air = VENT_DISCHARGE_COEFF
                * (0.5 * a_vent_m2)
                * (2.0 * GRAVITY_M_S2 * ho_m * dt.max(0.5) / t_abs).sqrt();
            AIR_DENSITY_KG_M3 * AIR_CP_J_KGK * v_air
        } else {
            0.0
        };
        let r_total = 1.0 / (1.0 / r_shell + g_vent);
        dt = spec.power_w * r_total;
    }
    spec.ambient_c + dt
}

fn solve_stress_mpa(spec: &EnclosureLoadSpec, t_m: f64, a_vent_m2: f64) -> f64 {
    if spec.clamp_load_n <= 0.0 {
        return 0.0;
    }
    let l_m = spec.inner_l_mm * 1e-3;
    let w_m = spec.inner_w_mm * 1e-3;
    let a = l_m.min(w_m);
    let b = l_m.max(w_m);
    let aspect = b / a;
    let beta1 = roark_beta1(aspect);
    let net_ratio = (1.0 - (a_vent_m2 / (2.0 * a * b)).clamp(0.0, 0.35)).max(0.5);
    let sigma_bend_pa = (beta1 * spec.clamp_load_n * (a / b) / (t_m * t_m)) / net_ratio;
    let perimeter_m = 2.0 * (l_m + w_m);
    let sigma_comp_pa = spec.clamp_load_n / (perimeter_m * t_m);
    sigma_bend_pa.max(sigma_comp_pa) * 1e-6
}

fn evaluate_candidate(
    spec: &EnclosureLoadSpec,
    density_kg_m3: f64,
    wall_mm: f64,
    fin_count: u32,
    fin_height_mm: f64,
    vent_area_mm2: f64,
) -> CandidateEval {
    let l_m = spec.inner_l_mm * 1e-3;
    let w_m = spec.inner_w_mm * 1e-3;
    let h_m = spec.inner_h_mm * 1e-3;
    let t_m = wall_mm * 1e-3;
    let fin_h_m = fin_height_mm * 1e-3;
    let fin_thick_m = (0.5 * t_m).clamp(0.0015, 0.004);
    let a_vent_m2 = vent_area_mm2 * 1e-6;

    let lo_m = l_m + 2.0 * t_m;
    let wo_m = w_m + 2.0 * t_m;
    let ho_m = h_m + 2.0 * t_m;
    let v_shell = lo_m * wo_m * ho_m - l_m * w_m * h_m - a_vent_m2 * t_m;
    let v_fins = f64::from(fin_count) * lo_m * fin_h_m * fin_thick_m;
    let mass_kg = (v_shell + v_fins).max(0.0) * density_kg_m3;

    let junction_temp_c =
        solve_junction_temp(spec, t_m, fin_count, fin_h_m, fin_thick_m, a_vent_m2);
    let max_stress_mpa = solve_stress_mpa(spec, t_m, a_vent_m2);
    let safety_factor = if max_stress_mpa <= 1e-12 {
        999.0
    } else {
        spec.yield_mpa / max_stress_mpa
    };

    let temp_margin = (spec.max_internal_c - spec.ambient_c).abs().max(1.0);
    let temp_miss = ((junction_temp_c - spec.max_internal_c) / temp_margin).max(0.0);
    let sf_miss = ((spec.target_sf - safety_factor) / spec.target_sf).max(0.0);
    let feasible = junction_temp_c <= spec.max_internal_c && safety_factor >= spec.target_sf;

    CandidateEval {
        wall_mm,
        fin_count,
        fin_height_mm,
        vent_area_mm2,
        junction_temp_c,
        max_stress_mpa,
        safety_factor,
        mass_kg,
        feasible,
        violation: temp_miss + sf_miss,
    }
}

fn is_better(cand: &CandidateEval, best: &CandidateEval) -> bool {
    if cand.feasible != best.feasible {
        return cand.feasible;
    }
    if cand.feasible {
        let mass_diff = cand.mass_kg - best.mass_kg;
        if mass_diff.abs() > 1e-9 {
            return mass_diff < 0.0;
        }
        let temp_diff = cand.junction_temp_c - best.junction_temp_c;
        if temp_diff.abs() > 1e-6 {
            return temp_diff < 0.0;
        }
        return cand.safety_factor > best.safety_factor;
    }
    let viol_diff = cand.violation - best.violation;
    if viol_diff.abs() > 1e-9 {
        return viol_diff < 0.0;
    }
    cand.mass_kg < best.mass_kg
}

fn fins_fit_width(wo_m: f64, t_m: f64, fin_count: u32) -> bool {
    if fin_count == 0 {
        return true;
    }
    let fin_thick_m = (0.5 * t_m).clamp(0.0015, 0.004);
    let min_pitch_m = fin_thick_m + 0.004;
    (wo_m / f64::from(fin_count)) >= min_pitch_m
}

fn build_notes(spec: &EnclosureLoadSpec, best: &CandidateEval, density_kg_m3: f64) -> Vec<String> {
    let mut notes = vec![format!(
        "mass basis: {density_kg_m3:.0} kg/m^3 reference density"
    )];
    if best.feasible {
        notes.push(format!(
            "feasible minimum-mass enclosure: T={:.1} C <= {:.1} C, SF={:.2} >= {:.2}",
            best.junction_temp_c, spec.max_internal_c, best.safety_factor, spec.target_sf
        ));
    } else {
        if best.junction_temp_c > spec.max_internal_c {
            notes.push(format!(
                "thermal limit missed: {:.1} C > {:.1} C; add forced airflow or larger surface",
                best.junction_temp_c, spec.max_internal_c
            ));
        }
        if best.safety_factor < spec.target_sf {
            notes.push(format!(
                "structural limit missed: SF {:.2} < {:.2}; increase wall or higher-yield alloy",
                best.safety_factor, spec.target_sf
            ));
        }
    }
    notes
}

pub fn size_coupled_enclosure(
    spec: &EnclosureLoadSpec,
) -> Result<CoupledEnclosurePlan, ThermalCoupledError> {
    size_coupled_enclosure_with_density(spec, DEFAULT_ENCLOSURE_DENSITY_KG_M3)
}

pub fn size_coupled_enclosure_with_density(
    spec: &EnclosureLoadSpec,
    density_kg_m3: f64,
) -> Result<CoupledEnclosurePlan, ThermalCoupledError> {
    validate_spec(spec, density_kg_m3)?;
    let max_vent_mm2 = (0.30 * spec.inner_l_mm * spec.inner_w_mm).max(0.0);
    let side_area_mm2 = spec.inner_l_mm * spec.inner_h_mm;
    let mut best: Option<CandidateEval> = None;

    for &wall_mm in &WALL_MM_CANDIDATES {
        let t_m = wall_mm * 1e-3;
        let wo_m = spec.inner_w_mm * 1e-3 + 2.0 * t_m;
        for &fin_count in &FIN_COUNT_CANDIDATES {
            if !fins_fit_width(wo_m, t_m, fin_count) {
                continue;
            }
            let heights: &[f64] = if fin_count == 0 {
                &[0.0]
            } else {
                &FIN_HEIGHT_MM_CANDIDATES
            };
            for &fin_height_mm in heights {
                for &frac in &VENT_FRAC_CANDIDATES {
                    let vent_area_mm2 = (frac * side_area_mm2).min(max_vent_mm2);
                    let cand = evaluate_candidate(
                        spec,
                        density_kg_m3,
                        wall_mm,
                        fin_count,
                        fin_height_mm,
                        vent_area_mm2,
                    );
                    let replace = best.as_ref().is_none_or(|cur| is_better(&cand, cur));
                    if replace {
                        best = Some(cand);
                    }
                }
            }
        }
    }

    let chosen = best.unwrap_or_else(|| evaluate_candidate(spec, density_kg_m3, 1.5, 0, 0.0, 0.0));
    let notes = build_notes(spec, &chosen, density_kg_m3);

    Ok(CoupledEnclosurePlan {
        wall_mm: chosen.wall_mm,
        fin_count: chosen.fin_count,
        fin_height_mm: chosen.fin_height_mm,
        vent_area_mm2: chosen.vent_area_mm2,
        junction_temp_c: chosen.junction_temp_c,
        max_stress_mpa: chosen.max_stress_mpa,
        safety_factor: chosen.safety_factor,
        mass_kg: chosen.mass_kg,
        feasible: chosen.feasible,
        notes,
    })
}

#[cfg(test)]
#[path = "thermal_coupled.test.rs"]
mod tests;
