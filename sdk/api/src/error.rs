use arc_check::CheckError;
use arc_paper::plain::PlainError;
use arc_emit::EmitError;
use arc_eval::EvalError;
use arc_geom::GeomError;
use arc_link::LinkError;
use arc_mcad::{GltfError, StepError};
use arc_mesh::MeshError;
use arc_provenance::ProvenanceError;
use arc_lint::RewriteError;
use arc_sys_fs::FsError;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ApiError {
    #[error("parse error in `{file}`: {message}")]
    Parse { file: String, message: String },
    #[error("empty input: {context}")]
    InvalidInput { context: &'static str },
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
    Draw(#[from] PlainError),
    #[error(transparent)]
    Step(#[from] StepError),
    #[error(transparent)]
    Rewrite(#[from] RewriteError),
    #[error(transparent)]
    Provenance(#[from] ProvenanceError),
    #[error(transparent)]
    Fs(#[from] FsError),
}
