use thiserror::Error;

#[derive(Debug, Error)]
pub enum PlaygroundError {
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("invalid spec: {0}")]
    InvalidSpec(String),
    #[error("{name} must be from {from} to {to} (got {value})")]
    OutOfRange {
        name: String,
        from: f64,
        to: f64,
        value: f64,
    },
    #[error("forbidden: {0}")]
    Forbidden(String),
    #[error("not found: {0}")]
    NotFound(String),
    #[error("compile error: {0}")]
    Compile(String),
    #[error("eval error: {0}")]
    Eval(String),
    #[error("glb error: {0}")]
    Glb(String),
    #[error("non-finite value: {0}")]
    NotFinite(String),
}

impl From<arc_compiler::eval::EvalError> for PlaygroundError {
    fn from(err: arc_compiler::eval::EvalError) -> Self {
        Self::Eval(err.to_string())
    }
}

impl From<arc_kernel::geom::GeomError> for PlaygroundError {
    fn from(err: arc_kernel::geom::GeomError) -> Self {
        Self::Glb(err.to_string())
    }
}

impl From<arc_kernel::mesh::MeshError> for PlaygroundError {
    fn from(err: arc_kernel::mesh::MeshError) -> Self {
        Self::Eval(err.to_string())
    }
}

impl From<arc_cad::mcad::GltfError> for PlaygroundError {
    fn from(err: arc_cad::mcad::GltfError) -> Self {
        Self::Glb(err.to_string())
    }
}

impl From<arc_cad::mcad::McadError> for PlaygroundError {
    fn from(err: arc_cad::mcad::McadError) -> Self {
        Self::Glb(err.to_string())
    }
}

impl From<arc_sim::SimError> for PlaygroundError {
    fn from(err: arc_sim::SimError) -> Self {
        Self::Eval(err.to_string())
    }
}
