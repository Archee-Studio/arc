use crate::mid::air::AirError;
use arc_sys::fs::FsError;
use arc_sys::io::IoCodecError;
use thiserror::Error;

use crate::back::emit::types::ViewKind;

#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum EmitError {
    #[error("no emitter registered for view '{0}'")]
    UnknownView(ViewKind),

    #[error("emitter already registered for view '{0}'")]
    DuplicateEmitter(ViewKind),

    #[error("empty artifact relative path")]
    EmptyArtifactPath,

    #[error("unsafe artifact relative path: '{0}'")]
    UnsafeArtifactPath(String),

    #[error("duplicate artifact relative path: '{0}'")]
    DuplicateArtifactPath(String),

    #[error("empty parameter or function name in wat emitter")]
    EmptyWatName,

    #[error("duplicate wat export name '{0}'")]
    DuplicateWatName(String),

    #[error("non-finite f64 value for wat item '{0}'")]
    NonFiniteWatValue(String),

    #[error("wat function '{function}' references out-of-range param index {index} (arity {arity})")]
    WatParamOutOfRange {
        function: String,
        index: usize,
        arity: usize,
    },

    #[error("empty dossier title")]
    EmptyDossierTitle,

    #[error("non-finite f64 value for dossier item '{0}'")]
    NonFiniteDossierValue(String),

    #[error("air error: {0}")]
    Air(#[from] AirError),

    #[error("fs error: {0}")]
    Fs(#[from] FsError),

    #[error("io codec error: {0}")]
    Io(#[from] IoCodecError),
}
