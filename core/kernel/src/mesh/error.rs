use crate::geom::GeomError;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum MeshError {
    #[error(transparent)]
    Geom(#[from] GeomError),

    #[error("tolerance '{name}' must be finite and positive, got {value}")]
    InvalidTolerance { name: &'static str, value: f64 },

    #[error("mesh contains no triangles")]
    EmptyMesh,

    #[error("mesh buffer lengths inconsistent: vertices={vertices}, indices={indices}, tags={tags}")]
    InvalidBufferLengths { vertices: usize, indices: usize, tags: usize },

    #[error("triangle index {index} out of bounds for {vertex_count} vertices")]
    IndexOutOfBounds { index: u32, vertex_count: usize },

    #[error("triangle index {triangle} out of bounds")]
    TriangleOutOfBounds { triangle: usize },

    #[error("ray direction must be finite and non-zero")]
    InvalidRayDirection,

    #[error("index overflow during mesh construction")]
    IndexOverflow,
}
