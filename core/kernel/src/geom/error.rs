use thiserror::Error;

use crate::geom::brep::{EdgeId, FaceId, SolidId, VertexId};
use crate::geom::topo::TopoId;

#[derive(Debug, Error, Clone, PartialEq)]
pub enum GeomError {
    #[error("dimension '{name}' must be finite and positive, got {value}")]
    NonPositiveDimension { name: &'static str, value: f64 },

    #[error("dimension '{name}' must be finite and non-negative, got {value}")]
    NegativeDimension { name: &'static str, value: f64 },

    #[error("tube radii invalid: inner {inner} must satisfy 0 < inner < outer ({outer})")]
    InvalidTubeRadii { inner: f64, outer: f64 },

    #[error("frustum radii invalid: base {base}, top {top} (both must be >= 0 and at least one > 0)")]
    InvalidFrustumRadii { base: f64, top: f64 },

    #[error("vector or coordinate is non-finite")]
    NonFiniteValue,

    #[error("bounds inverted: min must be <= max on every axis")]
    InvertedBounds,

    #[error("axis vector must be finite and non-zero")]
    InvalidAxis,

    #[error("transform rotation must be finite, orthonormal, and right-handed")]
    InvalidTransform,

    #[error("topology naming field '{field}' must not be empty")]
    EmptyTopoField { field: &'static str },

    #[error("input point slice must not be empty")]
    EmptyPointSet,

    #[error("missing solid id {0:?}")]
    MissingSolid(SolidId),

    #[error("missing face id {0:?}")]
    MissingFace(FaceId),

    #[error("missing edge id {0:?}")]
    MissingEdge(EdgeId),

    #[error("missing vertex id {0:?}")]
    MissingVertex(VertexId),

    #[error("duplicate topology id {0}")]
    DuplicateTopoId(TopoId),

    #[error("arena index overflow")]
    IndexOverflow,

    #[error("split parameter must be finite and strictly inside (0, 1), got {parameter}")]
    InvalidSplitParameter { parameter: f64 },

    #[error("face {face:?} cannot be split along requested axis")]
    UnsupportedSplitAxis { face: FaceId },

    #[error("face {face:?} has already been superseded by a split")]
    FaceAlreadySuperseded { face: FaceId },

    #[error("mass property calculation failed for solid {solid:?}")]
    InvalidMassProperty { solid: SolidId },

    #[error("fillet radius {requested_m} m exceeds maximum fitting radius {max_fitting_m} m")]
    FilletRadiusTooLarge { requested_m: f64, max_fitting_m: f64 },

    #[error("profile is degenerate")]
    DegenerateProfile,

    #[error("profile is self-intersecting")]
    SelfIntersectingProfile,

    #[error("angle '{name}' is out of range, got {value}")]
    InvalidAngle { name: &'static str, value: f64 },

    #[error("segment count '{name}' is invalid, got {value}")]
    InvalidSegmentCount { name: &'static str, value: usize },

    #[error("loft requires at least 2 sections, got {count}")]
    InsufficientSections { count: usize },

    #[error("sweep path requires at least 2 points, got {count}")]
    InsufficientPathPoints { count: usize },

    #[error("invalid geometry: {detail}")]
    InvalidGeometry { detail: &'static str },
}
