mod ast;
mod format;
mod keep;
mod lexer;
mod operator;
mod parse;
mod patch;
mod report;
pub mod store;
mod text;
mod unit;
mod version;

pub use ast::{
    Act, Basis, Change, CompClause, Const, Deed, EnumDecl, Expr, ExprKind, Field, File, Hole,
    Input, Join, MatchArm, Member, Name, Need, Op, Origin, Part, Path, Pattern, Place, RecordItem,
    Refinement, Rule, SpecDecl, SpecField, Touch, Use,
};
pub use format::{DEFAULT_MAX_WIDTH, FormatOptions, format, format_with};
pub use keep::keep;
pub use lexer::{Span, Token, TokenKind, lex};
pub use operator::BINARY;
pub use parse::{expression, parse, parse_with_header};
pub use patch::{
    GdtFrame, GdtKind, MaterialModifier, PatchError, PatchOp, PatchedSource, SpanEdit,
    apply_patches, format_number, revision_hash, valid_fit,
};
pub use report::{
    CODES, DiagnosticCode, MachineFix, Report, Source, classify_code, classify_note, extract_chain,
    lookup_code, nearest, nearest_within, slashed,
};
pub use text::Lines;
pub use unit::{DIM_STEP, Dims, Unit, describe, kind, unit, units, usual};
pub use version::{
    ArcVersion, COMPILER_VERSION, CURRENT_EDITION, DEFAULT_EDITION, Edition, ParseArcVersionError,
    SUPPORTED_MAX, SUPPORTED_MIN,
};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
