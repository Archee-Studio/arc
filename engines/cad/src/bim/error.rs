use arc_kernel::geom::GeomError;
use arc_kernel::mesh::MeshError;
use arc_compiler::provenance::ProvenanceError;
use arc_sys::fs::FsError;
use arc_kernel::units::UnitError;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum BimError {
    #[error("empty building model")]
    EmptyModel,
    #[error("integer overflow in {context}")]
    IntegerOverflow { context: &'static str },
    #[error("invalid dimension for {field}: {value}")]
    InvalidDimension { field: &'static str, value: f64 },
    #[error("invalid IFC4 GlobalId length: expected 22, got {actual}")]
    InvalidGuidLength { actual: usize },
    #[error("invalid IFC4 GlobalId character byte 0x{byte:02x}")]
    InvalidGuidChar { byte: u8 },
    #[error("invalid partial material factor gamma_m: {value} (must be finite and >= 1.0)")]
    InvalidMaterialFactor { value: f64 },
    #[error("duplicate element id: {id}")]
    DuplicateElementId { id: u64 },
    #[error("duplicate storey id: {id}")]
    DuplicateStoreyId { id: u64 },
    #[error("unknown storey id: {id}")]
    UnknownStoreyId { id: u64 },
    #[error("unknown element id: {id}")]
    UnknownElementId { id: u64 },
    #[error("malformed IFC4 document: {detail}")]
    MalformedIfc { detail: String },
    #[error("invalid IFC4 schema: expected IFC4, got {schema}")]
    InvalidSchema { schema: String },
    #[error("invalid IFC4 entity id: {id}")]
    InvalidEntityId { id: u64 },
    #[error("duplicate IFC4 entity id: {id}")]
    DuplicateEntityId { id: u64 },
    #[error("dangling IFC4 entity reference from #{from_id} to #{target_id}")]
    DanglingEntityRef { from_id: u64, target_id: u64 },
    #[error("formatting failure: {detail}")]
    Format { detail: String },
    #[error("utf-8 decoding error: {0}")]
    Utf8(#[from] std::string::FromUtf8Error),
    #[error("geometry error: {0}")]
    Geom(#[from] GeomError),
    #[error("mesh error: {0}")]
    Mesh(#[from] MeshError),
    #[error("provenance error: {0}")]
    Provenance(#[from] ProvenanceError),
    #[error("filesystem error: {0}")]
    Fs(#[from] FsError),
    #[error("units error: {0}")]
    Units(#[from] UnitError),
}
