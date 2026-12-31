use core::f64::consts::PI;

use arc_kernel::geom::{Aabb3, Vec3};
use arc_kernel::units::{Dims, Quantity, parse_unit};

use crate::cam::error::CamError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolKind {
    Endmill,
    Ballnose,
    Drill,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tool {
    pub number: u16,
    pub kind: ToolKind,
    pub diameter_mm: f64,
    pub flutes: u16,
    pub flute_length_mm: f64,
    pub max_rpm: f64,
    pub surface_speed_m_min: f64,
    pub chip_load_mm: f64,
}

impl Tool {
    pub fn validate(&self) -> Result<(), CamError> {
        if self.number == 0 {
            return Err(CamError::InvalidTool { field: "number", reason: "must be >= 1" });
        }
        if self.flutes == 0 {
            return Err(CamError::InvalidTool { field: "flutes", reason: "must be >= 1" });
        }
        ensure_positive_finite(self.diameter_mm, "diameter_mm")?;
        ensure_positive_finite(self.flute_length_mm, "flute_length_mm")?;
        ensure_positive_finite(self.max_rpm, "max_rpm")?;
        ensure_positive_finite(self.surface_speed_m_min, "surface_speed_m_min")?;
        ensure_positive_finite(self.chip_load_mm, "chip_load_mm")?;
        Ok(())
    }

    pub fn new(spec: Self) -> Result<Self, CamError> {
        spec.validate()?;
        Ok(spec)
    }

    #[must_use]
    pub fn radius_mm(&self) -> f64 {
        0.5 * self.diameter_mm
    }
}

fn ensure_positive_finite(value: f64, field: &'static str) -> Result<(), CamError> {
    if !value.is_finite() || value <= 0.0 {
        return Err(CamError::InvalidTool { field, reason: "must be finite and > 0" });
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Allowance {
    pub xy_mm: f64,
    pub top_z_mm: f64,
    pub bottom_z_mm: f64,
}

impl Allowance {
    pub fn new(xy_mm: f64, top_z_mm: f64, bottom_z_mm: f64) -> Result<Self, CamError> {
        if !xy_mm.is_finite() || xy_mm < 0.0 {
            return Err(CamError::InvalidStock { field: "xy_mm", reason: "must be finite and >= 0" });
        }
        if !top_z_mm.is_finite() || top_z_mm < 0.0 {
            return Err(CamError::InvalidStock { field: "top_z_mm", reason: "must be finite and >= 0" });
        }
        if !bottom_z_mm.is_finite() || bottom_z_mm < 0.0 {
            return Err(CamError::InvalidStock { field: "bottom_z_mm", reason: "must be finite and >= 0" });
        }
        Ok(Self { xy_mm, top_z_mm, bottom_z_mm })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct StockBox {
    pub part_bounds: Aabb3,
    pub stock_bounds: Aabb3,
    pub allowance: Allowance,
}

impl StockBox {
    pub fn from_part_aabb(part_bounds: Aabb3, allowance: Allowance) -> Result<Self, CamError> {
        let min = Vec3::new(
            part_bounds.min.x - allowance.xy_mm,
            part_bounds.min.y - allowance.xy_mm,
            part_bounds.min.z - allowance.bottom_z_mm,
        );
        let max = Vec3::new(
            part_bounds.max.x + allowance.xy_mm,
            part_bounds.max.y + allowance.xy_mm,
            part_bounds.max.z + allowance.top_z_mm,
        );
        let stock_bounds = Aabb3::try_new(min, max)?;
        Ok(Self { part_bounds, stock_bounds, allowance })
    }

    #[must_use]
    pub fn stock_top_z(&self) -> f64 {
        self.stock_bounds.max.z
    }

    #[must_use]
    pub fn part_top_z(&self) -> f64 {
        self.part_bounds.max.z
    }

    #[must_use]
    pub fn width_x(&self) -> f64 {
        self.stock_bounds.extents().x
    }

    #[must_use]
    pub fn depth_y(&self) -> f64 {
        self.stock_bounds.extents().y
    }

    #[must_use]
    pub fn height_z(&self) -> f64 {
        self.stock_bounds.extents().z
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct MaterialCuttingSpec {
    pub name: String,
    pub specific_cutting_energy_n_mm2: f64,
    pub max_spindle_power_kw: f64,
    pub efficiency: f64,
}

impl MaterialCuttingSpec {
    pub fn new(
        name: impl Into<String>,
        specific_cutting_energy_n_mm2: f64,
        max_spindle_power_kw: f64,
        efficiency: f64,
    ) -> Result<Self, CamError> {
        let name_str = name.into();
        if name_str.is_empty() {
            return Err(CamError::InvalidCuttingParams { field: "material.name", reason: "must not be empty" });
        }
        if !specific_cutting_energy_n_mm2.is_finite() || specific_cutting_energy_n_mm2 <= 0.0 {
            return Err(CamError::InvalidCuttingParams {
                field: "specific_cutting_energy_n_mm2",
                reason: "must be finite and > 0",
            });
        }
        if !max_spindle_power_kw.is_finite() || max_spindle_power_kw <= 0.0 {
            return Err(CamError::InvalidCuttingParams {
                field: "max_spindle_power_kw",
                reason: "must be finite and > 0",
            });
        }
        if !efficiency.is_finite() || efficiency <= 0.0 || efficiency > 1.0 {
            return Err(CamError::InvalidCuttingParams {
                field: "efficiency",
                reason: "must be in (0, 1]",
            });
        }
        Ok(Self {
            name: name_str,
            specific_cutting_energy_n_mm2,
            max_spindle_power_kw,
            efficiency,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CuttingParams {
    pub spindle_rpm: f64,
    pub clamped_to_max_rpm: bool,
    pub feed_mm_min: f64,
    pub plunge_feed_mm_min: f64,
    pub mrr_cm3_min: f64,
    pub cutting_power_kw: f64,
    pub mrr_quantity: Quantity,
    pub power_quantity: Quantity,
}

pub fn solve_cutting_params(
    tool: &Tool,
    ap_mm: f64,
    ae_mm: f64,
    material: &MaterialCuttingSpec,
) -> Result<CuttingParams, CamError> {
    if !tool.diameter_mm.is_finite() || tool.diameter_mm <= 0.0 {
        return Err(CamError::InvalidTool { field: "diameter_mm", reason: "must be finite and > 0" });
    }
    if tool.flutes == 0 {
        return Err(CamError::InvalidTool { field: "flutes", reason: "must be >= 1" });
    }
    if !ap_mm.is_finite() || ap_mm <= 0.0 {
        return Err(CamError::InvalidCuttingParams { field: "ap_mm", reason: "must be finite and > 0" });
    }
    if ap_mm > tool.flute_length_mm {
        return Err(CamError::InvalidCuttingParams {
            field: "ap_mm",
            reason: "exceeds tool flute length",
        });
    }
    if !ae_mm.is_finite() || ae_mm <= 0.0 {
        return Err(CamError::InvalidCuttingParams { field: "ae_mm", reason: "must be finite and > 0" });
    }
    if ae_mm > tool.diameter_mm {
        return Err(CamError::InvalidCuttingParams {
            field: "ae_mm",
            reason: "exceeds tool diameter",
        });
    }
    if !material.specific_cutting_energy_n_mm2.is_finite()
        || material.specific_cutting_energy_n_mm2 <= 0.0
    {
        return Err(CamError::InvalidCuttingParams {
            field: "specific_cutting_energy_n_mm2",
            reason: "must be finite and > 0",
        });
    }
    if !material.max_spindle_power_kw.is_finite() || material.max_spindle_power_kw <= 0.0 {
        return Err(CamError::InvalidCuttingParams {
            field: "max_spindle_power_kw",
            reason: "must be finite and > 0",
        });
    }
    if !material.efficiency.is_finite() || material.efficiency <= 0.0 || material.efficiency > 1.0 {
        return Err(CamError::InvalidCuttingParams {
            field: "efficiency",
            reason: "must be in (0, 1]",
        });
    }

    let mm_unit = parse_unit("mm")?;
    let m_per_min_unit = parse_unit("m/min")?;
    let mm_per_min_unit = parse_unit("mm/min")?;
    let mpa_unit = parse_unit("MPa")?;
    let kw_unit = parse_unit("kW")?;

    let vc_q = Quantity::from_unit(tool.surface_speed_m_min, &m_per_min_unit)?;
    let d_q = Quantity::from_unit(tool.diameter_mm, &mm_unit)?;
    let omega_q = vc_q.checked_div(d_q)?;
    let freq_hz = omega_q.base / PI;
    let raw_rpm = freq_hz * 60.0;
    if !raw_rpm.is_finite() || raw_rpm <= 0.0 {
        return Err(CamError::InvalidCuttingParams {
            field: "spindle_rpm",
            reason: "computed RPM is non-finite or non-positive",
        });
    }

    let (spindle_rpm, clamped_to_max_rpm) = if raw_rpm > tool.max_rpm {
        (tool.max_rpm, true)
    } else {
        (raw_rpm, false)
    };

    let flutes_f64 = f64::from(tool.flutes);
    let feed_mm_min = spindle_rpm * flutes_f64 * tool.chip_load_mm;
    if !feed_mm_min.is_finite() || feed_mm_min <= 0.0 {
        return Err(CamError::InvalidCuttingParams {
            field: "feed_mm_min",
            reason: "computed feedrate is non-finite or non-positive",
        });
    }
    let plunge_ratio = match tool.kind {
        ToolKind::Drill => 0.5,
        ToolKind::Endmill | ToolKind::Ballnose => 0.25,
    };
    let plunge_feed_mm_min = feed_mm_min * plunge_ratio;

    let ap_q = Quantity::from_unit(ap_mm, &mm_unit)?;
    let ae_q = Quantity::from_unit(ae_mm, &mm_unit)?;
    let feed_q = Quantity::from_unit(feed_mm_min, &mm_per_min_unit)?;
    let area_q = ap_q.checked_mul(ae_q)?;
    let mrr_quantity = area_q.checked_mul(feed_q)?;
    let expected_mrr_dims = Dims::VOLUME.try_div(Dims::TIME)?;
    if mrr_quantity.dims != expected_mrr_dims {
        return Err(CamError::InvalidCuttingParams {
            field: "mrr_quantity",
            reason: "SI-8 dimension mismatch",
        });
    }
    let mrr_cm3_min = (ap_mm * ae_mm * feed_mm_min) / 1000.0;

    let kc_q = Quantity::from_unit(material.specific_cutting_energy_n_mm2, &mpa_unit)?;
    let raw_power_q = mrr_quantity.checked_mul(kc_q)?;
    let power_quantity = raw_power_q.scale(1.0 / material.efficiency)?;
    if power_quantity.dims != Dims::POWER {
        return Err(CamError::InvalidCuttingParams {
            field: "power_quantity",
            reason: "SI-8 dimension mismatch",
        });
    }
    let cutting_power_kw = power_quantity.in_unit(&kw_unit)?;
    if !cutting_power_kw.is_finite() || cutting_power_kw > material.max_spindle_power_kw {
        return Err(CamError::ExcessiveSpindlePower {
            required_kw: cutting_power_kw,
            limit_kw: material.max_spindle_power_kw,
        });
    }

    Ok(CuttingParams {
        spindle_rpm,
        clamped_to_max_rpm,
        feed_mm_min,
        plunge_feed_mm_min,
        mrr_cm3_min,
        cutting_power_kw,
        mrr_quantity,
        power_quantity,
    })
}

pub fn solve_cutting_params_kienzle(
    tool: &Tool,
    ap_mm: f64,
    ae_mm: f64,
    material: &crate::cam::physics::CuttingMaterial,
    max_spindle_power_kw: f64,
    efficiency: f64,
) -> Result<(CuttingParams, crate::cam::physics::CuttingPhysics), CamError> {
    let ratio = (ae_mm / tool.diameter_mm.max(0.1)).clamp(0.02, 1.0);
    let h_m = if ratio < 0.3 {
        tool.chip_load_mm * ratio.sqrt()
    } else {
        tool.chip_load_mm * ratio
    };
    let kc_eff = crate::cam::physics::kienzle_specific_force_n_mm2(material, h_m, 8.0);
    let mat_spec = MaterialCuttingSpec::new(material.name, kc_eff, max_spindle_power_kw, efficiency)?;
    let params = solve_cutting_params(tool, ap_mm, ae_mm, &mat_spec)?;
    let stickout = (3.5 * tool.diameter_mm).max(20.0);
    let physics = crate::cam::physics::milling_physics(
        material,
        crate::cam::physics::MillCutSpec {
            diameter_mm: tool.diameter_mm,
            flutes: tool.flutes,
            ap_mm,
            ae_mm,
            speed_m_min: tool.surface_speed_m_min,
            fz_mm: tool.chip_load_mm,
            stickout_mm: stickout,
            efficiency,
        },
    );
    Ok((params, physics))
}
