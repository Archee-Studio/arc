mod check;
mod error;
mod quality;
mod solid;
mod spatial;
mod tri;

pub use check::assembly_order::{
    fibonacci_sphere_directions, solve_assembly_order, AssemblyOrderReport, ExtractionStep,
};
pub use check::clash::{
    check_assembly_clashes, check_motion_clashes, AssemblyBody, ClashFinding, ClashReport,
    DuplicatePlacement, MotionClashFinding, MotionStep,
};
pub use error::MeshError;
pub use quality::{evaluate_mesh_quality, MeshQualityPolicy, MeshQualityReport};
pub use solid::brep::{Brep, Edge, Face, Line, Shell, brep};
pub use solid::skin::{Detail, Skin, skin};
pub use solid::surface::Surface;
pub use solid::whole::{Broken, Weight, skin_of, weigh, whole};
pub use spatial::SpatialQuery;
pub use spatial::lbvh::{DistanceHit, Lbvh, MeshClash, RayHit};
pub use tri::boolean::{boolean_meshes, is_point_inside_mesh, BoolOp};
pub use tri::mesh::{validate_watertight, TriMesh, WatertightReport};
pub use tri::tessellate::{tessellate_solid, TessOptions};
pub use tri::tri_math::{ray_triangle, triangle_area, triangle_centroid, triangle_unit_normal};

pub const FINE: Detail = Detail {
    sag: 0.02,
    fair: false,
};
