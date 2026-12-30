use crate::air::AirError;
use thiserror::Error;

#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum EmitError {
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

}
