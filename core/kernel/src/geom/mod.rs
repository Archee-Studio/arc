mod brep;
mod error;
mod mass;
mod math;
mod prim;
mod profile;
pub mod seat_solver;
mod topo;

pub use brep::{
    BrepArena, Edge, EdgeCurve, EdgeId, Face, FaceId, FacePatch, Solid, SolidId, SolidKind,
    Surface, Vertex, VertexId,
};
pub use error::GeomError;
pub use mass::MassProperties;
pub use math::{Aabb3, Transform3, Vec3};
pub use prim::loft_frames::{sample_arc_spine, sample_filleted_path};
pub use prim::loft_sweep::{
    loft_sections, shell_solid, sweep_profile, sweep_profile_with_holes, LoftSection, SweepOptions,
};
pub use prim::revolve_extrude::{extrude_profile, revolve_profile};
pub use prim::solid_mesh::{triangulate_polygon_with_holes, SolidTriSurface};
pub use profile::{
    polygon_signed_area, segments_intersect, Bounds2, Profile2, ProfileCorner, ProfilePt,
};
pub use topo::{TopoId, TopoLineage, TOPO_DOMAIN};

#[cfg(kani)]
mod proofs;
