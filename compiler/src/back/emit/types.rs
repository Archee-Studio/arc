use std::collections::BTreeSet;
use std::fmt;

use crate::mid::air::{Digest, Dims, SemVer};
use crate::mid::link::LinkedOutput;
use arc_sys::io::WireWriter;

use crate::back::emit::error::EmitError;

pub const MANIFEST_DOMAIN: &str = "arc.emit.manifest.0.1.0";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ViewKind {
    Ir,
    Doc,
    Bom,
    Wasm,
    Draw2d,
    Model3d,
    Cam,
    Pcb,
    Robot,
}

impl ViewKind {
    pub const ALL: [Self; 9] = [
        Self::Ir,
        Self::Doc,
        Self::Bom,
        Self::Wasm,
        Self::Draw2d,
        Self::Model3d,
        Self::Cam,
        Self::Pcb,
        Self::Robot,
    ];

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ir => "ir",
            Self::Doc => "doc",
            Self::Bom => "bom",
            Self::Wasm => "wasm",
            Self::Draw2d => "2d",
            Self::Model3d => "3d",
            Self::Cam => "cam",
            Self::Pcb => "pcb",
            Self::Robot => "robot",
        }
    }
}

impl fmt::Display for ViewKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

pub fn validate_rel_path(rel_path: &str) -> Result<(), EmitError> {
    if rel_path.is_empty() {
        return Err(EmitError::EmptyArtifactPath);
    }
    if rel_path.starts_with('/')
        || rel_path.starts_with('\\')
        || rel_path.ends_with('/')
        || rel_path.contains('\\')
        || rel_path.contains('\0')
        || rel_path.contains("//")
    {
        return Err(EmitError::UnsafeArtifactPath(rel_path.to_owned()));
    }
    for segment in rel_path.split('/') {
        if segment.is_empty() || segment == "." || segment == ".." {
            return Err(EmitError::UnsafeArtifactPath(rel_path.to_owned()));
        }
    }
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Artifact {
    pub rel_path: String,
    pub bytes: Vec<u8>,
    pub digest: Digest,
}

impl Artifact {
    pub fn new(rel_path: impl Into<String>, bytes: Vec<u8>) -> Result<Self, EmitError> {
        let path = rel_path.into();
        validate_rel_path(&path)?;
        let digest = Digest::from_hash(blake3::hash(&bytes));
        Ok(Self {
            rel_path: path,
            bytes,
            digest,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArtifactSet {
    pub artifacts: Vec<Artifact>,
    pub manifest_digest: Digest,
    pub total_bytes: u64,
}

impl ArtifactSet {
    pub fn from_artifacts(mut artifacts: Vec<Artifact>) -> Result<Self, EmitError> {
        let mut seen = BTreeSet::new();
        for artifact in &artifacts {
            validate_rel_path(&artifact.rel_path)?;
            if !seen.insert(artifact.rel_path.as_str()) {
                return Err(EmitError::DuplicateArtifactPath(artifact.rel_path.clone()));
            }
        }
        artifacts.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));

        let mut writer = WireWriter::new();
        writer.write_str(MANIFEST_DOMAIN)?;
        let count = u64::try_from(artifacts.len()).map_err(|err| {
            EmitError::UnsafeArtifactPath(format!("artifact count overflow: {err}"))
        })?;
        writer.write_u64(count);

        let mut total_bytes = 0_u64;
        for artifact in &artifacts {
            writer.write_str(&artifact.rel_path)?;
            let byte_len = u64::try_from(artifact.bytes.len()).map_err(|err| {
                EmitError::UnsafeArtifactPath(format!("artifact size overflow: {err}"))
            })?;
            writer.write_u64(byte_len);
            writer.write_raw(artifact.digest.as_bytes());
            total_bytes = total_bytes.saturating_add(byte_len);
        }

        let manifest_digest = Digest::from_hash(blake3::hash(writer.as_bytes()));
        Ok(Self {
            artifacts,
            manifest_digest,
            total_bytes,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackageSummary {
    pub name: String,
    pub version: SemVer,
    pub seal_id: Digest,
    pub body_id: Digest,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SolvedParam {
    pub name: String,
    pub value: f64,
    pub unit: String,
    pub dims: Dims,
}

#[derive(Clone, Debug, PartialEq)]
pub enum WatExpr {
    Const(f64),
    Param(usize),
    Add(Box<WatExpr>, Box<WatExpr>),
    Sub(Box<WatExpr>, Box<WatExpr>),
    Mul(Box<WatExpr>, Box<WatExpr>),
    Div(Box<WatExpr>, Box<WatExpr>),
    Neg(Box<WatExpr>),
    Sqrt(Box<WatExpr>),
    Min(Box<WatExpr>, Box<WatExpr>),
    Max(Box<WatExpr>, Box<WatExpr>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct WatFunction {
    pub name: String,
    pub params: Vec<String>,
    pub body: WatExpr,
}

#[derive(Clone, Copy, Debug)]
pub struct EmitInput<'a> {
    pub design_name: &'a str,
    pub packages: &'a [PackageSummary],
    pub linked: &'a LinkedOutput,
    pub solved_params: &'a [SolvedParam],
    pub wat_functions: &'a [WatFunction],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BomLine {
    pub body_digest: Digest,
    pub representative_name: String,
    pub qty: usize,
    pub packages: Vec<String>,
}
