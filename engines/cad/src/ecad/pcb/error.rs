use arc_compiler::provenance::ProvenanceError;
use arc_sys::fs::FsError;
use arc_kernel::units::UnitError;
use thiserror::Error;

#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum PcbError {
    #[error("non-finite floating-point value in {context}")]
    NonFiniteValue { context: &'static str },

    #[error("expected positive value for {name}, got {value}")]
    NonPositiveValue { name: &'static str, value: String },

    #[error("invalid peak working voltage: {voltage_v} V")]
    InvalidVoltage { voltage_v: String },

    #[error("invalid copper or dielectric geometry: {reason}")]
    InvalidGeometry { reason: String },

    #[error("coordinate out of RS-274X/Excellon range: {mm} mm")]
    CoordinateOutOfRange { mm: String },

    #[error("unknown copper layer '{layer}'")]
    UnknownLayer { layer: String },

    #[error("invalid board outline: {reason}")]
    InvalidOutline { reason: &'static str },

    #[error("unknown net '{net}'")]
    UnknownNet { net: String },

    #[error("invalid drill specification: {reason}")]
    InvalidDrill { reason: String },

    #[error("normative reference error: {0}")]
    Provenance(#[from] ProvenanceError),

    #[error("unit conversion error: {0}")]
    Units(#[from] UnitError),

    #[error("filesystem error: {0}")]
    Fs(#[from] FsError),
}
