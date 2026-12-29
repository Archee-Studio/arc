use arc_kernel::geom::GeomError;
use arc_kernel::mesh::MeshError;
use arc_sys::fs::FsError;
use arc_kernel::units::UnitError;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum CamError {
    #[error("geometry error: {0}")]
    Geom(#[from] GeomError),
    #[error("mesh error: {0}")]
    Mesh(#[from] MeshError),
    #[error("filesystem error: {0}")]
    Fs(#[from] FsError),
    #[error("unit error: {0}")]
    Unit(#[from] UnitError),
    #[error("invalid tool parameter {field}: {reason}")]
    InvalidTool { field: &'static str, reason: &'static str },
    #[error("invalid stock parameter {field}: {reason}")]
    InvalidStock { field: &'static str, reason: &'static str },
    #[error("invalid cutting parameter {field}: {reason}")]
    InvalidCuttingParams { field: &'static str, reason: &'static str },
    #[error("invalid operation {name}: {reason}")]
    InvalidOperation { name: String, reason: &'static str },
    #[error("invalid toolpath: {reason}")]
    InvalidToolpath { reason: &'static str },
    #[error("invalid arc in operation {operation}: {reason}")]
    InvalidArc { operation: String, reason: &'static str },
    #[error("unknown tool number {tool_number} in operation {operation}")]
    UnknownTool { operation: String, tool_number: u16 },
    #[error("rapid collision in operation {operation} at move {move_index} distance {distance_mm:.4} mm")]
    RapidCollision { operation: String, move_index: usize, distance_mm: f64 },
    #[error("cut gouge in operation {operation} at move {move_index} distance {distance_mm:.4} mm")]
    CutGouge { operation: String, move_index: usize, distance_mm: f64 },
    #[error("flute depth exceeded in operation {operation} at move {move_index}: {depth_mm:.3} mm > {flute_length_mm:.3} mm")]
    FluteDepthExceeded {
        operation: String,
        move_index: usize,
        depth_mm: f64,
        flute_length_mm: f64,
    },
    #[error("clearance violation in operation {operation}: safe_z {safe_z:.3} mm <= stock top {stock_top_z:.3} mm")]
    ClearanceViolation { operation: String, safe_z: f64, stock_top_z: f64 },
    #[error("excessive spindle power: required {required_kw:.3} kW > limit {limit_kw:.3} kW")]
    ExcessiveSpindlePower { required_kw: f64, limit_kw: f64 },
    #[error("empty slice plane at z = {z_level:.3} mm")]
    EmptySlice { z_level: f64 },
    #[error("empty toolpath")]
    EmptyToolpath,
    #[error("pass count {count} exceeds maximum {limit}")]
    TooManySteps { count: usize, limit: usize },
    #[error("numeric overflow converting {context}")]
    CountOverflow { context: &'static str },
}
