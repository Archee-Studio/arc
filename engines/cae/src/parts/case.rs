use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use super::{Dof, Id, PartError, finite};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Support {
    pub node: Id,
    pub dofs: Vec<Dof>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prescribed: Option<Vec<Prescribed>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Prescribed {
    pub dof: Dof,
    pub value: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NodalLoad {
    pub node: Id,
    #[serde(rename = "force_N", default)]
    pub force_n: [f64; 3],
    #[serde(rename = "moment_Nm", default)]
    pub moment_nm: [f64; 3],
}

impl NodalLoad {
    #[must_use]
    pub fn components(&self) -> [f64; 6] {
        let [fx, fy, fz] = self.force_n;
        let [mx, my, mz] = self.moment_nm;
        [fx, fy, fz, mx, my, mz]
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LoadCase {
    pub id: Id,
    pub loads: Vec<NodalLoad>,
}

pub(super) fn check_supports(part: &'static str, supports: &[Support]) -> Result<(), PartError> {
    if supports.is_empty() {
        return Err(invalid(part, "supports", "at least one support is needed"));
    }
    let mut nodes = BTreeSet::new();
    for support in supports {
        if !nodes.insert(&support.node) {
            return Err(invalid(
                part,
                "supports.node",
                &format!("duplicate support node {}", support.node),
            ));
        }
        if support.dofs.is_empty() {
            return Err(invalid(
                part,
                "supports.dofs",
                &format!("support {} holds no degree of freedom", support.node),
            ));
        }
        let mut held = BTreeSet::new();
        for dof in &support.dofs {
            if !held.insert(*dof) {
                return Err(invalid(
                    part,
                    "supports.dofs",
                    &format!("support {} repeats {}", support.node, dof.as_str()),
                ));
            }
        }
        for prescribed in support.prescribed.iter().flatten() {
            if !held.contains(&prescribed.dof) {
                return Err(invalid(
                    part,
                    "supports.prescribed.dof",
                    &format!(
                        "support {} prescribes {}, which it does not hold",
                        support.node,
                        prescribed.dof.as_str()
                    ),
                ));
            }
            finite(prescribed.value, part, "supports.prescribed.value")?;
        }
    }
    Ok(())
}

impl LoadCase {
    pub fn validate(&self) -> Result<(), PartError> {
        check_loads("load_case", &self.loads)
    }
}

pub(super) fn check_loads(part: &'static str, loads: &[NodalLoad]) -> Result<(), PartError> {
    if loads.is_empty() {
        return Err(invalid(
            part,
            "loads",
            "a load case needs at least one load",
        ));
    }
    for load in loads {
        for component in load.components() {
            finite(component, part, "loads.force_N/moment_Nm")?;
        }
    }
    Ok(())
}

fn invalid(part: &'static str, field: &'static str, reason: &str) -> PartError {
    PartError::Invalid {
        part,
        field,
        reason: reason.to_owned(),
    }
}
