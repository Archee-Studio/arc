mod bom_emitter;
mod dossier_emitter;
pub mod dossier_latex;
pub mod dossier_model;
pub mod dossier_typst;
pub mod error;
mod format;
mod ir_emitter;
pub mod types;
mod wat_emitter;

use arc_sys::format::Format;

pub use error::EmitError;
pub use types::{BomLine, Compiled, PackageSummary, SolvedParam, WatExpr, WatFunction};

pub const FORMATS: [Format; 4] = [
    ir_emitter::FORMAT,
    bom_emitter::FORMAT,
    dossier_emitter::FORMAT,
    wat_emitter::FORMAT,
];
