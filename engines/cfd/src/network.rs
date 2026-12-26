use std::collections::BTreeMap;
use std::f64::consts::LN_10;
use std::num::FpCategory;
use std::sync::LazyLock;

use serde::{Deserialize, Serialize};

use crate::error::CfdError;

mod validate;

pub use validate::is_valid_id;

pub const MAX_BRANCHES: usize = 500;
pub const LAMINAR_RE: f64 = 2300.0;
pub const TURBULENT_RE: f64 = 4000.0;
pub const TOLERANCE: f64 = 1e-10;
pub const MAX_ITERATIONS: usize = 100;
pub const PIVOT_FLOOR: f64 = 1e-300;
pub const ABSOLUTE_ZERO_C: f64 = -273.15;
pub(crate) const F_LAM_2300: f64 = 64.0 / LAMINAR_RE;
pub(crate) const SWAMEE_JAIN_NUM: f64 = 0.25 * LN_10 * LN_10;

const FITTINGS_JSON: &str = include_str!("../tables/fittings.json");

static FITTINGS_TABLE: LazyLock<Result<BTreeMap<String, Fitting>, String>> = LazyLock::new(|| {
    let table: FittingTable =
        serde_json::from_str(FITTINGS_JSON).map_err(|error| error.to_string())?;
    let mut map = BTreeMap::new();
    for fitting in table.fittings {
        map.insert(fitting.id.clone(), fitting);
    }
    Ok(map)
});

