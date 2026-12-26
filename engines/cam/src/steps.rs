use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::tables::{SourceRef, TableError};

mod feature;
mod plan;
mod refs;

pub use feature::{CamOp, Feature, Form, HINT, Row, Sourced, features};
pub use plan::{plan_feature, resolve_feature};
pub use refs::{CatalogueRef, DepthRef, Lead, TapMethod};

pub const CATALOGUE_REL_TOL: f64 = 1e-9;
pub const NUMERICAL_ABS_TOL: f64 = 1e-9;
pub const NUMERICAL_REL_TOL: f64 = 1e-9;

#[must_use]
pub fn same_catalogue(left: f64, right: f64) -> bool {
    left.is_finite()
        && right.is_finite()
        && (left - right).abs() <= CATALOGUE_REL_TOL * left.abs().max(right.abs())
}

#[must_use]
pub fn same_numerical(left: f64, right: f64) -> bool {
    left.is_finite()
        && right.is_finite()
        && (left - right).abs()
            <= (NUMERICAL_REL_TOL * left.abs().max(right.abs())).max(NUMERICAL_ABS_TOL)
}

#[derive(Clone, Debug, Error, PartialEq)]
pub enum ToolpathError {
    #[error("{0}")]
    Invalid(String),
    #[error("table lookup failed: {0}")]
    Table(#[from] TableError),
    #[error("json error: {0}")]
    Json(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StepKind {
    Drill,
    Chamfer,
    Tap,
}

impl StepKind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Drill => "drill",
            Self::Chamfer => "chamfer",
            Self::Tap => "tap",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StockEnvelope {
    pub part: String,
    pub x_min: f64,
    pub x_max: f64,
    pub y_min: f64,
    pub y_max: f64,
    pub top: f64,
    pub thickness: f64,
    #[serde(default)]
    pub exit_clearance: f64,
}

impl StockEnvelope {
    pub fn validate(&self) -> Result<(), ToolpathError> {
        if self.part.is_empty() {
            return Err(ToolpathError::Invalid(
                "stock part must not be empty".to_owned(),
            ));
        }
        let values = [
            self.x_min,
            self.x_max,
            self.y_min,
            self.y_max,
            self.top,
            self.thickness,
            self.exit_clearance,
        ];
        if !values.into_iter().all(f64::is_finite) {
            return Err(ToolpathError::Invalid(
                "stock envelope contains a non-finite value".to_owned(),
            ));
        }
        if !(self.x_min < self.x_max && self.y_min < self.y_max) {
            return Err(ToolpathError::Invalid("invalid stock envelope".to_owned()));
        }
        if self.thickness <= 0.0 {
            return Err(ToolpathError::Invalid(
                "stock thickness must be positive".to_owned(),
            ));
        }
        if self.exit_clearance < 0.0 {
            return Err(ToolpathError::Invalid(
                "stock exit_clearance must be non-negative".to_owned(),
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CellTool {
    pub kind: StepKind,
    pub number: u32,
    pub diameter: f64,
    pub reach: f64,
    pub rpm: u32,
    pub feed: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub angle: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pitch: Option<f64>,
}

impl CellTool {
    pub fn validate(&self) -> Result<(), ToolpathError> {
        if self.number == 0 || self.rpm == 0 {
            return Err(ToolpathError::Invalid(
                "tool number and rpm must be positive".to_owned(),
            ));
        }
        if !(self.diameter.is_finite()
            && self.diameter > 0.0
            && self.reach.is_finite()
            && self.reach > 0.0
            && self.feed.is_finite()
            && self.feed > 0.0)
        {
            return Err(ToolpathError::Invalid(
                "tool diameter, reach, and feed must be finite and positive".to_owned(),
            ));
        }
        if let Some(angle) = self.angle
            && !(angle.is_finite() && angle > 0.0)
        {
            return Err(ToolpathError::Invalid(
                "tool angle must be finite and positive".to_owned(),
            ));
        }
        if let Some(pitch) = self.pitch
            && !(pitch.is_finite() && pitch > 0.0)
        {
            return Err(ToolpathError::Invalid(
                "tool pitch must be finite and positive".to_owned(),
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DrillCycle {
    G81,
}

impl DrillCycle {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::G81 => "G81",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TapCycle {
    G84,
}

impl TapCycle {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::G84 => "G84",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SyncTap {
    M29,
}

impl SyncTap {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::M29 => "M29",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Target {
    pub name: String,
    pub drill_cycle: DrillCycle,
    pub chamfer_cycle: DrillCycle,
    pub tap_cycle: TapCycle,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sync_tap: Option<SyncTap>,
    pub max_feed: f64,
    pub max_rpm: u32,
    pub retract: f64,
    pub clearance: f64,
    pub tools: Vec<CellTool>,
}

impl Target {
    pub fn validate(&self) -> Result<(), ToolpathError> {
        if self.tools.is_empty() {
            return Err(ToolpathError::Invalid(
                "target must define at least one tool".to_owned(),
            ));
        }
        if self.max_rpm == 0
            || !(self.max_feed.is_finite()
                && self.max_feed > 0.0
                && self.retract.is_finite()
                && self.retract > 0.0
                && self.clearance.is_finite()
                && self.clearance > 0.0)
        {
            return Err(ToolpathError::Invalid(
                "target limits, retract, and clearance must be positive".to_owned(),
            ));
        }
        for tool in &self.tools {
            tool.validate()?;
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StockState {
    pub pilot_depth: f64,
    pub mouth_diameter: f64,
    pub full_thread: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum StepOp {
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
        method: TapMethod,
        lead: Lead,
        full_depth: f64,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Workingstep {
    pub feature: String,
    pub operation: StepOp,
    pub kind: StepKind,
    pub x: f64,
    pub y: f64,
    pub depth: f64,
    pub swept_diameter: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pitch: Option<f64>,
    pub through: bool,
    pub tool: CellTool,
    pub feed: f64,
    pub before: StockState,
    pub after: StockState,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Hand {
    Right,
    Left,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum BottomForm {
    Flat,
    Cone { tip_angle: f64 },
    Spherical,
    Tool { tool_ref: CatalogueRef },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum HoleForm {
    Through,
    Blind { bottom: BottomForm },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ThreadInput {
    pub designation: CatalogueRef,
    pub internal: bool,
    pub hand: Hand,
    pub full_length: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Placement {
    pub origin: [f64; 3],
    pub axis: [f64; 3],
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum PlanOp {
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
        method: TapMethod,
        lead: Lead,
        full_depth: f64,
    },
    Assemble {
        step: String,
    },
    Unsupported {
        name: String,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlanFeature {
    pub id: String,
    pub part: String,
    pub placement: Option<Placement>,
    pub hole: Option<HoleForm>,
    pub thread: Option<ThreadInput>,
    pub operations: Vec<PlanOp>,
    pub sources: Vec<SourceRef>,
}

impl PlanFeature {
    #[must_use]
    pub fn label(&self) -> String {
        if self.id.is_empty() {
            self.part.clone()
        } else {
            format!("{}.{}", self.part, self.id)
        }
    }
}
