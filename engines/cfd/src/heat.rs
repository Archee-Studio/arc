use std::sync::LazyLock;

use serde::{Deserialize, Serialize};

use crate::error::CfdError;
use crate::network::{Fluid, LAMINAR_RE, is_zero, swamee_jain};

mod network;

pub use network::{branch_heat, free_sink, heat, solve_heat};

pub const KELVIN: f64 = 273.15;

const HEAT_JSON: &str = include_str!("../tables/heat.json");

static HEAT_DATA: LazyLock<Result<HeatData, String>> =
    LazyLock::new(|| serde_json::from_str(HEAT_JSON).map_err(|error| error.to_string()));

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Medium {
    Air,
    Water,
    IsoVg46Oil,
    IsoVg68Oil,
    HydraulicOil,
    DielectricFluid,
}

impl Medium {
    pub const ALL: [Self; 6] = [
        Self::Air,
        Self::Water,
        Self::IsoVg46Oil,
        Self::IsoVg68Oil,
        Self::HydraulicOil,
        Self::DielectricFluid,
    ];

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Air => "air",
            Self::Water => "water",
            Self::IsoVg46Oil => "iso_vg46_oil",
            Self::IsoVg68Oil => "iso_vg68_oil",
            Self::HydraulicOil => "hydraulic_oil",
            Self::DielectricFluid => "dielectric_fluid",
        }
    }

    #[must_use]
    pub const fn max_bulk_temp_c(self) -> f64 {
        match self {
            Self::Air => 226.85,
            Self::Water => 100.0,
            Self::IsoVg46Oil | Self::IsoVg68Oil => 95.0,
            Self::HydraulicOil => 85.0,
            Self::DielectricFluid => 105.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Correlation {
    Laminar,
    Transition,
    Gnielinski,
    DittusBoelter,
    PlateFin,
}

impl Correlation {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Laminar => "laminar",
            Self::Transition => "transition",
            Self::Gnielinski => "gnielinski",
            Self::DittusBoelter => "dittus_boelter",
            Self::PlateFin => "plate_fin",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Boundary {
    Flux,
    Wall,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeatDirection {
    Heating,
    Cooling,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AirSource {
    Table,
    Network,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PropertyPoint {
    #[serde(rename = "temperature_K")]
    pub temperature_k: f64,
    pub density_kg_m3: f64,
    #[serde(rename = "specific_heat_J_kgK")]
    pub specific_heat_j_kgk: f64,
    #[serde(rename = "viscosity_Pa_s")]
    pub viscosity_pa_s: f64,
    #[serde(rename = "conductivity_W_mK")]
    pub conductivity_w_mk: f64,
}

impl PropertyPoint {
    #[must_use]
    pub fn prandtl(self) -> f64 {
        self.viscosity_pa_s * self.specific_heat_j_kgk / self.conductivity_w_mk
    }

    #[must_use]
    pub fn kinematic_viscosity_m2_s(self) -> f64 {
        self.viscosity_pa_s / self.density_kg_m3
    }
}

pub fn astm_d341_viscosity_cst(temperature_k: f64, a: f64, b: f64) -> Result<f64, CfdError> {
    if !temperature_k.is_finite() || temperature_k <= 0.0 || !a.is_finite() || !b.is_finite() {
        return Err(CfdError::OutOfTable(
            "ASTM D341 requires finite positive temperature_K and finite parameters".to_owned(),
        ));
    }
    let inner = a - b * temperature_k.log10();
    let nu = 10.0_f64.powf(10.0_f64.powf(inner)) - 0.7;
    if !nu.is_finite() || nu <= 0.0 {
        return Err(CfdError::OutOfTable(
            "ASTM D341 viscosity outside physical range".to_owned(),
        ));
    }
    Ok(nu)
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MediumTable {
    pub id: Medium,
    pub citation: String,
    pub points: Vec<PropertyPoint>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LaminarRule {
    pub nusselt_constant_flux: f64,
    pub nusselt_constant_wall: f64,
    pub citation: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GnielinskiRule {
    pub reynolds_offset: f64,
    pub denominator_coefficient: f64,
    pub reynolds_min: f64,
    pub reynolds_max: f64,
    pub prandtl_min: f64,
    pub prandtl_max: f64,
    pub citation: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DittusBoelterRule {
    pub coefficient: f64,
    pub reynolds_exponent: f64,
    pub prandtl_exponent_heating: f64,
    pub prandtl_exponent_cooling: f64,
    pub citation: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlateFinRule {
    pub developing_coefficient: f64,
    pub developed_divisor: f64,
    pub entry_coefficient: f64,
    pub blend_exponent: f64,
    pub citation: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FinRule {
    pub citation: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HeatData {
    pub media: Vec<MediumTable>,
    pub laminar: LaminarRule,
    pub gnielinski: GnielinskiRule,
    pub dittus_boelter: DittusBoelterRule,
    pub plate_fin: PlateFinRule,
    pub fin: FinRule,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Convection {
    pub nusselt: f64,
    pub correlation: Correlation,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BranchHeat {
    pub id: String,
    #[serde(rename = "heat_W")]
    pub heat_w: f64,
    #[serde(rename = "inlet_temperature_C")]
    pub inlet_temperature_c: f64,
    #[serde(rename = "outlet_temperature_C")]
    pub outlet_temperature_c: f64,
    #[serde(rename = "wall_temperature_C")]
    pub wall_temperature_c: f64,
    pub nusselt: f64,
    #[serde(rename = "h_W_m2K")]
    pub h_w_m2k: f64,
    pub correlation: Correlation,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SinkHeat {
    pub id: String,
    #[serde(rename = "heat_W")]
    pub heat_w: f64,
    pub mass_flow_kg_s: f64,
    pub channel_velocity_m_s: f64,
    pub channel_reynolds: f64,
    pub nusselt: f64,
    #[serde(rename = "h_W_m2K")]
    pub h_w_m2k: f64,
    pub fin_efficiency: f64,
    pub surface_efficiency: f64,
    #[serde(rename = "resistance_K_W")]
    pub resistance_k_w: f64,
    #[serde(rename = "inlet_temperature_C")]
    pub inlet_temperature_c: f64,
    #[serde(rename = "outlet_temperature_C")]
    pub outlet_temperature_c: f64,
    #[serde(rename = "base_temperature_C")]
    pub base_temperature_c: f64,
    pub air: AirSource,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NodeTemperature {
    pub id: String,
    #[serde(rename = "temperature_C")]
    pub temperature_c: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HeatSolution {
    pub branches: Vec<BranchHeat>,
    pub sinks: Vec<SinkHeat>,
    pub nodes: Vec<NodeTemperature>,
    pub energy_balance: f64,
}

impl HeatSolution {
    #[must_use]
    pub fn max_temperature_c(&self) -> f64 {
        let mut best: Option<f64> = None;
        for branch in &self.branches {
            best = Some(best.map_or(branch.wall_temperature_c, |cur| {
                cur.max(branch.wall_temperature_c)
            }));
        }
        for sink in &self.sinks {
            best = Some(best.map_or(sink.base_temperature_c, |cur| {
                cur.max(sink.base_temperature_c)
            }));
        }
        best.unwrap_or(-KELVIN)
    }
}

pub fn data() -> Result<&'static HeatData, CfdError> {
    HEAT_DATA
        .as_ref()
        .map_err(|message| CfdError::EmbeddedTable {
            table: "heat.json",
            message: message.clone(),
        })
}

pub fn medium(name: Medium) -> Result<&'static MediumTable, CfdError> {
    data()?
        .media
        .iter()
        .find(|table| table.id == name)
        .ok_or_else(|| CfdError::EmbeddedTable {
            table: "heat.json",
            message: format!("missing medium {}", name.as_str()),
        })
}

fn round_i32(value: f64) -> i32 {
    if !value.is_finite() {
        return 0;
    }
    let rounded = value.round();
    if rounded <= f64::from(i32::MIN) {
        return i32::MIN;
    }
    if rounded >= f64::from(i32::MAX) {
        return i32::MAX;
    }
    format!("{rounded:.0}").parse::<i32>().unwrap_or(0)
}

#[must_use]
pub(crate) fn fmt_g(value: f64) -> String {
    if is_zero(value) {
        return "0".to_owned();
    }
    let abs = value.abs();
    if !(1e-4..1e6).contains(&abs) {
        let raw = format!("{value:.5e}");
        if let Some((mantissa, exp)) = raw.split_once('e') {
            let trimmed = mantissa.trim_end_matches('0').trim_end_matches('.');
            let Ok(exp_num) = exp.parse::<i32>() else {
                return raw;
            };
            return if exp_num < 0 {
                format!("{trimmed}e-{:02}", exp_num.unsigned_abs())
            } else {
                format!("{trimmed}e+{exp_num:02}")
            };
        }
        return raw;
    }
    let exp = abs.log10().floor();
    let decimals = usize::try_from((5 - round_i32(exp)).max(0)).unwrap_or(0);
    let raw = format!("{value:.decimals$}");
    if raw.contains('.') {
        raw.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        raw
    }
}

pub fn properties(name: Medium, temperature_c: f64) -> Result<PropertyPoint, CfdError> {
    if !temperature_c.is_finite() {
        return Err(CfdError::OutOfTable(format!(
            "{} temperature must be finite",
            name.as_str()
        )));
    }
    let points = &medium(name)?.points;
    let (Some(first), Some(last)) = (points.first(), points.last()) else {
        return Err(CfdError::EmbeddedTable {
            table: "heat.json",
            message: format!("empty property table for {}", name.as_str()),
        });
    };
    let kelvin = temperature_c + KELVIN;
    let low = first.temperature_k;
    let high = last.temperature_k;
    if kelvin < low || kelvin > high {
        return Err(CfdError::OutOfTable(format!(
            "{} at {} C is outside its table ({} to {} C)",
            name.as_str(),
            fmt_g(temperature_c),
            fmt_g(low - KELVIN),
            fmt_g(high - KELVIN),
        )));
    }
    let upper = points
        .iter()
        .position(|point| point.temperature_k >= kelvin)
        .unwrap_or(points.len().saturating_sub(1));
    if upper == 0 {
        return Ok(PropertyPoint {
            temperature_k: kelvin,
            ..*first
        });
    }
    let (Some(a), Some(b)) = (points.get(upper - 1), points.get(upper)) else {
        return Err(CfdError::EmbeddedTable {
            table: "heat.json",
            message: "property interpolation index out of bounds".to_owned(),
        });
    };
    let share = (kelvin - a.temperature_k) / (b.temperature_k - a.temperature_k);
    let mix = |x: f64, y: f64| x + share * (y - x);
    Ok(PropertyPoint {
        temperature_k: kelvin,
        density_kg_m3: mix(a.density_kg_m3, b.density_kg_m3),
        specific_heat_j_kgk: mix(a.specific_heat_j_kgk, b.specific_heat_j_kgk),
        viscosity_pa_s: mix(a.viscosity_pa_s, b.viscosity_pa_s),
        conductivity_w_mk: mix(a.conductivity_w_mk, b.conductivity_w_mk),
    })
}

pub fn fluid(name: Medium, temperature_c: f64) -> Result<Fluid, CfdError> {
    let point = properties(name, temperature_c)?;
    Ok(Fluid {
        name: format!("{} {} C", name.as_str(), fmt_g(temperature_c)),
        density_kg_m3: point.density_kg_m3,
        viscosity_pa_s: point.viscosity_pa_s,
        conductivity_w_mk: Some(point.conductivity_w_mk),
        specific_heat_j_kgk: Some(point.specific_heat_j_kgk),
    })
}

pub fn gnielinski(reynolds: f64, prandtl: f64, darcy: f64) -> Result<f64, CfdError> {
    let rule = &data()?.gnielinski;
    let eighth = darcy / 8.0;
    Ok(eighth * (reynolds - rule.reynolds_offset) * prandtl
        / (1.0 + rule.denominator_coefficient * eighth.sqrt() * (prandtl.powf(2.0 / 3.0) - 1.0)))
}

pub fn dittus_boelter(
    reynolds: f64,
    prandtl: f64,
    direction: HeatDirection,
) -> Result<f64, CfdError> {
    let rule = &data()?.dittus_boelter;
    let exponent = match direction {
        HeatDirection::Heating => rule.prandtl_exponent_heating,
        HeatDirection::Cooling => rule.prandtl_exponent_cooling,
    };
    Ok(rule.coefficient * reynolds.powf(rule.reynolds_exponent) * prandtl.powf(exponent))
}

pub fn convection(
    reynolds: f64,
    prandtl: f64,
    relative_roughness: f64,
    boundary: Boundary,
    direction: HeatDirection,
) -> Result<Convection, CfdError> {
    let table = data()?;
    let laminar = match boundary {
        Boundary::Flux => table.laminar.nusselt_constant_flux,
        Boundary::Wall => table.laminar.nusselt_constant_wall,
    };
    if reynolds < LAMINAR_RE {
        return Ok(Convection {
            nusselt: laminar,
            correlation: Correlation::Laminar,
        });
    }
    let rule = &table.gnielinski;
    if reynolds < rule.reynolds_min {
        let start = rule.reynolds_min;
        let turbulent = gnielinski(start, prandtl, swamee_jain(start, relative_roughness))?;
        let share = (reynolds - LAMINAR_RE) / (start - LAMINAR_RE);
        return Ok(Convection {
            nusselt: (1.0 - share) * laminar + share * turbulent,
            correlation: Correlation::Transition,
        });
    }
    if reynolds <= rule.reynolds_max && prandtl >= rule.prandtl_min && prandtl <= rule.prandtl_max {
        let darcy = swamee_jain(reynolds, relative_roughness);
        return Ok(Convection {
            nusselt: gnielinski(reynolds, prandtl, darcy)?,
            correlation: Correlation::Gnielinski,
        });
    }
    Ok(Convection {
        nusselt: dittus_boelter(reynolds, prandtl, direction)?,
        correlation: Correlation::DittusBoelter,
    })
}

pub fn plate_fin_nusselt(channel_reynolds: f64, prandtl: f64) -> Result<f64, CfdError> {
    if !channel_reynolds.is_finite()
        || channel_reynolds <= 0.0
        || !prandtl.is_finite()
        || prandtl <= 0.0
    {
        return Ok(0.0);
    }
    let rule = &data()?.plate_fin;
    let developed = channel_reynolds * prandtl / rule.developed_divisor;
    let root_re = channel_reynolds.sqrt();
    let developing = rule.developing_coefficient
        * root_re
        * prandtl.powf(1.0 / 3.0)
        * (1.0 + rule.entry_coefficient / root_re).sqrt();
    let n = rule.blend_exponent;
    Ok((developed.powf(-n) + developing.powf(-n)).powf(-1.0 / n))
}
