use core::f64::consts::PI;

use arc_compiler::provenance::{NormRef, parse_norm_ref};

use crate::ecad::pcb::error::PcbError;
use crate::ecad::pcb::ir::LayerClass;

pub const UM_PER_OZ_COPPER: f64 = 34.798;
pub const MILS_PER_OZ_COPPER: f64 = 1.37;
pub const MM_PER_MIL: f64 = 0.0254;
pub const IPC2221_K_INTERNAL: f64 = 0.024;
pub const IPC2221_K_EXTERNAL: f64 = 0.048;
pub const IPC2221_EXPONENT_B: f64 = 0.44;
pub const IPC2221_EXPONENT_C: f64 = 0.725;

pub fn norm_ref_trace_width() -> Result<NormRef, PcbError> {
    Ok(parse_norm_ref("IPC-2221B#6.2")?)
}

pub fn norm_ref_clearance() -> Result<NormRef, PcbError> {
    Ok(parse_norm_ref("IPC-2221B#Table-6-1")?)
}

pub fn norm_ref_annular_ring() -> Result<NormRef, PcbError> {
    Ok(parse_norm_ref("IPC-2221B#9.1.2")?)
}

pub fn norm_ref_layout() -> Result<NormRef, PcbError> {
    Ok(parse_norm_ref("IPC-2221B#6.1")?)
}

fn require_finite(value: f64, context: &'static str) -> Result<(), PcbError> {
    if !value.is_finite() {
        return Err(PcbError::NonFiniteValue { context });
    }
    Ok(())
}

fn require_positive(value: f64, name: &'static str) -> Result<(), PcbError> {
    require_finite(value, name)?;
    if value <= 0.0 {
        return Err(PcbError::NonPositiveValue {
            name,
            value: format!("{value}"),
        });
    }
    Ok(())
}

pub fn copper_oz_to_um(oz: f64) -> Result<f64, PcbError> {
    require_positive(oz, "copper_oz")?;
    Ok(oz * UM_PER_OZ_COPPER)
}

pub fn copper_oz_to_mils(oz: f64) -> Result<f64, PcbError> {
    require_positive(oz, "copper_oz")?;
    Ok(oz * MILS_PER_OZ_COPPER)
}

pub fn copper_oz_to_mm(oz: f64) -> Result<f64, PcbError> {
    Ok(copper_oz_to_um(oz)? * 1e-3)
}

pub fn ipc2221_trace_area_sq_mils(
    current_a: f64,
    temp_rise_c: f64,
    is_internal: bool,
) -> Result<f64, PcbError> {
    require_finite(current_a, "current_a")?;
    if current_a < 0.0 {
        return Err(PcbError::NonPositiveValue {
            name: "current_a",
            value: format!("{current_a}"),
        });
    }
    require_positive(temp_rise_c, "temp_rise_c")?;
    if current_a == 0.0 {
        return Ok(0.0);
    }
    let k = if is_internal {
        IPC2221_K_INTERNAL
    } else {
        IPC2221_K_EXTERNAL
    };
    let denom = k * temp_rise_c.powf(IPC2221_EXPONENT_B);
    let area = (current_a / denom).powf(1.0 / IPC2221_EXPONENT_C);
    require_finite(area, "trace_area_sq_mils")?;
    Ok(area)
}

pub fn ipc2221_min_trace_width_mm(
    current_a: f64,
    copper_oz: f64,
    temp_rise_c: f64,
    is_internal: bool,
) -> Result<f64, PcbError> {
    let area_sq_mils = ipc2221_trace_area_sq_mils(current_a, temp_rise_c, is_internal)?;
    let thickness_mils = copper_oz_to_mils(copper_oz)?;
    let width_mils = area_sq_mils / thickness_mils;
    let width_mm = width_mils * MM_PER_MIL;
    require_finite(width_mm, "min_trace_width_mm")?;
    Ok(width_mm)
}

pub fn ipc2221_max_current_a(
    width_mm: f64,
    copper_oz: f64,
    temp_rise_c: f64,
    is_internal: bool,
) -> Result<f64, PcbError> {
    require_positive(width_mm, "width_mm")?;
    require_positive(temp_rise_c, "temp_rise_c")?;
    let thickness_mils = copper_oz_to_mils(copper_oz)?;
    let width_mils = width_mm / MM_PER_MIL;
    let area_sq_mils = width_mils * thickness_mils;
    let k = if is_internal {
        IPC2221_K_INTERNAL
    } else {
        IPC2221_K_EXTERNAL
    };
    let current = k * temp_rise_c.powf(IPC2221_EXPONENT_B) * area_sq_mils.powf(IPC2221_EXPONENT_C);
    require_finite(current, "max_current_a")?;
    Ok(current)
}

