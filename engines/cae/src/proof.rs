pub mod buckling;
pub mod equilibrium;
pub mod fatigue;
mod mesh;
pub mod thermal_fit;
pub mod tolerance;

pub use equilibrium::{EquilibriumReport, Moment3, PointForce, prove_equilibrium};
pub use fatigue::{ShaftProofReport, ShaftSection, ShaftSectionResult, prove_spindle_envelope};
pub use mesh::{
    BendingStressCheck, CenterDistanceCheck, ContactStressCheck, GearPairSpec, GearProofReport,
    UndercutCheck, prove_mesh_pair,
};
pub use thermal_fit::{
    FitTorqueReport, ThermalPlayReport, prove_interference_fit, prove_thermal_play,
};
pub use tolerance::{
    ContributorContribution, Distribution, MonteCarloSummary, StackContributor, StackSpec,
    ToleranceError, ToleranceStackReport, erfc, monte_carlo_stack, normal_cdf,
    prove_tolerance_stack, prove_tolerance_stack_correlated,
};

#[cfg(test)]
#[path = "proof.test.rs"]
mod tests;
