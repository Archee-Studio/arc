use serde::{Deserialize, Serialize};

use crate::error::CfdError;

#[cfg(test)]
#[path = "atmosphere.test.rs"]
mod tests;

pub const EARTH_RADIUS_M: f64 = 6_356_766.0;
pub const STD_GRAVITY_M_S2: f64 = 9.806_65;
pub const AIR_GAS_CONSTANT_J_KG_K: f64 = 287.052_87;
pub const AIR_GAMMA: f64 = 1.4;
pub const AIR_CP_J_KG_K: f64 = 1_004.685_06;
pub const SUTHERLAND_BETA: f64 = 1.458e-6;
pub const SUTHERLAND_S_K: f64 = 110.4;
pub const STEFAN_BOLTZMANN_W_M2_K4: f64 = 5.670_374_419e-8;
pub const MAX_GEOMETRIC_ALT_M: f64 = 86_000.0;

#[derive(Clone, Copy, Debug)]
struct AtmoLayer {
    base_h_m: f64,
    lapse_k_m: f64,
    base_t_k: f64,
    base_p_pa: f64,
}

const LAYERS: [AtmoLayer; 7] = [
    AtmoLayer {
        base_h_m: 0.0,
        lapse_k_m: -0.0065,
        base_t_k: 288.15,
        base_p_pa: 101_325.0,
    },
    AtmoLayer {
        base_h_m: 11_000.0,
        lapse_k_m: 0.0,
        base_t_k: 216.65,
        base_p_pa: 22_632.063_973_462_91,
    },
    AtmoLayer {
        base_h_m: 20_000.0,
        lapse_k_m: 0.0010,
        base_t_k: 216.65,
        base_p_pa: 5_474.888_669_677_774_5,
    },
    AtmoLayer {
        base_h_m: 32_000.0,
        lapse_k_m: 0.0028,
        base_t_k: 228.65,
        base_p_pa: 868.018_684_755_227_9,
    },
    AtmoLayer {
        base_h_m: 47_000.0,
        lapse_k_m: 0.0,
        base_t_k: 270.65,
        base_p_pa: 110.906_305_554_966_08,
    },
    AtmoLayer {
        base_h_m: 51_000.0,
        lapse_k_m: -0.0028,
        base_t_k: 270.65,
        base_p_pa: 66.938_873_118_687_38,
    },
    AtmoLayer {
        base_h_m: 71_000.0,
        lapse_k_m: -0.0020,
        base_t_k: 214.65,
        base_p_pa: 3.956_420_428_040_732,
    },
];

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct AtmoState {
    pub geometric_alt_m: f64,
    pub geopotential_alt_m: f64,
    pub temperature_k: f64,
    pub pressure_pa: f64,
    pub density_kg_m3: f64,
    pub speed_of_sound_m_s: f64,
    pub dynamic_viscosity_pa_s: f64,
    pub kinematic_viscosity_m2_s: f64,
    pub thermal_conductivity_w_m_k: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct AerodynamicPoint {
    pub atmosphere: AtmoState,
    pub speed_m_s: f64,
    pub mach: f64,
    pub dynamic_pressure_pa: f64,
    pub stagnation_temp_k: f64,
    pub recovery_temp_k: f64,
    pub reynolds_number: f64,
    pub prandtl_number: f64,
    pub nusselt_number: f64,
    pub convective_h_w_m2_k: f64,
    pub convective_heat_flux_w_m2: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct RadiativeEnv {
    pub solar_flux_w_m2: f64,
    pub albedo_flux_w_m2: f64,
    pub earth_ir_w_m2: f64,
    pub internal_power_w: f64,
    pub absorptivity: f64,
    pub emissivity: f64,
    pub projected_area_m2: f64,
    pub radiating_area_m2: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct RadiativeEquilibrium {
    pub absorbed_solar_w: f64,
    pub absorbed_albedo_w: f64,
    pub absorbed_earth_ir_w: f64,
    pub total_heat_in_w: f64,
    pub equilibrium_temp_k: f64,
    pub equilibrium_temp_c: f64,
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

fn ensure_non_neg(name: &str, value: f64) -> Result<(), CfdError> {
    ensure_finite(name, value)?;
    if value < 0.0 {
        return Err(CfdError::Validation(format!("{name} must be >= 0")));
    }
    Ok(())
}

fn select_layer(geopotential_m: f64) -> AtmoLayer {
    let mut selected = LAYERS[0];
    for layer in LAYERS {
        if geopotential_m >= layer.base_h_m {
            selected = layer;
        }
    }
    selected
}

#[must_use]
pub fn sutherland_viscosity(temperature_k: f64) -> f64 {
    let t = temperature_k.max(1.0);
    SUTHERLAND_BETA * t * t.sqrt() / (t + SUTHERLAND_S_K)
}

#[must_use]
pub fn air_thermal_conductivity(temperature_k: f64) -> f64 {
    let t = temperature_k.max(1.0);
    2.646_38e-3 * t * t.sqrt() / (t + 245.4 * 10.0_f64.powf(-12.0 / t))
}

pub fn standard_atmosphere_1976(geometric_alt_m: f64) -> Result<AtmoState, CfdError> {
    ensure_finite("geometric_alt_m", geometric_alt_m)?;
    if !(0.0..=MAX_GEOMETRIC_ALT_M).contains(&geometric_alt_m) {
        return Err(CfdError::Validation(format!(
            "geometric_alt_m must be in [0, {MAX_GEOMETRIC_ALT_M}]"
        )));
    }
    let h = EARTH_RADIUS_M * geometric_alt_m / (EARTH_RADIUS_M + geometric_alt_m);
    let layer = select_layer(h);
    let dh = h - layer.base_h_m;
    let temperature_k = layer.base_t_k + layer.lapse_k_m * dh;
    let exponent_scale = STD_GRAVITY_M_S2 / AIR_GAS_CONSTANT_J_KG_K;
    let pressure_pa = if layer.lapse_k_m.abs() < 1e-12 {
        layer.base_p_pa * (-exponent_scale * dh / layer.base_t_k).exp()
    } else {
        layer.base_p_pa * (temperature_k / layer.base_t_k).powf(-exponent_scale / layer.lapse_k_m)
    };
    let density_kg_m3 = pressure_pa / (AIR_GAS_CONSTANT_J_KG_K * temperature_k);
    let speed_of_sound_m_s = (AIR_GAMMA * AIR_GAS_CONSTANT_J_KG_K * temperature_k).sqrt();
    let dynamic_viscosity_pa_s = sutherland_viscosity(temperature_k);
    let kinematic_viscosity_m2_s = dynamic_viscosity_pa_s / density_kg_m3;
    let thermal_conductivity_w_m_k = air_thermal_conductivity(temperature_k);
    Ok(AtmoState {
        geometric_alt_m,
        geopotential_alt_m: h,
        temperature_k,
        pressure_pa,
        density_kg_m3,
        speed_of_sound_m_s,
        dynamic_viscosity_pa_s,
        kinematic_viscosity_m2_s,
        thermal_conductivity_w_m_k,
    })
}

pub fn aerodynamic_point(
    geometric_alt_m: f64,
    speed_m_s: f64,
    char_len_m: f64,
) -> Result<AerodynamicPoint, CfdError> {
    ensure_non_neg("speed_m_s", speed_m_s)?;
    ensure_pos("char_len_m", char_len_m)?;
    let atmosphere = standard_atmosphere_1976(geometric_alt_m)?;
    let mach = speed_m_s / atmosphere.speed_of_sound_m_s;
    let dynamic_pressure_pa = 0.5 * atmosphere.density_kg_m3 * speed_m_s * speed_m_s;
    let compressible_term = 0.5 * (AIR_GAMMA - 1.0) * mach * mach;
    let stagnation_temp_k = atmosphere.temperature_k * (1.0 + compressible_term);
    let reynolds_number =
        atmosphere.density_kg_m3 * speed_m_s * char_len_m / atmosphere.dynamic_viscosity_pa_s;
    let prandtl_number =
        AIR_CP_J_KG_K * atmosphere.dynamic_viscosity_pa_s / atmosphere.thermal_conductivity_w_m_k;
    let pr_cbrt = prandtl_number.cbrt();
    let (nusselt_number, recovery_factor) = if reynolds_number <= 0.0 {
        (0.0, 1.0)
    } else if reynolds_number < 500_000.0 {
        (
            0.664 * reynolds_number.sqrt() * pr_cbrt,
            prandtl_number.sqrt(),
        )
    } else {
        let turb = (0.037 * reynolds_number.powf(0.8) - 871.0).max(0.664 * reynolds_number.sqrt());
        (turb * pr_cbrt, pr_cbrt)
    };
    let recovery_temp_k = atmosphere.temperature_k * (1.0 + recovery_factor * compressible_term);
    let convective_h_w_m2_k = nusselt_number * atmosphere.thermal_conductivity_w_m_k / char_len_m;
    let convective_heat_flux_w_m2 =
        convective_h_w_m2_k * (recovery_temp_k - atmosphere.temperature_k);
    Ok(AerodynamicPoint {
        atmosphere,
        speed_m_s,
        mach,
        dynamic_pressure_pa,
        stagnation_temp_k,
        recovery_temp_k,
        reynolds_number,
        prandtl_number,
        nusselt_number,
        convective_h_w_m2_k,
        convective_heat_flux_w_m2,
    })
}

pub fn orbital_radiative_equilibrium(env: &RadiativeEnv) -> Result<RadiativeEquilibrium, CfdError> {
    ensure_non_neg("solar_flux_w_m2", env.solar_flux_w_m2)?;
    ensure_non_neg("albedo_flux_w_m2", env.albedo_flux_w_m2)?;
    ensure_non_neg("earth_ir_w_m2", env.earth_ir_w_m2)?;
    ensure_non_neg("internal_power_w", env.internal_power_w)?;
    ensure_pos("absorptivity", env.absorptivity)?;
    ensure_pos("emissivity", env.emissivity)?;
    ensure_non_neg("projected_area_m2", env.projected_area_m2)?;
    ensure_pos("radiating_area_m2", env.radiating_area_m2)?;
    if env.absorptivity > 1.0 || env.emissivity > 1.0 {
        return Err(CfdError::Validation(
            "absorptivity and emissivity must be <= 1.0".to_owned(),
        ));
    }
    let absorbed_solar_w = env.solar_flux_w_m2 * env.absorptivity * env.projected_area_m2;
    let absorbed_albedo_w = env.albedo_flux_w_m2 * env.absorptivity * env.projected_area_m2;
    let absorbed_earth_ir_w = env.earth_ir_w_m2 * env.emissivity * env.projected_area_m2;
    let total_heat_in_w =
        absorbed_solar_w + absorbed_albedo_w + absorbed_earth_ir_w + env.internal_power_w;
    let denom = env.emissivity * STEFAN_BOLTZMANN_W_M2_K4 * env.radiating_area_m2;
    let equilibrium_temp_k = (total_heat_in_w / denom).powf(0.25);
    Ok(RadiativeEquilibrium {
        absorbed_solar_w,
        absorbed_albedo_w,
        absorbed_earth_ir_w,
        total_heat_in_w,
        equilibrium_temp_k,
        equilibrium_temp_c: equilibrium_temp_k - 273.15,
    })
}
