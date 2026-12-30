pub mod error;
pub mod hir;
mod kept;
mod layers;
mod near;
mod say;
mod teach;
pub mod lower;
pub mod resolve;
mod termination;
pub mod typeck;
mod worked;

pub use error::CheckError;
pub use hir::{
    CheckedUnit, CompiledUnit, ProvenanceEntry, ResolvedPart, ResolvedPort, ResolvedSymbol,
    SpanRecord, Ty, units_to_air_dims,
};
pub use layers::layer_gaps;
pub use near::nearest;
pub use teach::{Lives, faults};
pub use lower::{check_unit, compile_unit};
pub use resolve::{SymbolTable, resolve_files};
pub use typeck::check_resolved;
pub use typeck::types::{resolve_type_expr, resolve_type_str};
pub use typeck::units::unit_expr_to_dims;
pub use typeck::words::{JOIN_WORDS, JoinWord, join_table, no_join_word};
pub use worked::{place_of, stands_alone, worked};

#[cfg(test)]
mod tests;
