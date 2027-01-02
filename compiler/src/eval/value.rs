use std::collections::BTreeMap;

use arc_kernel::geom::TopoId;
use crate::syntax::JoinKind;
use arc_kernel::units::{Dims, Quantity};

use crate::eval::band::Band;
use crate::eval::error::EvalError;

pub const EVAL_TOPO_OP_ID: &str = "arc.eval.part.0.1.0";

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FeaAnswer {
    pub stress_mpa: f64,
    pub moved_mm: f64,
    pub limit_mpa: f64,
    pub reserve: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Qty(Quantity),
    Bool(bool),
    Text(String),
    Int(i64),
    Rational {
        num: i64,
        den: u64,
    },
    Interval(Band),
    Range {
        lo: f64,
        hi: f64,
        inclusive: bool,
        dims: Option<Dims>,
    },
    List(Vec<Value>),
    PartInstance(Box<EvaluatedPart>),
    Variant(String),
    Fitted {
        size: Quantity,
        hole: String,
        shaft: String,
    },
}

impl Value {
    #[must_use]
    pub const fn kind_name(&self) -> &'static str {
        match self {
            Self::Qty(_) => "quantity",
            Self::Bool(_) => "bool",
            Self::Text(_) => "text",
            Self::Int(_) => "int",
            Self::Rational { .. } => "rational",
            Self::Interval(_) => "size with a tolerance",
            Self::Range { .. } => "range",
            Self::List(_) => "list",
            Self::PartInstance(_) => "part",
            Self::Variant(_) => "variant",
            Self::Fitted { .. } => "size with a fit",
        }
    }

    #[must_use]
    pub fn bare(self) -> Self {
        match self {
            Self::Fitted { size, .. } => Self::Qty(size),
            other => other,
        }
    }

    pub fn as_bool(&self) -> Result<bool, EvalError> {
        match self {
            Self::Bool(b) => Ok(*b),
            other => Err(EvalError::TypeMismatch {
                expected: "bool",
                actual: other.kind_name(),
            }),
        }
    }

    pub fn as_int(&self) -> Result<i64, EvalError> {
        match self {
            Self::Int(n) => Ok(*n),
            other => Err(EvalError::TypeMismatch {
                expected: "int",
                actual: other.kind_name(),
            }),
        }
    }

    pub fn as_rational(&self) -> Result<(i64, u64), EvalError> {
        match self {
            Self::Rational { num, den } => Ok((*num, *den)),
            other => Err(EvalError::TypeMismatch {
                expected: "rational",
                actual: other.kind_name(),
            }),
        }
    }

    pub fn as_qty(&self) -> Result<Quantity, EvalError> {
        match self {
            Self::Qty(q) | Self::Fitted { size: q, .. } => Ok(*q),
            other => Err(EvalError::TypeMismatch {
                expected: "quantity",
                actual: other.kind_name(),
            }),
        }
    }

    pub fn as_text(&self) -> Result<&str, EvalError> {
        match self {
            Self::Text(s) => Ok(s.as_str()),
            other => Err(EvalError::TypeMismatch {
                expected: "text",
                actual: other.kind_name(),
            }),
        }
    }

    pub fn as_interval(&self) -> Result<Band, EvalError> {
        match self {
            Self::Interval(iv) => Ok(*iv),
            other => Err(EvalError::TypeMismatch {
                expected: "interval",
                actual: other.kind_name(),
            }),
        }
    }

    pub fn as_list(&self) -> Result<&[Value], EvalError> {
        match self {
            Self::List(items) => Ok(items.as_slice()),
            other => Err(EvalError::TypeMismatch {
                expected: "list",
                actual: other.kind_name(),
            }),
        }
    }

    pub fn as_part(&self) -> Result<&EvaluatedPart, EvalError> {
        match self {
            Self::PartInstance(part) => Ok(part.as_ref()),
            other => Err(EvalError::TypeMismatch {
                expected: "part",
                actual: other.kind_name(),
            }),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvaluatedInvariant {
    pub path: String,
    pub message: Option<String>,
    pub said: String,
    pub origin: Option<String>,
    pub passed: bool,
    pub not_run: Option<String>,
    pub file: String,
    pub start: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EvaluatedJoin {
    pub targets: Vec<String>,
    pub kind: JoinKind,
    pub hosts: Vec<String>,
    pub options: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EvaluatedPart {
    pub path: String,
    pub part_name: String,
    pub topo_id: TopoId,
    pub fields: BTreeMap<String, Value>,
    pub children: BTreeMap<String, EvaluatedPart>,
    pub invariants: Vec<EvaluatedInvariant>,
    pub joins: Vec<EvaluatedJoin>,
    pub inputs: Vec<String>,
    pub order: Vec<String>,
    pub absent: Vec<String>,
    pub lets: Vec<String>,
    pub per: BTreeMap<String, String>,
}

impl EvaluatedPart {
    #[must_use]
    pub fn broken_rules(&self) -> Vec<&EvaluatedInvariant> {
        let own = self.invariants.iter().filter(|rule| !rule.passed && rule.not_run.is_none());
        own.chain(self.children.values().flat_map(Self::broken_rules)).collect()
    }

    #[must_use]
    pub fn deferred_rules(&self) -> Vec<&EvaluatedInvariant> {
        let own = self.invariants.iter().filter(|rule| rule.not_run.is_some());
        own.chain(self.children.values().flat_map(Self::deferred_rules)).collect()
    }

    #[must_use]
    pub fn all_invariants_passed(&self) -> bool {
        self.invariants.iter().all(|inv| inv.passed && inv.not_run.is_none())
            && self
                .children
                .values()
                .all(EvaluatedPart::all_invariants_passed)
    }

    #[must_use]
    pub fn part_count(&self) -> usize {
        let mut total = 1usize;
        for child in self.children.values() {
            total = total.saturating_add(child.part_count());
        }
        total
    }
}

pub fn derive_part_topo_id(path: &str, part_name: &str) -> Result<TopoId, EvalError> {
    Ok(TopoId::derive(EVAL_TOPO_OP_ID, part_name, path)?)
}

pub(crate) fn child_path(parent: &str, field: &str) -> String {
    if parent.is_empty() {
        field.to_owned()
    } else {
        format!("{parent}.{field}")
    }
}

pub(crate) fn indexed_path(parent: &str, index: usize) -> String {
    if parent.is_empty() {
        index.to_string()
    } else {
        format!("{parent}.{index}")
    }
}
