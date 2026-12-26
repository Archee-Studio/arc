use arc_design::{Node, Scale, read};
use serde::Deserialize;
use serde_json::Value as Json;

use super::ToolpathError;
use super::refs::{DepthRef, Lead, TapMethod};

pub const HINT: &str = "cam";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Form {
    Through,
    Blind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub table: String,
    pub row: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Known {
    Drill {
        diameter: f64,
        depth: f64,
        #[serde(default)]
        depth_ref: DepthRef,
        point_angle: f64,
        #[serde(default)]
        wall_taper: f64,
    },
    Chamfer {
        size: f64,
        angle: f64,
    },
    Tap {
        diameter: f64,
        pitch: f64,
        full_depth: f64,
        lead: Lead,
        method: TapMethod,
    },
    Assemble {
        step: String,
    },
    Pocket {
        width: f64,
        length: f64,
        depth: f64,
        tool_radius: f64,
        #[serde(default)]
        corner_radius: Option<f64>,
        #[serde(default)]
        stepover: Option<f64>,
        #[serde(default)]
        stepdown: Option<f64>,
        #[serde(default)]
        max_depth_ratio: Option<f64>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub enum CamOp {
    Drill {
        diameter: f64,
        depth: f64,
        depth_ref: DepthRef,
        point_angle: f64,
        wall_taper: f64,
    },
    Chamfer {
        size: f64,
        angle: f64,
    },
    Tap {
        diameter: f64,
        pitch: f64,
        full_depth: f64,
        lead: Lead,
        method: TapMethod,
    },
    Assemble {
        step: String,
    },
    Pocket {
        width: f64,
        length: f64,
        depth: f64,
        tool_radius: f64,
        corner_radius: Option<f64>,
        stepover: Option<f64>,
        stepdown: Option<f64>,
        max_depth_ratio: Option<f64>,
    },
    Other {
        kind: String,
    },
}

impl From<Known> for CamOp {
    fn from(known: Known) -> Self {
        match known {
            Known::Drill {
                diameter,
                depth,
                depth_ref,
                point_angle,
                wall_taper,
            } => Self::Drill {
                diameter,
                depth,
                depth_ref,
                point_angle,
                wall_taper,
            },
            Known::Chamfer { size, angle } => Self::Chamfer { size, angle },
            Known::Tap {
                diameter,
                pitch,
                full_depth,
                lead,
                method,
            } => Self::Tap {
                diameter,
                pitch,
                full_depth,
                lead,
                method,
            },
            Known::Assemble { step } => Self::Assemble { step },
            Known::Pocket {
                width,
                length,
                depth,
                tool_radius,
                corner_radius,
                stepover,
                stepdown,
                max_depth_ratio,
            } => Self::Pocket {
                width,
                length,
                depth,
                tool_radius,
                corner_radius,
                stepover,
                stepdown,
                max_depth_ratio,
            },
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Sourced {
    pub operation: CamOp,
    pub source: Row,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Feature {
    pub id: String,
    pub origin: [f64; 3],
    pub axis: [f64; 3],
    pub form: Form,
    pub operations: Vec<Sourced>,
}

fn invalid(id: &str, why: &str) -> ToolpathError {
    ToolpathError::Invalid(format!("feature {id}: {why}"))
}

fn sourced(id: &str, item: &Json) -> Result<Sourced, ToolpathError> {
    let text = item
        .get("source")
        .and_then(Json::as_str)
        .ok_or_else(|| invalid(id, "each operation needs source = \"table#row\""))?;
    let (table, row) = text
        .split_once('#')
        .filter(|(table, row)| !table.trim().is_empty() && !row.trim().is_empty())
        .ok_or_else(|| invalid(id, "each operation needs source = \"table#row\""))?;
    let kind = item.get("kind").and_then(Json::as_str).unwrap_or_default();
    let operation = if matches!(kind, "drill" | "chamfer" | "tap" | "assemble" | "pocket") {
        let known: Known = serde_json::from_value(item.clone())
            .map_err(|error| invalid(id, &format!("{kind}: {error}")))?;
        known.into()
    } else {
        CamOp::Other {
            kind: kind.to_owned(),
        }
    };
    Ok(Sourced {
        operation,
        source: Row {
            table: table.to_owned(),
            row: row.to_owned(),
        },
    })
}

pub fn features(node: &Node) -> Result<Vec<Feature>, ToolpathError> {
    let Some(hint) = node.fact(HINT) else {
        return Ok(Vec::new());
    };
    if hint.field("stock").is_some() && hint.field("operations").is_none() {
        return Ok(Vec::new());
    }
    let name = node.name.clone();
    let shown: Json = read(hint, Scale::Millimetres).map_err(|error| invalid(&name, &error))?;
    let form: Form = shown
        .get("form")
        .cloned()
        .map(serde_json::from_value)
        .transpose()
        .map_err(|error| invalid(&name, &format!("form: {error}")))?
        .ok_or_else(|| invalid(&name, "form is through or blind"))?;
    let items = shown
        .get("operations")
        .and_then(Json::as_array)
        .ok_or_else(|| invalid(&name, "operations is a list"))?;
    let operations = items
        .iter()
        .map(|item| sourced(&name, item))
        .collect::<Result<Vec<_>, _>>()?;
    if node.poses.is_empty() {
        return Err(invalid(&name, "it is not placed"));
    }
    let many = node.poses.len() > 1;
    Ok(node
        .poses
        .iter()
        .enumerate()
        .map(|(index, pose)| Feature {
            id: if many {
                format!("{name}_{}", index + 1)
            } else {
                name.clone()
            },
            origin: [pose.at.x, pose.at.y, pose.at.z],
            axis: [pose.x.x, pose.x.y, pose.x.z],
            form,
            operations: operations.clone(),
        })
        .collect())
}
