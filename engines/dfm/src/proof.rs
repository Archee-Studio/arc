mod domains;
mod fastener;
mod support;
mod thermal;

pub use domains::{
    BoughtItem, CatalogMiss, CatalogReport, DesignEffect, DesignSignals, DfmDomain, DomainReason,
    InferredDomains, MaterialClass, infer_dfm_domains, prove_catalog_conformance,
};
pub use fastener::{
    ALUMINUM_ENGAGE_RATIO, BoltIssue, BoltProofReport, CAST_IRON_ENGAGE_RATIO, EngageMaterial,
    KeyJointSpec, KeyProofReport, STEEL_ENGAGE_RATIO, prove_bolted_joint, prove_key_joint,
    prove_key_joint_with_depth,
};
pub use support::{
    BALL_LIFE_EXPONENT, BearingArrangement, BearingIssue, BearingKind, BearingLifeSpec,
    BearingProofReport, MAX_DUAL_FIXED_DELTA_T_K, MAX_DUAL_FIXED_EXPANSION_MM,
    MAX_DUAL_FIXED_SPAN_MM, ROLLER_LIFE_EXPONENT, STEEL_ALPHA_PER_K, TaperOrientation,
    prove_support_life,
};
pub use thermal::{OilIsolation, ThermalProofReport, prove_thermal_balance};

#[cfg(test)]
#[path = "proof.test.rs"]
mod tests;
