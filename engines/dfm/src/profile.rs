use std::fmt;

use serde::{Deserialize, Serialize};

use crate::finding::RuleId;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Process {
    InjectionMoulding,
    DieCasting,
    CncMilling,
    SheetMetal,
    Printing,
}

impl Process {
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::InjectionMoulding => "injection_moulding",
            Self::DieCasting => "die_casting",
            Self::CncMilling => "cnc_milling",
            Self::SheetMetal => "sheet_metal",
            Self::Printing => "printing",
        }
    }
}

impl fmt::Display for Process {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.id())
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Thresholds {
    pub min_wall_mm: f64,
    pub min_internal_fillet_mm: f64,
    pub max_hole_depth_ratio: f64,
    pub min_draft_deg: f64,
    pub max_undercut_area_mm2: f64,
    pub min_bend_radius_ratio: f64,
}

impl Thresholds {
    #[must_use]
    pub const fn for_rule(&self, rule: RuleId) -> f64 {
        match rule {
            RuleId::WallThickness => self.min_wall_mm,
            RuleId::InternalFillet => self.min_internal_fillet_mm,
            RuleId::HoleDepthRatio => self.max_hole_depth_ratio,
            RuleId::DraftAngle => self.min_draft_deg,
            RuleId::Undercut => self.max_undercut_area_mm2,
            RuleId::SheetBendRadius => self.min_bend_radius_ratio,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Profile {
    pub factory: String,
    pub process: Process,
    pub material: String,
    pub thresholds: Thresholds,
}

impl Profile {
    #[must_use]
    pub fn new(
        factory: impl Into<String>,
        process: Process,
        material: impl Into<String>,
        thresholds: Thresholds,
    ) -> Self {
        Self {
            factory: factory.into(),
            process,
            material: material.into(),
            thresholds,
        }
    }
}
