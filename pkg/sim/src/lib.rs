mod calculix;
mod error;
pub mod fea;

pub use calculix::solver::{solve_tet4_static, solve_tet4_static_elements};
pub use calculix::{
    ElasticMaterial, FixedConstraint, NodalLoad, StaticFeaCase, StaticFeaReport, TetMesh3D,
    linear_static_not_checked, von_mises_stress,
};
pub use error::SimError;
pub use fea::{
    ConformingTetResult, SolidFeaField, SurfaceMeshReport, analyze_surface_mesh,
    build_conforming_tet_mesh, engineering_elastic_material, solve_solid_conforming_fea,
};

#[cfg(kani)]
mod proofs;
