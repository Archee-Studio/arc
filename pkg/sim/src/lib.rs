mod calculix;
mod error;
pub mod fea;
pub mod modal_frf;
pub mod solid;

pub use calculix::c3d10;
pub use calculix::frd::parse_calculix_frd;
pub use calculix::solver::{run_calculix, solve_tet4_static, solve_tet4_static_elements};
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
