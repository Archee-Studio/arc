use crate::math::{Dual, newton_solve_1d};

use crate::physics::error::PhysicsError;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CavitationReport {
    pub npsh_available_m: f64,
    pub margin_m: f64,
    pub cavitating: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct IsentropicState {
    pub mach: f64,
    pub gamma: f64,
    pub total_to_static_temp: f64,
    pub total_to_static_pressure: f64,
    pub total_to_static_density: f64,
    pub area_ratio: f64,
}

pub fn reynolds_number(
    density_kg_m3: f64,
    velocity_m_s: f64,
    diameter_m: f64,
    dynamic_viscosity_pa_s: f64,
) -> Result<f64, PhysicsError> {
    if !density_kg_m3.is_finite() || density_kg_m3 <= 0.0 {
        return Err(PhysicsError::InvalidParameter {
            name: "density_kg_m3",
            value: density_kg_m3,
        });
    }
    if !velocity_m_s.is_finite() || velocity_m_s < 0.0 {
        return Err(PhysicsError::InvalidParameter {
            name: "velocity_m_s",
            value: velocity_m_s,
        });
    }
    if !diameter_m.is_finite() || diameter_m <= 0.0 {
        return Err(PhysicsError::InvalidParameter {
            name: "diameter_m",
            value: diameter_m,
        });
    }
    if !dynamic_viscosity_pa_s.is_finite() || dynamic_viscosity_pa_s <= 0.0 {
        return Err(PhysicsError::InvalidParameter {
            name: "dynamic_viscosity_pa_s",
            value: dynamic_viscosity_pa_s,
        });
    }
    Ok(density_kg_m3 * velocity_m_s * diameter_m / dynamic_viscosity_pa_s)
}

pub fn haaland_friction_factor(reynolds: f64, rel_roughness: f64) -> Result<f64, PhysicsError> {
    if !reynolds.is_finite() || reynolds <= 0.0 {
        return Err(PhysicsError::InvalidParameter {
            name: "reynolds",
            value: reynolds,
        });
    }
    if !rel_roughness.is_finite() || rel_roughness < 0.0 {
        return Err(PhysicsError::InvalidParameter {
            name: "rel_roughness",
            value: rel_roughness,
        });
    }
    if reynolds < 2300.0 {
        return Ok(64.0 / reynolds);
    }
    let term = (rel_roughness / 3.7).powf(1.11) + 6.9 / reynolds;
    let inv_sqrt_f = -1.8 * term.log10();
    if !inv_sqrt_f.is_finite() || inv_sqrt_f <= 0.0 {
        return Err(PhysicsError::NonFiniteValue { context: "haaland friction" });
    }
    Ok(1.0 / (inv_sqrt_f * inv_sqrt_f))
}

pub fn colebrook_friction_factor(
    reynolds: f64,
    rel_roughness: f64,
    tol: f64,
    max_iter: usize,
) -> Result<f64, PhysicsError> {
    if !reynolds.is_finite() || reynolds <= 0.0 {
        return Err(PhysicsError::InvalidParameter {
            name: "reynolds",
            value: reynolds,
        });
    }
    if !rel_roughness.is_finite() || rel_roughness < 0.0 {
        return Err(PhysicsError::InvalidParameter {
            name: "rel_roughness",
            value: rel_roughness,
        });
    }
    if !tol.is_finite() || tol <= 0.0 {
        return Err(PhysicsError::InvalidParameter {
            name: "tol",
            value: tol,
        });
    }
    if max_iter == 0 {
        return Err(PhysicsError::InvalidParameter {
            name: "max_iter",
            value: 0.0,
        });
    }
    if reynolds < 2300.0 {
        return Ok(64.0 / reynolds);
    }
    let ln10 = 10.0_f64.ln();
    let eval = |x: Dual| {
        let arg = Dual::constant(rel_roughness / 3.7)
            + x * Dual::constant(2.51 / reynolds);
        let Ok(ln_arg) = arg.ln() else {
            return Dual::constant(f64::NAN);
        };
        let Ok(log10_arg) = ln_arg.try_div(Dual::constant(ln10)) else {
            return Dual::constant(f64::NAN);
        };
        x + log10_arg * Dual::constant(2.0)
    };
    let mut lo = 1.0_f64;
    let mut hi = 25.0_f64;
    for _ in 0..12 {
        let f_lo = eval(Dual::constant(lo)).val;
        if !f_lo.is_finite() || f_lo <= 0.0 || lo <= 1e-3 {
            break;
        }
        lo *= 0.5;
    }
    for _ in 0..6 {
        let f_hi = eval(Dual::constant(hi)).val;
        if !f_hi.is_finite() || f_hi >= 0.0 || hi >= 256.0 {
            break;
        }
        hi *= 2.0;
    }
    let res = newton_solve_1d(eval, lo, hi, tol, max_iter)
    .map_err(|err| PhysicsError::NonlinearSolveFailed {
        detail: err.to_string(),
    })?;
    Ok(1.0 / (res.root * res.root))
}

pub fn darcy_weisbach_drop_pa(
    friction_factor: f64,
    length_m: f64,
    diameter_m: f64,
    density_kg_m3: f64,
    velocity_m_s: f64,
) -> Result<f64, PhysicsError> {
    if !friction_factor.is_finite() || friction_factor < 0.0 {
        return Err(PhysicsError::InvalidParameter {
            name: "friction_factor",
            value: friction_factor,
        });
    }
    if !length_m.is_finite() || length_m < 0.0 {
        return Err(PhysicsError::InvalidParameter {
            name: "length_m",
            value: length_m,
        });
    }
    if !diameter_m.is_finite() || diameter_m <= 0.0 {
        return Err(PhysicsError::InvalidParameter {
            name: "diameter_m",
            value: diameter_m,
        });
    }
    if !density_kg_m3.is_finite() || density_kg_m3 <= 0.0 {
        return Err(PhysicsError::InvalidParameter {
            name: "density_kg_m3",
            value: density_kg_m3,
        });
    }
    if !velocity_m_s.is_finite() || velocity_m_s < 0.0 {
        return Err(PhysicsError::InvalidParameter {
            name: "velocity_m_s",
            value: velocity_m_s,
        });
    }
    Ok(friction_factor * (length_m / diameter_m) * 0.5 * density_kg_m3 * velocity_m_s * velocity_m_s)
}

pub fn cavitation_margin(
    inlet_total_pressure_pa: f64,
    vapor_pressure_pa: f64,
    density_kg_m3: f64,
    gravity_m_s2: f64,
    npsh_required_m: f64,
) -> Result<CavitationReport, PhysicsError> {
    if !inlet_total_pressure_pa.is_finite() || inlet_total_pressure_pa < 0.0 {
        return Err(PhysicsError::InvalidParameter {
            name: "inlet_total_pressure_pa",
            value: inlet_total_pressure_pa,
        });
    }
    if !vapor_pressure_pa.is_finite() || vapor_pressure_pa < 0.0 {
        return Err(PhysicsError::InvalidParameter {
            name: "vapor_pressure_pa",
            value: vapor_pressure_pa,
        });
    }
    if !density_kg_m3.is_finite() || density_kg_m3 <= 0.0 {
        return Err(PhysicsError::InvalidParameter {
            name: "density_kg_m3",
            value: density_kg_m3,
        });
    }
    if !gravity_m_s2.is_finite() || gravity_m_s2 <= 0.0 {
        return Err(PhysicsError::InvalidParameter {
            name: "gravity_m_s2",
            value: gravity_m_s2,
        });
    }
    if !npsh_required_m.is_finite() || npsh_required_m < 0.0 {
        return Err(PhysicsError::InvalidParameter {
            name: "npsh_required_m",
            value: npsh_required_m,
        });
    }
    let npsh_available_m = (inlet_total_pressure_pa - vapor_pressure_pa) / (density_kg_m3 * gravity_m_s2);
    let margin_m = npsh_available_m - npsh_required_m;
    Ok(CavitationReport {
        npsh_available_m,
        margin_m,
        cavitating: margin_m <= 0.0,
    })
}

pub fn isentropic_relations(mach: f64, gamma: f64) -> Result<IsentropicState, PhysicsError> {
    if !mach.is_finite() || mach <= 0.0 {
        return Err(PhysicsError::InvalidParameter { name: "mach", value: mach });
    }
    if !gamma.is_finite() || gamma <= 1.0 {
        return Err(PhysicsError::InvalidParameter { name: "gamma", value: gamma });
    }
    let gm1 = gamma - 1.0;
    let gp1 = gamma + 1.0;
    let t_ratio = 1.0 + 0.5 * gm1 * mach * mach;
    let p_ratio = t_ratio.powf(gamma / gm1);
    let rho_ratio = t_ratio.powf(1.0 / gm1);
    let area_exp = gp1 / (2.0 * gm1);
    let area_ratio = (1.0 / mach) * ((2.0 / gp1) * t_ratio).powf(area_exp);
    Ok(IsentropicState {
        mach,
        gamma,
        total_to_static_temp: t_ratio,
        total_to_static_pressure: p_ratio,
        total_to_static_density: rho_ratio,
        area_ratio,
    })
}

pub fn choked_mass_flux(
    total_pressure_pa: f64,
    total_temp_k: f64,
    gamma: f64,
    r_specific_j_kgk: f64,
) -> Result<f64, PhysicsError> {
    if !total_pressure_pa.is_finite() || total_pressure_pa <= 0.0 {
        return Err(PhysicsError::InvalidParameter {
            name: "total_pressure_pa",
            value: total_pressure_pa,
        });
    }
    if !total_temp_k.is_finite() || total_temp_k <= 0.0 {
        return Err(PhysicsError::InvalidParameter {
            name: "total_temp_k",
            value: total_temp_k,
        });
    }
    if !gamma.is_finite() || gamma <= 1.0 {
        return Err(PhysicsError::InvalidParameter { name: "gamma", value: gamma });
    }
    if !r_specific_j_kgk.is_finite() || r_specific_j_kgk <= 0.0 {
        return Err(PhysicsError::InvalidParameter {
            name: "r_specific_j_kgk",
            value: r_specific_j_kgk,
        });
    }
    let exp = (gamma + 1.0) / (2.0 * (gamma - 1.0));
    let factor = (2.0 / (gamma + 1.0)).powf(exp);
    Ok(total_pressure_pa * (gamma / (r_specific_j_kgk * total_temp_k)).sqrt() * factor)
}

pub fn mach_from_area_ratio(
    area_ratio: f64,
    gamma: f64,
    supersonic: bool,
    tol: f64,
    max_iter: usize,
) -> Result<f64, PhysicsError> {
    if !area_ratio.is_finite() || area_ratio < 1.0 {
        return Err(PhysicsError::InvalidParameter {
            name: "area_ratio",
            value: area_ratio,
        });
    }
    if !gamma.is_finite() || gamma <= 1.0 {
        return Err(PhysicsError::InvalidParameter { name: "gamma", value: gamma });
    }
    if !tol.is_finite() || tol <= 0.0 {
        return Err(PhysicsError::InvalidParameter { name: "tol", value: tol });
    }
    if max_iter == 0 {
        return Err(PhysicsError::InvalidParameter { name: "max_iter", value: 0.0 });
    }
    if (area_ratio - 1.0).abs() <= tol {
        return Ok(1.0);
    }
    let gm1 = gamma - 1.0;
    let gp1 = gamma + 1.0;
    let exp = gp1 / (2.0 * gm1);
    let (lo, hi) = if supersonic { (1.0 + 1e-9, 50.0) } else { (1e-6, 1.0 - 1e-9) };
    let res = newton_solve_1d(
        |m: Dual| {
            let t_ratio = Dual::constant(1.0) + m * m * Dual::constant(0.5 * gm1);
            let base = t_ratio * Dual::constant(2.0 / gp1);
            let Ok(ln_base) = base.ln() else {
                return Dual::constant(f64::NAN);
            };
            let powered = (ln_base * Dual::constant(exp)).exp();
            match powered.try_div(m) {
                Ok(ar) => ar - Dual::constant(area_ratio),
                Err(_) => Dual::constant(f64::NAN),
            }
        },
        lo,
        hi,
        tol,
        max_iter,
    )
    .map_err(|err| PhysicsError::NonlinearSolveFailed {
        detail: err.to_string(),
    })?;
    Ok(res.root)
}
