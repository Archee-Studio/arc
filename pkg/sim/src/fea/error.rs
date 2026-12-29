use arc_kernel::geom::GeomError;
use arc_kernel::mesh::MeshError;
use arc_sys::fs::FsError;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum CaeError {
    #[error("empty input")]
    EmptyInput,
    #[error("mesh contains no nodes or elements")]
    EmptyMesh,
    #[error("geometry error: {0}")]
    Geom(#[from] GeomError),
    #[error("mesh error: {0}")]
    Mesh(#[from] MeshError),
    #[error("filesystem error: {0}")]
    Fs(#[from] FsError),
    #[error("invalid numeric literal: {value}")]
    InvalidNumber { value: String },
    #[error("numeric overflow while parsing {field}")]
    Overflow { field: &'static str },
    #[error("exponent out of range: {value}")]
    ExponentOutOfRange { value: String },
    #[error("non-finite value in {field}: {value}")]
    NonFiniteValue { field: &'static str, value: f64 },
    #[error("unrecognized or unsupported cae format")]
    UnknownFormat,
    #[error("invalid format at line {line}: {detail}")]
    InvalidFormat { line: usize, detail: String },
    #[error("missing required section: {section}")]
    MissingSection { section: &'static str },
    #[error("duplicate section: {section}")]
    DuplicateSection { section: &'static str },
    #[error("duplicate node id: {id}")]
    DuplicateNodeId { id: u64 },
    #[error("duplicate element id: {id}")]
    DuplicateElementId { id: u64 },
    #[error("unknown node reference {node_id} in element {element_id}")]
    UnknownNodeRef { element_id: u64, node_id: u64 },
    #[error("invalid element type code {code} in {format}")]
    InvalidElementType { format: &'static str, code: u64 },
    #[error("element {element_id} expected {expected} nodes, got {actual}")]
    ArityMismatch {
        element_id: u64,
        expected: usize,
        actual: usize,
    },
    #[error("element {element_id} is degenerate: {reason}")]
    DegenerateElement { element_id: u64, reason: &'static str },
    #[error("element {element_id} has negative volume or inverted jacobian")]
    NegativeVolume { element_id: u64 },
    #[error("mesh contains {count} orphan node(s), first id {first_id}")]
    OrphanNodes { count: usize, first_id: u64 },
    #[error("scalar field '{name}' has {actual} values, expected {expected}")]
    ScalarLengthMismatch {
        name: String,
        expected: usize,
        actual: usize,
    },
    #[error("formatting error: {detail}")]
    Format { detail: String },
    #[error("utf-8 decoding error: {0}")]
    Utf8(#[from] std::string::FromUtf8Error),
}

pub(super) fn fmt_write_err(err: std::fmt::Error) -> CaeError {
    CaeError::Format { detail: err.to_string() }
}
