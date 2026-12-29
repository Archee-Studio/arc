use arc_kernel::geom::GeomError;
use arc_kernel::mesh::MeshError;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum StepError {
    #[error("geometry kernel error: {0}")]
    Geom(#[from] GeomError),
    #[error("mesh kernel error: {0}")]
    Mesh(#[from] MeshError),
    #[error("filesystem error: {0}")]
    Fs(#[from] arc_sys::fs::FsError),
    #[error("{part}: edge {index} could not be exported: {reason}")]
    Edge { part: String, index: usize, reason: &'static str },
    #[error("{part}: face loop references missing edge {index}")]
    MissingEdge { part: String, index: usize },
    #[error("{part}: has no positive-volume solid shell to export")]
    EmptySolid { part: String },
    #[error("empty mesh or point cloud")]
    EmptyGeometry,
    #[error("non-finite floating-point value in {context}")]
    NonFiniteValue { context: &'static str },
    #[error("integer overflow in {context}")]
    IntegerOverflow { context: &'static str },
    #[error("invalid parameter {name}: {value}")]
    InvalidParameter { name: &'static str, value: f64 },
    #[error("malformed STEP document: {reason}")]
    MalformedStep { reason: String },
    #[error("invalid PMI specification: {reason}")]
    InvalidPmi { reason: String },
    #[error("duplicate STEP entity id #{id}")]
    DuplicateStepEntity { id: u64 },
    #[error("missing STEP entity reference #{id}")]
    MissingStepEntity { id: u64 },
    #[error("malformed IGES record at line {line}: {reason}")]
    MalformedIges { line: usize, reason: String },
    #[error("malformed PLY input: {reason}")]
    MalformedPly { reason: String },
    #[error("malformed XYZ input at line {line}: {reason}")]
    MalformedXyz { line: usize, reason: String },
    #[error("malformed 3MF XML: {reason}")]
    MalformedThreeMf { reason: String },
    #[error("3MF geometry digest mismatch: expected {expected}, found {actual}")]
    DigestMismatch { expected: String, actual: String },
    #[error("input is not valid UTF-8")]
    InvalidUtf8,
}

#[derive(Debug, Error)]
pub enum GltfError {
    #[error("invalid asset name: {reason}")]
    InvalidName { reason: &'static str },
    #[error("mesh error: {0}")]
    Mesh(#[from] MeshError),
    #[error("geometry error: {0}")]
    Geom(#[from] GeomError),
    #[error("formatting failed: {0}")]
    Format(String),
    #[error("mesh contains no triangles")]
    EmptyMesh,
    #[error("non-finite coordinate value: {value}")]
    NonFiniteCoordinate { value: f64 },
    #[error("coordinate value overflows f32 range: {value}")]
    FloatOverflow { value: f64 },
    #[error("integer overflow while computing {field}")]
    IntegerOverflow { field: &'static str },
    #[error("invalid vertex index {index} for vertex count {vertex_count}")]
    IndexOutOfBounds { index: u32, vertex_count: usize },
    #[error("glb buffer too short: expected at least {expected} bytes, got {actual}")]
    GlbTruncated { expected: usize, actual: usize },
    #[error("invalid glb magic bytes")]
    InvalidGlbMagic,
    #[error("unsupported glb version {version}, expected 2")]
    UnsupportedGlbVersion { version: u32 },
    #[error("glb length mismatch: header declares {declared} bytes, buffer has {actual}")]
    GlbLengthMismatch { declared: usize, actual: usize },
    #[error("glb chunk offset or length is not 4-byte aligned: {value}")]
    GlbUnaligned { value: usize },
    #[error("invalid glb chunk type at chunk {chunk_index}: 0x{chunk_type:08X}")]
    InvalidChunkType { chunk_index: u32, chunk_type: u32 },
    #[error("glb chunk {chunk_index} is empty")]
    EmptyChunk { chunk_index: u32 },
    #[error("glb json chunk is not valid utf-8 object")]
    InvalidJsonChunk,
    #[error("invalid material {name}: {reason}")]
    InvalidMaterial { name: String, reason: &'static str },
    #[error("invalid animation {name}: {reason}")]
    InvalidAnimation { name: String, reason: &'static str },
}

#[derive(Debug, Error)]
pub enum BomError {
    #[error("geometry kernel error: {0}")]
    Geom(#[from] GeomError),
    #[error("invalid BOM field {field}: {reason}")]
    InvalidField { field: &'static str, reason: &'static str },
    #[error("non-finite BOM value in {context}")]
    NonFiniteValue { context: &'static str },
    #[error("invalid positive value in {context}: {value}")]
    NonPositiveValue { context: &'static str, value: f64 },
    #[error("invalid negative value in {context}: {value}")]
    NegativeValue { context: &'static str, value: f64 },
    #[error("integer overflow in {context}")]
    IntegerOverflow { context: &'static str },
    #[error("empty BOM assembly")]
    EmptyAssembly,
    #[error("conflicting BOM definition for part {part_number} rev {revision}: {reason}")]
    ConflictingPart { part_number: String, revision: String, reason: &'static str },
    #[error("BOM formatting failed: {0}")]
    Format(String),
}

#[derive(Debug, Error)]
pub enum McadError {
    #[error(transparent)]
    Step(#[from] StepError),
    #[error(transparent)]
    Gltf(#[from] GltfError),
    #[error(transparent)]
    Bom(#[from] BomError),
    #[error("{part}: this solid cannot be meshed: {why}")]
    Body { part: String, why: String },
    #[error("no solid format `{0}`")]
    Format(String),
}
