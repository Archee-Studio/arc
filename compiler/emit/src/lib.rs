pub mod bom_emitter;
pub mod capability;
pub mod dossier_emitter;
pub mod dossier_latex;
pub mod dossier_model;
pub mod dossier_typst;
pub mod error;
mod format;
pub mod ir_emitter;
pub mod registry;
pub mod types;
pub mod wat_emitter;

pub use bom_emitter::{BomEmitter, aggregate_bom};
pub use capability::{
    ArtifactFamily, EmitFormat, TargetCapability, all_capabilities, capability_of,
    deterministic_formats, formats_in_family,
};
pub use dossier_emitter::DossierEmitter;
pub use error::EmitError;
pub use ir_emitter::IrEmitter;
pub use registry::{EmitRegistry, ViewEmitter};
pub use types::{
    Artifact, ArtifactSet, BomLine, EmitInput, MANIFEST_DOMAIN, PackageSummary, SolvedParam,
    ViewKind, WatExpr, WatFunction, validate_rel_path,
};
pub use wat_emitter::WatParametricEmitter;
