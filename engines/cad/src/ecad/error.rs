use arc_compiler::provenance::ProvenanceError;
use arc_sys::fs::FsError;
use arc_kernel::units::UnitError;
use thiserror::Error;

#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum EcadError {
    #[error("non-finite floating-point value in {context}")]
    NonFiniteValue { context: &'static str },

    #[error("expected positive value for {name}, got {value}")]
    NonPositiveValue { name: &'static str, value: String },

    #[error("invalid engineering value '{raw}': {reason}")]
    InvalidEngineeringValue { raw: String, reason: String },

    #[error("invalid component '{name}': {reason}")]
    InvalidComponent { name: String, reason: String },

    #[error("invalid circuit: {reason}")]
    InvalidCircuit { reason: String },

    #[error("singular MNA matrix at pivot {pivot_index} (|pivot| = {pivot_abs})")]
    SingularMatrix {
        pivot_index: usize,
        pivot_abs: String,
    },

    #[error("SPICE parse error on line {line}: {reason}")]
    SpiceParse { line: usize, reason: String },

    #[error("IPC-2581 validation error: {reason}")]
    Ipc2581Validation { reason: String },

    #[error("schematic validation error: {reason}")]
    SchematicValidation { reason: String },

    #[error("normative reference error: {0}")]
    Provenance(#[from] ProvenanceError),

    #[error("unit conversion error: {0}")]
    Units(#[from] UnitError),

    #[error("filesystem error: {0}")]
    Fs(#[from] FsError),
}
