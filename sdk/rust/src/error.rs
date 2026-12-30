use arc_compiler::check::CheckError;
use arc_machine::MachineError;
use arc_paper::PaperError;
use arc_compiler::emit::EmitError;
use arc_compiler::eval::EvalError;
use arc_kernel::geom::GeomError;
use arc_compiler::link::LinkError;
use arc_cad::mcad::{GltfError, McadError, StepError};
use arc_kernel::mesh::MeshError;
use arc_compiler::provenance::ProvenanceError;
use arc_compiler::lint::RewriteError;
use arc_sys::fs::FsError;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ApiError {
    #[error("parse error in `{file}`: {message}")]
    Parse { file: String, message: String },
    #[error("empty input: {context}")]
    InvalidInput { context: &'static str },
    #[error("{0}")]
    Format(String),
    #[error(transparent)]
    Check(#[from] CheckError),
    #[error(transparent)]
    Eval(#[from] EvalError),
    #[error(transparent)]
    Link(#[from] LinkError),
    #[error(transparent)]
    Emit(#[from] EmitError),
    #[error(transparent)]
    Geom(#[from] GeomError),
    #[error(transparent)]
    Mesh(#[from] MeshError),
    #[error(transparent)]
    Gltf(#[from] GltfError),
    #[error(transparent)]
    Machine(#[from] MachineError),
    #[error(transparent)]
    Paper(#[from] PaperError),
    #[error(transparent)]
    Solid(#[from] McadError),
    #[error(transparent)]
    Step(#[from] StepError),
    #[error(transparent)]
    Rewrite(#[from] RewriteError),
    #[error(transparent)]
    Provenance(#[from] ProvenanceError),
    #[error(transparent)]
    Fs(#[from] FsError),
}
