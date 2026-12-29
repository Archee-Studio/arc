pub mod error;
pub mod hir;
mod layers;
pub mod lower;
pub mod resolve;
mod termination;
pub mod typeck;

pub use error::CheckError;
pub use hir::{
    CheckedUnit, CompiledUnit, ProvenanceEntry, ResolvedPart, ResolvedPort, ResolvedSymbol,
    SpanRecord, Ty, units_to_air_dims,
};
pub use layers::layer_gaps;
pub use lower::{check_unit, compile_unit};
pub use resolve::{SymbolTable, resolve_files};
pub use typeck::check_resolved;
pub use typeck::types::{resolve_type_expr, resolve_type_str};
pub use typeck::units::unit_expr_to_dims;

#[cfg(test)]
mod tests;
