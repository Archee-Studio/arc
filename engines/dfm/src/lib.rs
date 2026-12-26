#![forbid(unsafe_code)]

pub mod analyze;
mod design;
pub mod dfma;
mod engine;
mod error;
mod finding;
mod fit;
pub mod geometry;
pub mod limits;
mod part;
mod profile;
mod proof;
mod rules;
mod shop;

#[cfg(test)]
#[path = "fixture.test.rs"]
mod fixture;
mod words;

pub use analyze::analyze;
pub use engine::{ENGINE, Judged, judge};
pub use error::AnalyzeError;
pub use finding::{Finding, Limit, Location, RuleId, Severity, Status, Unit};
pub use part::{Bend, DraftFace, FaceId, Hole, InternalEdge, Part, UndercutFace, Wall};
pub use profile::{Process, Profile, Thresholds};
pub use proof::{
    ALUMINUM_ENGAGE_RATIO, BALL_LIFE_EXPONENT, BearingArrangement, BearingIssue, BearingKind,
    BearingLifeSpec, BearingProofReport, BoltIssue, BoltProofReport, BoughtItem,
    CAST_IRON_ENGAGE_RATIO, CatalogMiss, CatalogReport, DesignEffect, DesignSignals, DfmDomain,
    DomainReason, EngageMaterial, InferredDomains, KeyJointSpec, KeyProofReport,
    MAX_DUAL_FIXED_DELTA_T_K, MAX_DUAL_FIXED_EXPANSION_MM, MAX_DUAL_FIXED_SPAN_MM, MaterialClass,
    OilIsolation, ROLLER_LIFE_EXPONENT, STEEL_ALPHA_PER_K, STEEL_ENGAGE_RATIO, TaperOrientation,
    ThermalProofReport, infer_dfm_domains, prove_bolted_joint, prove_catalog_conformance,
    prove_key_joint, prove_key_joint_with_depth, prove_support_life, prove_thermal_balance,
};
pub use rules::{
    DraftAngle, HoleDepthRatio, InternalFillet, Rule, SheetBendRadius, Undercut, WallThickness,
};
pub use shop::Shop;
