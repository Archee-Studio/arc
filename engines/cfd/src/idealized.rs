use serde::{Deserialize, Serialize};

use crate::error::CfdError;
use crate::heat::fmt_g;
use crate::network::{Branch, FlowCase, Fluid, Network, Node, is_valid_id};

mod graph;

pub use graph::idealize_runs;

pub const ELBOW_90: &str = "elbow_90_standard";
pub const TEE_RUN: &str = "tee_run";
pub const TEE_BRANCH: &str = "tee_branch";

const ANGLE_DEG_TOL: f64 = 1e-6;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tee {
    Run,
    Branch,
}

impl Tee {
    #[must_use]
    pub const fn fitting_id(self) -> &'static str {
        match self {
            Self::Run => TEE_RUN,
            Self::Branch => TEE_BRANCH,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mark {
    pub name: String,
    pub at_m: [f64; 3],
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DuctRun {
    pub id: String,
    pub points_m: Vec<[f64; 3]>,
    pub diameter_m: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DuctBranch {
    pub id: String,
    pub from_node: String,
    pub to_node: String,
    pub length_m: f64,
    pub diameter_m: f64,
    #[serde(default)]
    pub bends_deg: Vec<f64>,
    #[serde(default)]
    pub tee: Option<Tee>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DuctNetwork {
    pub nodes: Vec<String>,
    pub branches: Vec<DuctBranch>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct IdealizedDuct {
    pub model: DuctNetwork,
    pub assumptions: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FlowFrom {
    pub runs: Vec<DuctRun>,
    #[serde(default)]
    pub marks: Vec<Mark>,
    pub fluid: Fluid,
    pub roughness_m: f64,
    pub flow_cases: Vec<FlowCase>,
}

impl FlowFrom {
    pub fn validate(&self) -> Result<(), CfdError> {
        self.fluid.validate()?;
        if !self.roughness_m.is_finite() || self.roughness_m < 0.0 {
            return Err(CfdError::Validation(
                "roughness_m must be finite and non-negative".to_owned(),
            ));
        }
        if self.flow_cases.is_empty() {
            return Err(CfdError::Validation(
                "flow_cases must not be empty".to_owned(),
            ));
        }
        for case in &self.flow_cases {
            case.validate()?;
        }
        for mark in &self.marks {
            if !is_valid_id(&mark.name) {
                return Err(CfdError::Validation(format!(
                    "invalid mark name {:?}",
                    mark.name
                )));
            }
            if !mark.at_m.iter().all(|v| v.is_finite()) {
                return Err(CfdError::Validation(format!(
                    "mark {} coordinates must be finite",
                    mark.name
                )));
            }
        }
        for run in &self.runs {
            if !is_valid_id(&run.id) {
                return Err(CfdError::Validation(format!(
                    "invalid duct run id {:?}",
                    run.id
                )));
            }
            if run.points_m.len() < 2 {
                return Err(CfdError::Validation(format!(
                    "duct run {} needs at least 2 points",
                    run.id
                )));
            }
            if !run.diameter_m.is_finite() || run.diameter_m <= 0.0 {
                return Err(CfdError::Validation(format!(
                    "duct run {} diameter_m must be positive",
                    run.id
                )));
            }
            for point in &run.points_m {
                if !point.iter().all(|v| v.is_finite()) {
                    return Err(CfdError::Validation(format!(
                        "duct run {} points must be finite",
                        run.id
                    )));
                }
            }
        }
        Ok(())
    }
}

pub(super) fn same_angle(a: f64, b: f64) -> bool {
    (a - b).abs() <= ANGLE_DEG_TOL
}

fn branch_fittings(branch: &DuctBranch) -> Result<Vec<String>, CfdError> {
    let mut names = Vec::with_capacity(branch.bends_deg.len() + usize::from(branch.tee.is_some()));
    for &turn in &branch.bends_deg {
        if !same_angle(turn, 90.0) {
            return Err(CfdError::UnlistedFitting(format!(
                "branch {}: a {} degree bend has no K in fittings.json",
                branch.id,
                fmt_g(turn)
            )));
        }
        names.push(ELBOW_90.to_owned());
    }
    if let Some(tee) = branch.tee {
        names.push(tee.fitting_id().to_owned());
    }
    Ok(names)
}

pub fn network_of(duct: &DuctNetwork, spec: &FlowFrom) -> Result<Network, CfdError> {
    let nodes = duct
        .nodes
        .iter()
        .map(|id| Node { id: id.clone() })
        .collect();
    let mut branches = Vec::with_capacity(duct.branches.len());
    for branch in &duct.branches {
        branches.push(Branch {
            id: branch.id.clone(),
            from_node: branch.from_node.clone(),
            to_node: branch.to_node.clone(),
            length_m: branch.length_m,
            diameter_m: branch.diameter_m,
            roughness_m: spec.roughness_m,
            fittings: branch_fittings(branch)?,
            heat: None,
        });
    }
    let network = Network {
        fluid: spec.fluid.clone(),
        nodes,
        branches,
        flow_cases: spec.flow_cases.clone(),
        heat_sinks: Vec::new(),
    };
    network.validate()?;
    Ok(network)
}
