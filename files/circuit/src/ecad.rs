pub mod kicad;

use std::error::Error;
use std::fmt;

pub use kicad::{
    BoardSpec, KeepoutBox, MountHole, check_enclosure_clearance, emit_mount_bosses_arcl,
    parse_kicad_mod, parse_kicad_pcb,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EcadError {
    Parse(String),
    InvalidInput(String),
}

impl fmt::Display for EcadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Parse(msg) => write!(f, "ecad parse error: {msg}"),
            Self::InvalidInput(msg) => write!(f, "ecad invalid input: {msg}"),
        }
    }
}

impl Error for EcadError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EcadFaultKind {
    BoardOutOfBounds,
    KeepoutInterference,
    LidInterference,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EcadFault {
    pub kind: EcadFaultKind,
    pub target: String,
    pub detail: String,
    pub measured: f64,
    pub limit: f64,
}

impl EcadFault {
    #[must_use]
    pub fn new(
        kind: EcadFaultKind,
        target: impl Into<String>,
        detail: impl Into<String>,
        measured: f64,
        limit: f64,
    ) -> Self {
        Self {
            kind,
            target: target.into(),
            detail: detail.into(),
            measured,
            limit,
        }
    }
}
