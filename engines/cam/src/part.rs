use serde::{Deserialize, Serialize};

use crate::error::CamError;
use crate::geom::{Bounds2, Point3};
use crate::id::PartId;
use crate::toolpath::Toolpath;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PartKind {
    Stock,
    Setup,
    Tool,
    Operation,
    Toolpath,
    Fixture,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "data", rename_all = "snake_case")]
pub enum Part {
    Stock(Stock),
    Setup(Setup),
    Tool(Tool),
    Operation(Operation),
    Toolpath(Toolpath),
    Fixture(Fixture),
}

impl Part {
    pub fn kind(&self) -> PartKind {
        match self {
            Self::Stock(_) => PartKind::Stock,
            Self::Setup(_) => PartKind::Setup,
            Self::Tool(_) => PartKind::Tool,
            Self::Operation(_) => PartKind::Operation,
            Self::Toolpath(_) => PartKind::Toolpath,
            Self::Fixture(_) => PartKind::Fixture,
        }
    }

    pub fn id(&self) -> &PartId {
        match self {
            Self::Stock(part) => &part.id,
            Self::Setup(part) => &part.id,
            Self::Tool(part) => &part.id,
            Self::Operation(part) => &part.id,
            Self::Toolpath(part) => &part.id,
            Self::Fixture(part) => &part.id,
        }
    }

    pub fn validate(&self) -> Result<(), CamError> {
        match self {
            Self::Stock(part) => part.validate(),
            Self::Setup(part) => part.validate(),
            Self::Tool(part) => part.validate(),
            Self::Operation(part) => part.validate(),
            Self::Toolpath(part) => part.validate(),
            Self::Fixture(part) => part.validate(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stock {
    pub id: PartId,
    pub footprint: Bounds2,
    pub top: f64,
    pub thickness: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material: Option<String>,
}

impl Stock {
    pub fn bottom(&self) -> f64 {
        self.top - self.thickness
    }

    pub fn validate(&self) -> Result<(), CamError> {
        if !self.footprint.is_valid() {
            return Err(CamError::StockEnvelope);
        }
        if !self.top.is_finite() {
            return Err(CamError::NotFinite {
                what: "stock top",
                value: self.top,
            });
        }
        if !(self.thickness.is_finite() && self.thickness > 0.0) {
            return Err(CamError::NotPositive {
                what: "stock thickness",
                value: self.thickness,
            });
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Setup {
    pub id: PartId,
    pub stock: PartId,
    pub work_offset: Point3,
    pub clearance: f64,
    pub retract: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fixture: Option<String>,
}

impl Setup {
    pub fn validate(&self) -> Result<(), CamError> {
        if !self.work_offset.is_finite() {
            return Err(CamError::NotFinite {
                what: "setup work offset",
                value: self.work_offset.z,
            });
        }
        if !(self.clearance.is_finite() && self.clearance >= 0.0) {
            return Err(CamError::Negative {
                what: "setup clearance",
                value: self.clearance,
            });
        }
        if !(self.retract.is_finite() && self.retract >= 0.0) {
            return Err(CamError::Negative {
                what: "setup retract",
                value: self.retract,
            });
        }
        if self.clearance < self.retract {
            return Err(CamError::ClearanceBelowRetract {
                clearance: self.clearance,
                retract: self.retract,
            });
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolKind {
    FlatEndMill,
    BallEndMill,
    Drill,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tool {
    pub id: PartId,
    pub number: u16,
    pub kind: ToolKind,
    pub diameter: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flute_length: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reach: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spindle_rpm: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub feed: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plunge_feed: Option<f64>,
}

impl Tool {
    pub fn radius(&self) -> f64 {
        self.diameter / 2.0
    }

    pub fn validate(&self) -> Result<(), CamError> {
        if !(self.diameter.is_finite() && self.diameter > 0.0) {
            return Err(CamError::NotPositive {
                what: "tool diameter",
                value: self.diameter,
            });
        }
        for (what, value) in [
            ("tool flute length", self.flute_length),
            ("tool reach", self.reach),
            ("tool feed", self.feed),
            ("tool plunge feed", self.plunge_feed),
        ] {
            if let Some(value) = value
                && !(value.is_finite() && value > 0.0)
            {
                return Err(CamError::NotPositive { what, value });
            }
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OperationKind {
    Contour,
    Pocket,
    Drill,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Operation {
    pub id: PartId,
    pub kind: OperationKind,
    pub tool: PartId,
    pub depth: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stepdown: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stepover: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub feed: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spindle_rpm: Option<u32>,
}

impl Operation {
    pub fn validate(&self) -> Result<(), CamError> {
        if !(self.depth.is_finite() && self.depth > 0.0) {
            return Err(CamError::NotPositive {
                what: "operation depth",
                value: self.depth,
            });
        }
        for (what, value) in [
            ("operation stepdown", self.stepdown),
            ("operation stepover", self.stepover),
            ("operation feed", self.feed),
        ] {
            if let Some(value) = value
                && !(value.is_finite() && value > 0.0)
            {
                return Err(CamError::NotPositive { what, value });
            }
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FixtureKind {
    Vise,
    Clamp,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FixtureBlock {
    pub name: String,
    pub bounds: Bounds2,
    pub top: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fixture {
    pub id: PartId,
    pub kind: FixtureKind,
    pub blocks: Vec<FixtureBlock>,
    pub clearance: f64,
}

impl Fixture {
    pub fn validate(&self) -> Result<(), CamError> {
        if self.blocks.is_empty() {
            return Err(CamError::FixtureEmpty);
        }
        for block in &self.blocks {
            if block.name.trim().is_empty() || !block.bounds.is_valid() {
                return Err(CamError::FixtureBlock {
                    name: block.name.clone(),
                });
            }
            if !block.top.is_finite() {
                return Err(CamError::NotFinite {
                    what: "fixture block top",
                    value: block.top,
                });
            }
        }
        if !(self.clearance.is_finite() && self.clearance >= 0.0) {
            return Err(CamError::Negative {
                what: "fixture clearance",
                value: self.clearance,
            });
        }
        Ok(())
    }
}
