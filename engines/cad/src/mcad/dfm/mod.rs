pub mod proofs;
mod structural;

#[derive(Debug, Clone, Copy, PartialEq, thiserror::Error)]
pub enum DfmError {
    #[error("invalid parameter {name}: {value}")]
    InvalidParameter { name: &'static str, value: f64 },
}

pub use proofs::{
    ALUMINUM_CTE_PER_K, BearingThermalInput, BearingThermalReport, BucklingRegime,
    CAST_IRON_CTE_PER_K, ColumnBucklingInput, ColumnBucklingReport, EndFixity, HousingMaterial,
    InterferenceFitInput, InterferenceFitReport, MarinFactors, ParentMaterial, STEEL_CTE_PER_K,
    ShaftFatigueInput, ShaftFatigueReport, ThreadEngagementInput, ThreadEngagementReport,
    check_bearing_thermal_expansion, check_euler_johnson_buckling, check_interference_fit,
    check_shaft_fatigue_goodman, check_thread_engagement,
};
