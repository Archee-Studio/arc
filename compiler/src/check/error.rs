use crate::syntax::Span;
use arc_kernel::units::Dims;
use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum CheckError {
    #[error("parse error in {file}: {message} at {span:?}")]
    Parse {
        file: String,
        message: String,
        span: Span,
    },
    #[error("duplicate symbol `{name}` at {second:?} (first defined at {first:?})")]
    DuplicateSymbol {
        name: String,
        first: Span,
        second: Span,
    },
    #[error("unresolved {kind} `{name}` at {span:?}")]
    UnresolvedSymbol {
        kind: &'static str,
        name: String,
        span: Span,
    },
    #[error("unguarded recursive part `{part}` at {span:?}")]
    UnguardedRecursion { part: String, span: Span },
    #[error("non-decreasing recursive part `{part}` for parameter `{param}` at {span:?}")]
    NonDecreasingRecursion {
        part: String,
        param: String,
        span: Span,
    },
    #[error("unknown type `{name}` at {span:?}")]
    UnknownType { name: String, span: Span },
    #[error("unknown unit `{unit}`: {detail} at {span:?}")]
    UnknownUnit {
        unit: String,
        detail: String,
        span: Span,
    },
    #[error("dimension mismatch for `{op}`: left has {lhs}, right has {rhs} at {span:?}")]
    DimensionMismatch {
        op: &'static str,
        lhs: Dims,
        rhs: Dims,
        span: Span,
    },
    #[error("type mismatch: expected {expected}, found {found} at {span:?}")]
    TypeMismatch {
        expected: String,
        found: String,
        span: Span,
    },
    #[error("invalid port domain `{domain}` on port `{port}` at {span:?}")]
    InvalidPortDomain {
        port: String,
        domain: String,
        span: Span,
    },
    #[error("invalid port direction `{direction}` on port `{port}` at {span:?}")]
    InvalidPortDirection {
        port: String,
        direction: String,
        span: Span,
    },
    #[error("invalid port connection `{from}` -> `{to}`: {reason} at {span:?}")]
    InvalidPortConnection {
        from: String,
        to: String,
        reason: String,
        span: Span,
    },
    #[error("invalid normative citation `{citation}`: {detail} at {span:?}")]
    InvalidNormRef {
        citation: String,
        detail: String,
        span: Span,
    },
    #[error("provenance error: {detail} at {span:?}")]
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
