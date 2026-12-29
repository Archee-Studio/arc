mod solid_fea;
mod surface_quality;
mod tet_mesher;

pub use solid_fea::{SolidFeaField, solve_solid_conforming_fea};
pub use surface_quality::{SurfaceMeshReport, analyze_surface_mesh};
pub use tet_mesher::{
    ConformingTetResult, build_conforming_tet_mesh, engineering_elastic_material,
};
