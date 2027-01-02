mod body;
mod curve;
mod kind;
mod outline;
mod shade;
mod shape;
mod slice;
mod trace;
mod vector;

pub use body::{Body, Leaf, Near, Trim, leaves_disjoint, overlap, touch};
pub use curve::Curve;
pub use kind::{FeatureKind, TaggedCurve, compact_kinds};
pub use outline::{Edge, Outline, Point, Vertex};
pub use shade::{Last, Shade};
pub use shape::{MeshData, Shape};
pub use slice::slice;
pub use trace::{fit, seams};
pub use vector::{Box3, Pose, V3};

pub const NEAR: f64 = 1e-6;
