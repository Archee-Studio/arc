use std::collections::BTreeMap;

use crate::air::{AirPacket, Digest, PortDirection, PortDomain, SemVer, SymbolKind, UnitPhase};
use crate::provenance::{Origin, ProvId, ProvenanceGraph};
use crate::syntax::Span;
use arc_kernel::units::Dims;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ty {
    Qty(Dims),
    AffineQty(Dims),
    U32,
    F64,
    Bool,
    Str,
    Unit,
    Enum(String),
    Part(String),
    Port(String),
    Trait(String),
    Fn {
        params: Vec<Ty>,
        ret: Box<Ty>,
    },
    Tuple(Vec<Ty>),
    Range(Box<Ty>),
    List(Box<Ty>),
    Unknown,
}

impl Ty {
    #[must_use]
    pub const fn dims(&self) -> Option<Dims> {
        match self {
            Self::Qty(d) | Self::AffineQty(d) => Some(*d),
            _ => None,
        }
    }

    #[must_use]
    pub fn is_whole(&self) -> bool {
        match self {
            Self::Unknown => false,
            Self::List(inner) | Self::Range(inner) => inner.is_whole(),
            Self::Tuple(items) => items.iter().all(Self::is_whole),
            _ => true,
        }
    }

    #[must_use]
    pub const fn is_numeric_scalar(&self) -> bool {
        matches!(self, Self::U32 | Self::F64)
    }

    #[must_use]
    pub fn display_name(&self) -> String {
        match self {
            Self::Qty(d) => format!("qty[{d}]"),
            Self::AffineQty(d) => format!("affine qty[{d}]"),
            Self::U32 => "u32".to_owned(),
            Self::F64 => "f64".to_owned(),
            Self::Bool => "bool".to_owned(),
            Self::Str => "str".to_owned(),
            Self::Unit => "()".to_owned(),
            Self::Enum(n) | Self::Part(n) | Self::Port(n) | Self::Trait(n) => n.clone(),
            Self::Fn { params, ret } => {
                let ps: Vec<String> = params.iter().map(Self::display_name).collect();
                format!("fn({}) -> {}", ps.join(", "), ret.display_name())
            }
            Self::Tuple(items) => {
                let parts: Vec<String> = items.iter().map(Self::display_name).collect();
                format!("({})", parts.join(", "))
            }
            Self::Range(inner) => format!("range<{}>", inner.display_name()),
            Self::List(inner) => format!("list<{}>", inner.display_name()),
            Self::Unknown => "unknown".to_owned(),
        }
    }
}

#[must_use]
pub const fn units_to_air_dims(dims: Dims) -> crate::air::Dims {
    crate::air::Dims(dims.0)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedPort {
    pub name: String,
    pub is_pub: bool,
    pub domain: PortDomain,
    pub direction: PortDirection,
    pub effort_dims: Dims,
    pub flow_dims: Dims,
    pub required: bool,
    pub topo_id: u64,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedPart {
    pub name: String,
    pub is_pub: bool,
    pub params: Vec<(String, Ty)>,
    pub needs: Vec<String>,
    pub ports: BTreeMap<String, String>,
    pub child_parts: BTreeMap<String, String>,
    pub recursive: bool,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedSymbol {
    pub name: String,
    pub kind: SymbolKind,
    pub is_pub: bool,
    pub dims: Dims,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProvenanceEntry {
    pub file: String,
    pub label: String,
    pub origin: Origin,
    pub prov_id: ProvId,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpanRecord {
    pub file: String,
    pub symbol: String,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct CheckedUnit {
    pub package: String,
    pub version: SemVer,
    pub symbols: Vec<ResolvedSymbol>,
    pub parts: BTreeMap<String, ResolvedPart>,
    pub ports: BTreeMap<String, ResolvedPort>,
    pub needs: Vec<String>,
    pub provides: Vec<(String, String)>,
    pub provenance: ProvenanceGraph,
    pub prov_entries: Vec<ProvenanceEntry>,
    pub spans: Vec<SpanRecord>,
}

#[derive(Debug, Clone)]
pub struct CompiledUnit {
    pub checked: CheckedUnit,
    pub packet: AirPacket<UnitPhase>,
    pub seal_id: Digest,
    pub body_id: Digest,
    pub file_digest: Digest,
}
