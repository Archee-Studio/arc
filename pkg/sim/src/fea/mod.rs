mod ansys;
mod error;
mod gmsh;
mod gmsh_lift;
mod model;
mod nastran;
mod probe;
mod quality;
mod solid_fea;
mod surface_quality;
mod tet_mesher;
mod vtk;

pub const CODEC_VERSION: &str = "0.1.0";

pub use ansys::{emit_ansys_cdb, lift_ansys_cdb};
pub use error::CaeError;
pub use gmsh::{emit_gmsh_msh41, lift_gmsh_msh41};
pub use model::{
    BcEntry, BcKind, CaeElement, CaeMesh, CaeNode, ElementKind, LiftReport, MaterialSpec,
};
pub use nastran::{
    emit_nastran_bdf, format_nastran_float_8, lift_nastran_bdf, parse_nastran_float,
};
pub use probe::{
    CaeFormat, CaeProbe, detect_format, digest_bytes, encode_mesh, probe_bytes,
    read_mesh_from_fs, write_mesh_to_fs,
};
pub use quality::{
    QualityReport, bar2_length, hex8_signed_volume, quad4_min_corner_area, tet4_signed_volume,
    tri3_area, validate_mesh_quality,
};
pub use solid_fea::{SolidFeaField, solve_solid_conforming_fea};
pub use surface_quality::{SurfaceMeshReport, analyze_surface_mesh};
pub use tet_mesher::{
    ConformingTetResult, build_conforming_tet_mesh, engineering_elastic_material,
};
pub use vtk::{emit_vtk_legacy, lift_vtk_legacy};
