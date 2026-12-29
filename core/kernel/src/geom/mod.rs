pub mod analytic_curves;
pub mod brdf_sdf;
mod brep;
mod error;
pub mod field;
mod mass;
mod math;
pub mod nurbs;
mod prim;
mod profile;
pub mod realm;
pub mod seat_solver;
mod split;
mod topo;

pub use brep::{
    BrepArena, Edge, EdgeCurve, EdgeId, Face, FaceId, FacePatch, Solid, SolidId, SolidKind,
    Surface, Vertex, VertexId,
};
pub use error::GeomError;
pub use field::{
    BoxSdf, CapsuleSdf, CylinderSdf, GyroidSdf, PlaneSdf, ScalarField3, Sdf, SdfIntersect,
    SdfOffset, SdfScale, SdfShell, SdfSmoothUnion, SdfSubtract, SdfTransform, SdfUnion, SphereSdf,
    TorusSdf, VectorField3,
};
pub use mass::MassProperties;
pub use math::{Aabb2, Aabb3, Transform3, Vec2, Vec3};
pub use prim::fillet3d::{blend_curved_edge, max_fitting_fillet_radius, EdgeBlendKind};
pub use prim::loft_sweep::{loft_sections, sweep_profile, LoftSection};
pub use prim::revolve_extrude::{extrude_profile, revolve_profile};
pub use prim::solid_mesh::{triangulate_polygon_with_holes, SolidTriSurface};
pub use profile::{
    polygon_signed_area, segments_intersect, Bounds2, Profile2, ProfileCorner, ProfilePt,
};
pub use realm::{
    lifted_solid_workload, profile_2d_workload, projected_drawing_workload,
    verify_area_preservation_witness, Lift2To3Kind, Project3To2Kind,
};
pub use split::{SplitAxis, SplitResult};
pub use topo::name as topo_name;
pub use topo::{TopoId, TopoLineage, TOPO_DOMAIN};

#[cfg(kani)]
mod proofs;
