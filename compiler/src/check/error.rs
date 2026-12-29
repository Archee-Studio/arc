use crate::syntax::Span;
use arc_kernel::units::Dims;
use thiserror::Error;

use crate::check::say;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum CheckError {
    #[error("parse error in {file}: {message}")]
    Parse {
        file: String,
        message: String,
        span: Span,
    },
    #[error("`{name}` is already defined in this file")]
    DuplicateSymbol {
        name: String,
        first: Span,
        second: Span,
    },
    #[error("there is no {kind} `{name}`{hint}")]
    UnresolvedSymbol {
        kind: &'static str,
        name: String,
        hint: String,
        span: Span,
    },
    #[error("unguarded recursive part `{part}`")]
    UnguardedRecursion { part: String, span: Span },
    #[error("non-decreasing recursive part `{part}` for parameter `{param}`")]
    NonDecreasingRecursion {
        part: String,
        param: String,
        span: Span,
    },
    #[error("unknown type `{name}`")]
    UnknownType { name: String, span: Span },
    #[error("unknown unit `{unit}`: {detail}")]
    UnknownUnit {
        unit: String,
        detail: String,
        span: Span,
    },
    #[error("`{op}` needs two of the same kind: one side is {}, the other {}", say::dims(*lhs), say::dims(*rhs))]
    DimensionMismatch {
        op: &'static str,
        lhs: Dims,
        rhs: Dims,
        span: Span,
    },
    #[error("type mismatch: expected {expected}, found {found}")]
    TypeMismatch {
        expected: String,
        found: String,
        span: Span,
    },
    #[error("invalid port domain `{domain}` on port `{port}`")]
    InvalidPortDomain {
        port: String,
        domain: String,
        span: Span,
    },
    #[error("invalid port direction `{direction}` on port `{port}`")]
    InvalidPortDirection {
        port: String,
        direction: String,
        span: Span,
    },
    #[error("invalid port connection `{from}` -> `{to}`: {reason}")]
    InvalidPortConnection {
        from: String,
        to: String,
        reason: String,
        span: Span,
    },
    #[error("invalid normative citation `{citation}`: {detail}")]
    InvalidNormRef {
        citation: String,
        detail: String,
        span: Span,
    },
    #[error("provenance error: {detail}")]
    Provenance { detail: String, span: Span },
    #[error("`{caller}` uses `{what}`, which needs `{wanted}`: {}", ways_out(.wanted, .layers))]
    MissingLayer {
        file: Box<str>,
        caller: Box<str>,
        what: Box<str>,
        wanted: String,
        layers: Vec<String>,
        span: Span,
    },
    #[error("{message}")]
    Taught { message: String, span: Span },
    #[error("air encoding error: {detail}")]
    Air { detail: String },
}

impl CheckError {
    #[must_use]
    pub const fn span(&self) -> Option<Span> {
        match self {
            Self::Parse { span, .. }
            | Self::UnresolvedSymbol { span, .. }
            | Self::UnguardedRecursion { span, .. }
            | Self::NonDecreasingRecursion { span, .. }
            | Self::UnknownType { span, .. }
            | Self::UnknownUnit { span, .. }
            | Self::DimensionMismatch { span, .. }
            | Self::TypeMismatch { span, .. }
            | Self::InvalidPortDomain { span, .. }
            | Self::InvalidPortDirection { span, .. }
            | Self::InvalidPortConnection { span, .. }
            | Self::InvalidNormRef { span, .. }
            | Self::MissingLayer { span, .. }
            | Self::Taught { span, .. }
            | Self::Provenance { span, .. } => Some(*span),
            Self::DuplicateSymbol { second, .. } => Some(*second),
            Self::Air { .. } => None,
        }
    }
}

pub(crate) fn ways_out(wanted: &str, layers: &[String]) -> String {
    match layers {
        [] => format!("add `{wanted}` to the `needs` of the caller; no layer offers it yet"),
        [first, ..] => format!(
            "wrap the call in `provide {{ {first} }} {{ ... }}` or add `{wanted}` to the `needs` of the caller; layers that fit: {}",
            layers.join(", ")
        ),
    }
}