#[must_use]
pub(crate) fn is_zero(value: f64) -> bool {
    value.classify() == FpCategory::Zero
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fluid {
    pub name: String,
    pub density_kg_m3: f64,
    #[serde(rename = "viscosity_Pa_s")]
    pub viscosity_pa_s: f64,
    #[serde(default, rename = "conductivity_W_mK")]
    pub conductivity_w_mk: Option<f64>,
    #[serde(default, rename = "specific_heat_J_kgK")]
    pub specific_heat_j_kgk: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Node {
    pub id: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WallHeat {
    #[serde(default, rename = "heat_W")]
    pub heat_w: Option<f64>,
    #[serde(default, rename = "wall_temperature_C")]
    pub wall_temperature_c: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Branch {
    pub id: String,
    pub from_node: String,
    pub to_node: String,
    pub length_m: f64,
    pub diameter_m: f64,
    pub roughness_m: f64,
    #[serde(default)]
    pub fittings: Vec<String>,
    #[serde(default)]
    pub heat: Option<WallHeat>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HeatSink {
    pub id: String,
    pub base_width_m: f64,
    pub base_length_m: f64,
    pub fin_height_m: f64,
    pub fin_thickness_m: f64,
    pub fin_count: u32,
    #[serde(rename = "conductivity_W_mK")]
    pub conductivity_w_mk: f64,
    #[serde(rename = "heat_load_W")]
    pub heat_load_w: f64,
    #[serde(default)]
    pub approach_velocity_m_s: Option<f64>,
    #[serde(default)]
    pub branch: Option<String>,
}

impl HeatSink {
    #[must_use]
    pub fn spacing_m(&self) -> f64 {
        if self.fin_count < 2 {
            return 0.0;
        }
        let count = f64::from(self.fin_count);
        let channels = f64::from(self.fin_count - 1);
        (self.base_width_m - count * self.fin_thickness_m) / channels
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NodeFlow {
    pub node: String,
    pub flow_kg_s: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NodePressure {
    pub node: String,
    #[serde(rename = "pressure_Pa")]
    pub pressure_pa: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FlowCase {
    pub id: String,
    pub pressures: Vec<NodePressure>,
    #[serde(default)]
    pub flows: Vec<NodeFlow>,
    #[serde(default, rename = "available_head_Pa")]
    pub available_head_pa: Option<f64>,
    #[serde(default)]
    pub velocity_limit_m_s: Option<f64>,
    #[serde(default, rename = "inlet_temperature_C")]
    pub inlet_temperature_c: Option<f64>,
    #[serde(default, rename = "ambient_temperature_C")]
    pub ambient_temperature_c: Option<f64>,
    #[serde(default, rename = "temperature_limit_C")]
    pub temperature_limit_c: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fitting {
    pub id: String,
    pub label: String,
    pub k: f64,
    pub citation: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FittingTable {
    pub fittings: Vec<Fitting>,
}

pub fn fittings() -> Result<&'static BTreeMap<String, Fitting>, CfdError> {
    FITTINGS_TABLE
        .as_ref()
        .map_err(|message| CfdError::EmbeddedTable {
            table: "fittings.json",
            message: message.clone(),
        })
}

pub fn minor_k(branch: &Branch) -> Result<f64, CfdError> {
    let table = fittings()?;
    let mut total = 0.0;
    for name in &branch.fittings {
        let fitting = table.get(name).ok_or_else(|| {
            CfdError::Validation(format!("branch {} names unknown fitting {name}", branch.id))
        })?;
        total += fitting.k;
    }
    Ok(total)
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Network {
    pub fluid: Fluid,
    pub nodes: Vec<Node>,
    pub branches: Vec<Branch>,
    #[serde(default)]
    pub flow_cases: Vec<FlowCase>,
    #[serde(default)]
    pub heat_sinks: Vec<HeatSink>,
}

impl Network {
    pub fn from_json(text: &str) -> Result<Self, CfdError> {
        let network: Self = serde_json::from_str(text)?;
        network.validate()?;
        Ok(network)
    }

    #[must_use]
    pub fn ducted_heat(&self) -> bool {
        self.branches.iter().any(|branch| branch.heat.is_some())
            || self.heat_sinks.iter().any(|sink| sink.branch.is_some())
    }

    #[must_use]
    pub fn has_heat(&self) -> bool {
        self.ducted_heat() || !self.heat_sinks.is_empty()
    }

    pub fn case(&self, case_id: &str) -> Result<&FlowCase, CfdError> {
        self.flow_cases
            .iter()
            .find(|case| case.id == case_id)
            .ok_or_else(|| CfdError::UnknownCase(case_id.to_owned()))
    }

    pub fn for_case(&self, case_id: &str) -> Result<Self, CfdError> {
        let case = self.case(case_id)?.clone();
        Ok(Self {
            fluid: self.fluid.clone(),
            nodes: self.nodes.clone(),
            branches: self.branches.clone(),
            flow_cases: vec![case],
            heat_sinks: self.heat_sinks.clone(),
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Regime {
    Laminar,
    Transition,
    Turbulent,
}

impl Regime {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Laminar => "laminar",
            Self::Transition => "transition",
            Self::Turbulent => "turbulent",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BranchResult {
    pub id: String,
    pub mass_flow_kg_s: f64,
    pub velocity_m_s: f64,
    pub reynolds: f64,
    pub friction_factor: f64,
    pub regime: Regime,
    pub minor_k: f64,
    #[serde(rename = "pressure_drop_Pa")]
    pub pressure_drop_pa: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NodeResult {
    pub id: String,
    #[serde(rename = "pressure_Pa")]
    pub pressure_pa: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NetworkSolution {
    pub case: String,
    pub branches: Vec<BranchResult>,
    pub nodes: Vec<NodeResult>,
    pub iterations: usize,
    pub residual: f64,
    pub mass_balance: f64,
}

impl NetworkSolution {
    #[must_use]
    pub fn pressure_spread_pa(&self) -> f64 {
        let mut iter = self.nodes.iter().map(|node| node.pressure_pa);
        let Some(first) = iter.next() else {
            return 0.0;
        };
        let (min_p, max_p) = iter.fold((first, first), |(lo, hi), p| (lo.min(p), hi.max(p)));
        max_p - min_p
    }

    #[must_use]
    pub fn max_velocity_m_s(&self) -> f64 {
        self.branches
            .iter()
            .map(|branch| branch.velocity_m_s.abs())
            .fold(0.0_f64, f64::max)
    }
}

#[must_use]
pub fn regime(reynolds: f64) -> Regime {
    if reynolds < LAMINAR_RE {
        Regime::Laminar
    } else if reynolds > TURBULENT_RE {
        Regime::Turbulent
    } else {
        Regime::Transition
    }
}

#[must_use]
pub fn swamee_jain(reynolds: f64, relative_roughness: f64) -> f64 {
    if !reynolds.is_finite() || reynolds <= 0.0 || !relative_roughness.is_finite() {
        return 0.0;
    }
    let ln_u = (relative_roughness.max(0.0) / 3.7 + 5.74 / reynolds.powf(0.9)).ln();
    if !ln_u.is_finite() || ln_u == 0.0 {
        return 0.0;
    }
    SWAMEE_JAIN_NUM / (ln_u * ln_u)
}

#[must_use]
pub fn friction(reynolds: f64, relative_roughness: f64) -> f64 {
    if !reynolds.is_finite() || reynolds <= 0.0 || !relative_roughness.is_finite() {
        return 0.0;
    }
    if reynolds < LAMINAR_RE {
        return 64.0 / reynolds;
    }
    if reynolds > TURBULENT_RE {
        return swamee_jain(reynolds, relative_roughness);
    }
    let share = (reynolds - LAMINAR_RE) / (TURBULENT_RE - LAMINAR_RE);
    (1.0 - share) * F_LAM_2300 + share * swamee_jain(TURBULENT_RE, relative_roughness)
}
