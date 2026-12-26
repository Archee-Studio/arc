mod arc;
mod boxes;
#[cfg(not(target_arch = "wasm32"))]
mod bvh;
mod error;
mod fillet;
pub mod flat;
mod intersect;
#[cfg(not(target_arch = "wasm32"))]
mod label;
#[cfg(not(target_arch = "wasm32"))]
mod leader;
#[cfg(not(target_arch = "wasm32"))]
mod leader_math;
mod offset;
mod path;
mod piece;
mod scene;
mod segment;
mod shape;
pub mod sheet;
mod snap;
mod soa;
mod spatial;
mod trim;
mod view;
#[cfg(all(feature = "wasm", target_arch = "wasm32"))]
pub mod wasm;

pub use arc::{Arc, arc_segment_intersections};
pub use boxes::BBox;
pub use error::GeomError;
pub use fillet::{Chamfer, Fillet, bevel_corner, chamfer, fillet, round_corner};
pub use intersect::intersections;
#[cfg(not(target_arch = "wasm32"))]
pub use label::{LabelIndex, LabelRect, LabelShape, LabelVerdict};
#[cfg(not(target_arch = "wasm32"))]
pub use leader::{Crossings, Face, LeaderScene, Region};
pub use offset::{offset, signed_distance};
pub use scene::{
    CadScene, SNAP_CEN, SNAP_END, SNAP_EXT, SNAP_INT, SNAP_MID, SNAP_NEA, SNAP_PER, SNAP_QUA,
    SNAP_TAN,
};
pub use segment::{Hit, Point, Segment, point_segment_distance, segment_intersection};
pub use shape::{Circle, Polyline, Shape, Vertex};
pub use snap::{SnapKind, snap_points};
pub use soa::{FLAG_ZSTD, HEADER_BYTES, SOA_MAGIC, SOA_VERSION, SoaScene, decode_soa, encode_soa};
pub use spatial::SpatialIndex;
pub use trim::{extend, trim};
pub use view::{
    OrthoAngle, OrthoViewKind, decode_angle, decode_view, project_ortho, sync_three_view_drag,
    unproject_drag,
};

pub const EPSILON: f64 = 1e-9;
