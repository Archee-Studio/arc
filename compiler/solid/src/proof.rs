mod cast;
mod inertia;
mod manifold;
mod sump;

pub use cast::{
    CAST_IRON_MIN_WALL_MM, CastIssue, CastReport, DEFAULT_HOT_SPOT_RATIO, HotSpot, WallSample,
    prove_castability,
};
pub use inertia::{
    DEFAULT_MAX_TILT_DEG, HEAVY_ASSEMBLY_KG, InertiaTensor, LiftingIssue, LiftingReport, MassPart,
    prove_lifting, prove_lifting_default,
};
pub use manifold::{ManifoldIssue, ManifoldReport, prove_manifold};
pub use sump::{SumpIssue, SumpReport, SumpSpec, prove_sump, prove_sump_with_spec};

#[cfg(test)]
#[path = "proof.test.rs"]
mod tests;
