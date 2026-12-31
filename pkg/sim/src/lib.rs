pub mod algebraic;
mod calculix;
pub mod cycle;
mod error;
pub mod fastener;
pub mod fatigue;
pub mod fea;
pub mod kinematics;
pub mod modal_frf;
pub mod solid;

pub use algebraic::{Constraint, LmOptions, SolveReport, Variable, solve_lm};

pub use calculix::brittle::{
    BrittleAssessment, assess_brittle_stress, modified_mohr_failure_index,
    modified_mohr_safety_factor, principal_stresses,
};
pub use calculix::c3d10;
pub use calculix::cert::{
    EQUILIBRIUM_TOL, RESIDUAL_FLOOR, ResidualCert, force_residual, moment_residual,
    thermal_residual, vec3_norm,
};
pub use calculix::dat::{
    ReactionForceTotal, compute_reaction_moment, find_rf_total, parse_calculix_dat_rf_totals,
    sum_rf_totals,
};
pub use calculix::frd::parse_calculix_frd;
pub use calculix::solver::{run_calculix, solve_tet4_static, solve_tet4_static_elements};
pub use calculix::thermal_contact;
pub use calculix::{
    ElasticMaterial, FixedConstraint, NodalLoad, StaticFeaCase, StaticFeaReport, TetMesh3D,
    emit_calculix_inp, linear_static_not_checked, von_mises_stress,
};
pub use error::SimError;
pub use fea::{
    ConformingTetResult, SolidFeaField, SurfaceMeshReport, analyze_surface_mesh,
    build_conforming_tet_mesh, engineering_elastic_material, solve_solid_conforming_fea,
};

#[cfg(kani)]
mod proofs;
