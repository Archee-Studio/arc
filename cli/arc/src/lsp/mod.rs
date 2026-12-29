mod complete;
mod desk;
mod doc;
mod error;
mod format_ast;
mod framing;
mod hover;
mod json;
mod rename;
mod semantic_catalog;
mod semantic_help;
mod semantic_scan;
mod server;
mod symbols;
mod symbols_build;
mod symbols_expr;
mod symbols_prov;
mod text;

pub use complete::{CompletionItem, CompletionKind, complete_at_doc};
pub use desk::{Place, path_of, uri_of};
pub use doc::{DocStore, OpenDoc};
pub use error::{FrameError, JsonError, LspError};
pub(crate) use format_ast::fmt_param;
pub use framing::{DecodedFrame, decode_frame, encode_frame, read_exact_frame, read_frame, write_frame};
pub use hover::{HoverInfo, hover_at_doc};
pub use json::{JsonValue, parse_json};
pub use semantic_help::{
    CAD_HINTS, CadHintDoc, DefinitionLocation, STD_MCAD_MODULES, STD_PAPER_MODULES,
    StdModuleDoc,
};
pub use server::LspServer;
pub use symbols::{OriginTag, ProvenanceInfo, SymbolEntry, SymbolIndex, SymbolKind};
pub use text::{LineIndex, Position, SymbolSpan};
