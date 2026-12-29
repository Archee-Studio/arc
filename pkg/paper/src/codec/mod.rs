pub mod acadrust;
pub mod cadaver;
pub(crate) mod dxf;
pub mod layers;
pub(crate) mod plain_dxf;
pub(crate) mod plain_svg;
pub(crate) mod print;
pub mod provenance;
mod store;
pub(crate) mod svg;

use std::path::Path;

use ::acadrust::DxfVersion;

pub use self::acadrust::AcadrustCodec;
pub use self::cadaver::CadaverCodec;
pub use self::layers::{
    TCVN_COURSE_LAYERS, TcvnLayerSpec, classify_layer, tcvn_layer_for_role,
};
pub use self::provenance::{
    OWNER_APP_ID, PartPicture, SheetProvenance, read_provenance_at_bytes, read_provenance_bytes,
};
use crate::error::PaperError;
use crate::ink::paper::Sheet;

pub const DRAWING_BACKEND_ENV: &str = "ARC_DRAWING_BACKEND";
const LEGACY_ENV: &str = "ARC_CAD_ENGINE";

pub(crate) fn werr(msg: impl Into<String>) -> PaperError {
    PaperError::Write(msg.into())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DrawingFormat {
    DwgR2000,
    DwgR2004,
    DwgR2007,
    DwgR2010,
    DwgR2013,
    DwgR2018,
    Dxf,
    DxfBinary,
    DxfR12,
    Glb,
}

impl DrawingFormat {
    #[must_use]
    pub const fn cadaver_format(self) -> &'static str {
        match self {
            Self::DwgR2000 => "dwg-ac15",
            Self::DwgR2004 => "dwg-ac18",
            Self::DwgR2007 => "dwg-ac21",
            Self::DwgR2010 => "dwg-ac24",
            Self::DwgR2013 => "dwg-ac27",
            Self::DwgR2018 => "dwg-ac32",
            Self::Dxf => "dxf",
            Self::DxfBinary => "dxf-binary",
            Self::DxfR12 => "dxf-r12",
            Self::Glb => "glb",
        }
    }

    #[must_use]
    pub const fn extension(self) -> &'static str {
        match self {
            Self::Dxf | Self::DxfBinary | Self::DxfR12 => "dxf",
            Self::Glb => "glb",
            Self::DwgR2000
            | Self::DwgR2004
            | Self::DwgR2007
            | Self::DwgR2010
            | Self::DwgR2013
            | Self::DwgR2018 => "dwg",
        }
    }

    #[must_use]
    pub(crate) const fn acadrust_version(self) -> Option<DxfVersion> {
        match self {
            Self::DwgR2000 => Some(DxfVersion::AC1015),
            Self::DwgR2004 => Some(DxfVersion::AC1018),
            Self::DwgR2007 => Some(DxfVersion::AC1021),
            Self::DwgR2010 => Some(DxfVersion::AC1024),
            Self::DwgR2013 => Some(DxfVersion::AC1027),
            Self::DwgR2018 | Self::Dxf | Self::DxfBinary => Some(DxfVersion::AC1032),
            Self::DxfR12 => Some(DxfVersion::AC1009),
            Self::Glb => None,
        }
    }

    #[must_use]
    pub const fn is_dxf(self) -> bool {
        matches!(self, Self::Dxf | Self::DxfBinary | Self::DxfR12)
    }

    #[must_use]
    pub const fn is_dwg(self) -> bool {
        matches!(
            self,
            Self::DwgR2000
                | Self::DwgR2004
                | Self::DwgR2007
                | Self::DwgR2010
                | Self::DwgR2013
                | Self::DwgR2018
        )
    }

    #[must_use]
    pub fn parse_emit_target(raw: &str) -> Option<Self> {
        match raw.to_ascii_lowercase().as_str() {
            "dwg" | "dwg-r2018" | "dwg-ac32" => Some(Self::DwgR2018),
            "dwg-r2013" | "dwg-ac27" => Some(Self::DwgR2013),
            "dwg-r2010" | "dwg-ac24" => Some(Self::DwgR2010),
            "dwg-r2007" | "dwg-ac21" => Some(Self::DwgR2007),
            "dwg-r2004" | "dwg-ac18" => Some(Self::DwgR2004),
            "dwg-r2000" | "dwg-ac15" => Some(Self::DwgR2000),
            "dxf" => Some(Self::Dxf),
            "dxf-binary" => Some(Self::DxfBinary),
            "dxf-r12" => Some(Self::DxfR12),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DrawingParity {
    pub raw_json: String,
    pub version: Option<String>,
    pub entity_count: Option<u64>,
    pub layer_count: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DrawingAudit {
    pub raw_output: String,
    pub errors: u64,
    pub warnings: u64,
    pub passed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DrawingDiff {
    pub raw_output: String,
    pub identical: bool,
}

pub trait CadCodec {
    fn name(&self) -> &str;
    fn available(&self) -> bool;
    fn version(&self) -> Result<String, PaperError>;
    fn encode(&self, sheet: &Sheet, format: DrawingFormat) -> Result<Vec<u8>, PaperError>;
    fn decode(&self, bytes: &[u8]) -> Result<Sheet, PaperError>;
    fn encode_svg(&self, sheet: &Sheet) -> String;
    fn encode_pdf(&self, sheet: &Sheet) -> Result<Vec<u8>, PaperError>;
    fn encode_png(&self, sheet: &Sheet) -> Result<Vec<u8>, PaperError>;
    fn convert(
        &self,
        input: &Path,
        output: &Path,
        format: DrawingFormat,
    ) -> Result<String, PaperError>;
    fn transcode_dxf_bytes(
        &self,
        dxf_bytes: &[u8],
        format: DrawingFormat,
    ) -> Result<Vec<u8>, PaperError>;
    fn parity(&self, drawing: &Path) -> Result<DrawingParity, PaperError>;
    fn audit(&self, drawing: &Path) -> Result<DrawingAudit, PaperError>;
    fn diff(&self, a: &Path, b: &Path) -> Result<DrawingDiff, PaperError>;
    fn render_png(
        &self,
        drawing: &Path,
        output: &Path,
        width: u32,
        height: u32,
    ) -> Result<String, PaperError>;
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DrawingBackend {
    #[default]
    Auto,
    Builtin,
    Cadaver,
}

impl DrawingBackend {
    pub fn parse(raw: &str) -> Result<Self, PaperError> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "auto" | "" => Ok(Self::Auto),
            "builtin" | "acadrust" | "rust" => Ok(Self::Builtin),
            "cadaver" => Ok(Self::Cadaver),
            other => Err(werr(format!(
                "unknown drawing backend `{other}` (expected builtin|cadaver|auto)"
            ))),
        }
    }

    #[must_use]
    pub fn from_env() -> Self {
        let read = |k: &str| std::env::var(k).ok().and_then(|v| Self::parse(&v).ok());
        read(DRAWING_BACKEND_ENV)
            .or_else(|| read(LEGACY_ENV))
            .unwrap_or(Self::Auto)
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Builtin => "builtin",
            Self::Cadaver => "cadaver",
        }
    }
}

#[must_use]
pub fn resolve_backend(kind: DrawingBackend) -> DrawingBackend {
    match kind {
        DrawingBackend::Builtin => DrawingBackend::Builtin,
        DrawingBackend::Cadaver => DrawingBackend::Cadaver,
        DrawingBackend::Auto => match DrawingBackend::from_env() {
            DrawingBackend::Builtin => DrawingBackend::Builtin,
            DrawingBackend::Cadaver => DrawingBackend::Cadaver,
            DrawingBackend::Auto if CadaverCodec::detect().is_some() => DrawingBackend::Cadaver,
            DrawingBackend::Auto => DrawingBackend::Builtin,
        },
    }
}

pub fn select_codec(kind: DrawingBackend) -> Result<Box<dyn CadCodec>, PaperError> {
    match resolve_backend(kind) {
        DrawingBackend::Builtin | DrawingBackend::Auto => Ok(Box::new(AcadrustCodec::new())),
        DrawingBackend::Cadaver => {
            let cli = CadaverCodec::detect().ok_or_else(|| {
                werr("cadaver binary unavailable (use `--drawing-backend builtin` or install cadaver)")
            })?;
            let codec: Box<dyn CadCodec> = Box::new(cli);
            Ok(codec)
        }
    }
}