pub fn ipc2221_min_clearance_mm(v_peak: f64, layer_class: LayerClass) -> Result<f64, PcbError> {
    require_finite(v_peak, "v_peak")?;
    if v_peak < 0.0 {
        return Err(PcbError::InvalidVoltage {
            voltage_v: format!("{v_peak}"),
        });
    }
    let gap = match layer_class {
        LayerClass::Internal => {
            if v_peak <= 30.0 {
                0.05
            } else if v_peak <= 100.0 {
                0.10
            } else if v_peak <= 300.0 {
                0.20
            } else if v_peak <= 500.0 {
                0.25
            } else {
                0.25 + 0.0025 * (v_peak - 500.0)
            }
        }
        LayerClass::ExternalUncoated => {
            if v_peak <= 30.0 {
                0.10
            } else if v_peak <= 150.0 {
                0.60
            } else if v_peak <= 300.0 {
                1.25
            } else if v_peak <= 500.0 {
                2.50
            } else {
                2.50 + 0.005 * (v_peak - 500.0)
            }
        }
        LayerClass::ExternalConformal => {
            if v_peak <= 30.0 {
                0.05
            } else if v_peak <= 100.0 {
                0.13
            } else if v_peak <= 300.0 {
                0.40
            } else if v_peak <= 500.0 {
                0.80
            } else {
                0.80 + 0.00305 * (v_peak - 500.0)
            }
        }
    };
    Ok(gap)
}

pub fn microstrip_z0_ohm(
    width_mm: f64,
    thickness_mm: f64,
    height_mm: f64,
    er: f64,
) -> Result<f64, PcbError> {
    require_positive(width_mm, "width_mm")?;
    require_positive(thickness_mm, "thickness_mm")?;
    require_positive(height_mm, "height_mm")?;
    require_positive(er, "er")?;
    let ratio = (5.98 * height_mm) / (0.8 * width_mm + thickness_mm);
    if ratio <= 1.0 {
        return Err(PcbError::InvalidGeometry {
            reason: format!("microstrip log argument {ratio:.4} must exceed 1.0"),
        });
    }
    let z0 = (87.0 / (er + 1.41).sqrt()) * ratio.ln();
    require_finite(z0, "microstrip_z0_ohm")?;
    Ok(z0)
}

pub fn microstrip_zdiff_ohm(
    width_mm: f64,
    thickness_mm: f64,
    height_mm: f64,
    spacing_mm: f64,
    er: f64,
) -> Result<f64, PcbError> {
    require_positive(spacing_mm, "spacing_mm")?;
    let z0 = microstrip_z0_ohm(width_mm, thickness_mm, height_mm, er)?;
    let zdiff = 2.0 * z0 * (1.0 - 0.48 * (-0.96 * spacing_mm / height_mm).exp());
    require_finite(zdiff, "microstrip_zdiff_ohm")?;
    Ok(zdiff)
}

pub fn stripline_z0_ohm(
    width_mm: f64,
    thickness_mm: f64,
    plane_sep_mm: f64,
    er: f64,
) -> Result<f64, PcbError> {
    require_positive(width_mm, "width_mm")?;
    require_positive(thickness_mm, "thickness_mm")?;
    require_positive(plane_sep_mm, "plane_sep_mm")?;
    require_positive(er, "er")?;
    let ratio = (4.0 * plane_sep_mm) / (0.67 * PI * (0.8 * width_mm + thickness_mm));
    if ratio <= 1.0 {
        return Err(PcbError::InvalidGeometry {
            reason: format!("stripline log argument {ratio:.4} must exceed 1.0"),
        });
    }
    let z0 = (60.0 / er.sqrt()) * ratio.ln();
    require_finite(z0, "stripline_z0_ohm")?;
    Ok(z0)
}

pub fn stripline_zdiff_ohm(
    width_mm: f64,
    thickness_mm: f64,
    plane_sep_mm: f64,
    spacing_mm: f64,
    er: f64,
) -> Result<f64, PcbError> {
    require_positive(spacing_mm, "spacing_mm")?;
    let z0 = stripline_z0_ohm(width_mm, thickness_mm, plane_sep_mm, er)?;
    let zdiff = 2.0 * z0 * (1.0 - 0.347 * (-2.9 * spacing_mm / plane_sep_mm).exp());
    require_finite(zdiff, "stripline_zdiff_ohm")?;
    Ok(zdiff)
}
