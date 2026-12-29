use std::collections::BTreeSet;
use std::fs;
use std::io::Cursor;
use std::path::Path;

use acadrust::{CadDocument, DwgReader, DwgWriter, DxfReader, DxfVersion, DxfWriter, EntityType, types::{Vector2, Vector3}};

use crate::cadaver::CadaverEngine;
use crate::error::PaperError;

pub const DRAWING_BACKEND_ENV: &str = "ARC_DRAWING_BACKEND";
const LEGACY_ENV: &str = "ARC_CAD_ENGINE";
const BUILTIN_VERSION: &str = "builtin (acadrust 0.6.9)";

fn werr(msg: impl Into<String>) -> PaperError { PaperError::Write(msg.into()) }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DrawingFormat {
    DwgR2000, DwgR2004, DwgR2007, DwgR2010, DwgR2013, DwgR2018,
    Dxf, DxfBinary, DxfR12, Glb,
}

impl DrawingFormat {
    #[must_use]
    pub const fn as_cli_arg(self) -> &'static str {
        match self {
            Self::DwgR2000 => "dwg-ac15", Self::DwgR2004 => "dwg-ac18", Self::DwgR2007 => "dwg-ac21",
            Self::DwgR2010 => "dwg-ac24", Self::DwgR2013 => "dwg-ac27", Self::DwgR2018 => "dwg-ac32",
            Self::Dxf => "dxf", Self::DxfBinary => "dxf-binary", Self::DxfR12 => "dxf-r12", Self::Glb => "glb",
        }
    }
    #[must_use]
    pub const fn extension(self) -> &'static str {
        match self { Self::Dxf | Self::DxfBinary | Self::DxfR12 => "dxf", Self::Glb => "glb", _ => "dwg" }
    }
    #[must_use]
    pub(crate) const fn dxf_version(self) -> Option<DxfVersion> {
        match self {
            Self::DwgR2000 => Some(DxfVersion::AC1015), Self::DwgR2004 => Some(DxfVersion::AC1018),
            Self::DwgR2007 => Some(DxfVersion::AC1021), Self::DwgR2010 => Some(DxfVersion::AC1024),
            Self::DwgR2013 => Some(DxfVersion::AC1027), Self::DwgR2018 | Self::Dxf | Self::DxfBinary => Some(DxfVersion::AC1032),
            Self::DxfR12 => Some(DxfVersion::AC1009), Self::Glb => None,
        }
    }
    #[must_use]
    pub fn parse_emit_target(raw: &str) -> Option<Self> {
        match raw.to_ascii_lowercase().as_str() {
            "dwg" | "dwg-r2018" | "dwg-ac32" => Some(Self::DwgR2018), "dwg-r2013" | "dwg-ac27" => Some(Self::DwgR2013),
            "dwg-r2010" | "dwg-ac24" => Some(Self::DwgR2010), "dwg-r2007" | "dwg-ac21" => Some(Self::DwgR2007),
            "dwg-r2004" | "dwg-ac18" => Some(Self::DwgR2004), "dwg-r2000" | "dwg-ac15" => Some(Self::DwgR2000),
            "dxf" => Some(Self::Dxf), "dxf-binary" => Some(Self::DxfBinary), "dxf-r12" => Some(Self::DxfR12),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DrawingParity { pub raw_json: String, pub version: Option<String>, pub entity_count: Option<u64>, pub layer_count: Option<u64> }
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DrawingAudit { pub raw_output: String, pub errors: u64, pub warnings: u64, pub passed: bool }
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DrawingDiff { pub raw_output: String, pub identical: bool }

pub trait DrawingEngine {
    fn name(&self) -> &str;
    fn available(&self) -> bool;
    fn version(&self) -> Result<String, PaperError>;
    fn convert(&self, input: &Path, output: &Path, format: DrawingFormat) -> Result<String, PaperError>;
    fn transcode_dxf_bytes(&self, dxf_bytes: &[u8], format: DrawingFormat) -> Result<Vec<u8>, PaperError>;
    fn parity(&self, drawing: &Path) -> Result<DrawingParity, PaperError>;
    fn audit(&self, drawing: &Path) -> Result<DrawingAudit, PaperError>;
    fn diff(&self, a: &Path, b: &Path) -> Result<DrawingDiff, PaperError>;
    fn render_png(&self, drawing: &Path, output: &Path, width: u32, height: u32) -> Result<String, PaperError>;
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DrawingBackend { #[default] Auto, Builtin, Cadaver }

impl DrawingBackend {
    pub fn parse(raw: &str) -> Result<Self, PaperError> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "auto" | "" => Ok(Self::Auto),
            "builtin" | "acadrust" | "rust" => Ok(Self::Builtin),
            "cadaver" => Ok(Self::Cadaver),
            other => Err(werr(format!("unknown drawing backend `{other}` (expected builtin|cadaver|auto)"))),
        }
    }

    #[must_use]
    pub fn from_env() -> Self {
        let read = |k: &str| std::env::var(k).ok().and_then(|v| Self::parse(&v).ok());
        read(DRAWING_BACKEND_ENV).or_else(|| read(LEGACY_ENV)).unwrap_or(Self::Auto)
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self { Self::Auto => "auto", Self::Builtin => "builtin", Self::Cadaver => "cadaver" }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct BuiltinCadEngine;

impl BuiltinCadEngine {
    #[must_use]
    pub const fn new() -> Self { Self }
}

fn read_doc(path: &Path) -> Result<CadDocument, PaperError> {
    let bytes = fs::read(path).map_err(|e| werr(format!("read `{}`: {e}", path.display())))?;
    read_doc_bytes(&bytes)
}

fn read_doc_bytes(bytes: &[u8]) -> Result<CadDocument, PaperError> {
    if bytes.get(..4) == Some(b"AC10".as_slice()) {
        DwgReader::from_stream(Cursor::new(bytes.to_vec())).read().map_err(|e| werr(format!("builtin DWG read: {e}")))
    } else {
        DxfReader::from_reader(Cursor::new(bytes.to_vec()))
            .map_err(|e| werr(format!("builtin DXF init: {e}")))?
            .read()
            .map_err(|e| werr(format!("builtin DXF read: {e}")))
    }
}

fn write_doc_bytes(doc: &mut CadDocument, format: DrawingFormat) -> Result<Vec<u8>, PaperError> {
    use DrawingFormat as F;
    doc.version = format.dxf_version().ok_or_else(|| werr(format!("builtin unsupported `{}`; use `--drawing-backend cadaver`", format.as_cli_arg())))?;
    match format {
        F::DwgR2000 | F::DwgR2004 | F::DwgR2007 | F::DwgR2010 | F::DwgR2013 | F::DwgR2018 => DwgWriter::write_to_vec(doc).map_err(|e| format!("DWG write: {e}")),
        F::Dxf => DxfWriter::new(doc).write_to_vec().map_err(|e| format!("DXF write: {e}")),
        F::DxfBinary => DxfWriter::new_binary(doc).write_to_vec().map_err(|e| format!("binary DXF write: {e}")),
        F::DxfR12 => DxfWriter::new(doc).with_version(DxfVersion::AC1009).write_to_vec().map_err(|e| format!("DXF R12 write: {e}")),
        F::Glb => Err("GLB export unsupported; use `--drawing-backend cadaver`".to_owned()),
    }.map_err(|e| werr(format!("builtin {e}")))
}

fn to_u64(n: usize) -> u64 { u64::try_from(n).unwrap_or(u64::MAX) }

fn qf(v: f64) -> String {
    if !v.is_finite() { return "nf".into(); }
    format!("{:.4}", if v.abs() < 5e-5 { 0.0 } else { v })
}
fn q2(v: Vector2) -> String { format!("{},{}", qf(v.x), qf(v.y)) }
fn qv(v: Vector3) -> String { format!("{},{},{}", qf(v.x), qf(v.y), qf(v.z)) }
fn qvs(vs: &[Vector3]) -> String { vs.iter().copied().map(qv).collect::<Vec<_>>().join(";") }

fn entity_sig(e: &EntityType) -> String {
    use EntityType as T;
    let l = &e.common().layer;
    match e {
        T::Line(e) => format!("{l}|L|{}->{}", qv(e.start), qv(e.end)),
        T::Circle(e) => format!("{l}|C|{}|{}", qv(e.center), qf(e.radius)),
        T::Arc(e) => format!("{l}|A|{}|{}|{},{}", qv(e.center), qf(e.radius), qf(e.start_angle), qf(e.end_angle)),
        T::Ellipse(e) => format!("{l}|E|{}|{}|{}|{},{}", qv(e.center), qv(e.major_axis), qf(e.minor_axis_ratio), qf(e.start_parameter), qf(e.end_parameter)),
        T::LwPolyline(e) => format!("{l}|LW|{}|{}", e.is_closed, e.vertices.iter().map(|v| format!("{}@{}", q2(v.location), qf(v.bulge))).collect::<Vec<_>>().join(";")),
        T::Polyline2D(e) => format!("{l}|P2|{}|{}", e.is_closed(), e.vertices.iter().map(|v| format!("{}@{}", qv(v.location), qf(v.bulge))).collect::<Vec<_>>().join(";")),
        T::Polyline3D(e) => format!("{l}|P3|{}|{}", e.is_closed(), e.vertices.iter().map(|v| qv(v.position)).collect::<Vec<_>>().join(";")),
        T::Text(e) => format!("{l}|T|{}|{}|{}|{:?}", qv(e.insertion_point), qf(e.height), qf(e.rotation), e.value),
        T::MText(e) => format!("{l}|MT|{}|{}|{}|{:?}", qv(e.insertion_point), qf(e.height), qf(e.rotation), e.value),
        T::Dimension(e) => { let b = e.base(); format!("{l}|D|{}|{}|{:?}", qv(b.definition_point), qv(b.text_middle_point), b.text) }
        T::Leader(e) => format!("{l}|LD|{}", qvs(&e.vertices)),
        T::Hatch(e) => format!("{l}|H|{:?}|{}|{}|{}", e.pattern.name, qf(e.pattern_scale), qf(e.pattern_angle), e.paths.len()),
        T::Solid(e) => format!("{l}|S|{}", qvs(&[e.first_corner, e.second_corner, e.third_corner, e.fourth_corner])),
        T::Insert(e) => format!("{l}|I|{:?}|{}|{},{},{}|{}", e.block_name, qv(e.insert_point), qf(e.x_scale()), qf(e.y_scale()), qf(e.z_scale()), qf(e.rotation)),
        T::Spline(e) => format!("{l}|SP|{}|{}", e.degree, qvs(&e.control_points)),
        T::Point(e) => format!("{l}|PT|{}", qv(e.location)),
        _ => format!("{l}|O"),
    }
}

fn entity_signatures(doc: &CadDocument) -> Vec<String> {
    let mut s: Vec<String> = doc.entities().map(entity_sig).collect();
    s.sort();
    s
}

fn layer_names(doc: &CadDocument) -> BTreeSet<String> {
    doc.layers.iter().map(|l| l.name.clone()).collect()
}

impl DrawingEngine for BuiltinCadEngine {
    fn name(&self) -> &str { "builtin" }
    fn available(&self) -> bool { true }
    fn version(&self) -> Result<String, PaperError> { Ok(BUILTIN_VERSION.to_owned()) }

    fn convert(&self, input: &Path, output: &Path, format: DrawingFormat) -> Result<String, PaperError> {
        let mut doc = read_doc(input)?;
        let bytes = write_doc_bytes(&mut doc, format)?;
        fs::write(output, &bytes).map_err(|e| werr(format!("write `{}`: {e}", output.display())))?;
        Ok(format!("builtin converted `{}` -> `{}` ({}, {} bytes)", input.display(), output.display(), format.as_cli_arg(), bytes.len()))
    }
    fn transcode_dxf_bytes(&self, dxf_bytes: &[u8], format: DrawingFormat) -> Result<Vec<u8>, PaperError> {
        write_doc_bytes(&mut read_doc_bytes(dxf_bytes)?, format)
    }
    fn parity(&self, drawing: &Path) -> Result<DrawingParity, PaperError> {
        let doc = read_doc(drawing)?;
        let version = doc.version.as_str().to_owned();
        let (entities, layers) = (to_u64(doc.entity_count()), to_u64(doc.layers.len()));
        Ok(DrawingParity { raw_json: format!("{{\"engine\":\"builtin\",\"version\":\"{version}\",\"entity_count\":{entities},\"layer_count\":{layers}}}"), version: Some(version), entity_count: Some(entities), layer_count: Some(layers) })
    }
    fn audit(&self, drawing: &Path) -> Result<DrawingAudit, PaperError> {
        let doc = read_doc(drawing)?;
        let rep = doc.audit();
        let (errors, warnings) = (to_u64(rep.error_count()), to_u64(rep.warning_count()));
        let passed = errors == 0;
        Ok(DrawingAudit { raw_output: format!("{{\"engine\":\"builtin\",\"checked_entities\":{},\"errors\":{errors},\"warnings\":{warnings},\"clean\":{passed}}}", rep.scanned_entities), errors, warnings, passed })
    }
    fn diff(&self, a: &Path, b: &Path) -> Result<DrawingDiff, PaperError> {
        let (da, db) = (read_doc(a)?, read_doc(b)?);
        let identical = da.version == db.version && entity_signatures(&da) == entity_signatures(&db) && layer_names(&da) == layer_names(&db);
        let (added, removed) = (db.entity_count().saturating_sub(da.entity_count()), da.entity_count().saturating_sub(db.entity_count()));
        let modified = usize::from(!identical && added == 0 && removed == 0);
        Ok(DrawingDiff { raw_output: format!("{{\"engine\":\"builtin\",\"identical\":{identical},\"added\":{added},\"removed\":{removed},\"modified\":{modified}}}"), identical })
    }
    fn render_png(&self, _: &Path, _: &Path, _: u32, _: u32) -> Result<String, PaperError> {
        Err(werr("builtin engine does not render PNG from arbitrary CAD files; use `--drawing-backend cadaver` or `Drawing::png()`"))
    }
}

#[must_use]
pub fn resolve_backend(kind: DrawingBackend) -> DrawingBackend {
    use DrawingBackend as B;
    match kind {
        B::Builtin => B::Builtin, B::Cadaver => B::Cadaver,
        B::Auto => match B::from_env() {
            B::Builtin => B::Builtin, B::Cadaver => B::Cadaver,
            B::Auto if CadaverEngine::detect().available() => B::Cadaver, B::Auto => B::Builtin,
        },
    }
}
pub fn select_drawing_engine(kind: DrawingBackend) -> Result<Box<dyn DrawingEngine>, PaperError> {
    match resolve_backend(kind) {
        DrawingBackend::Builtin | DrawingBackend::Auto => Ok(Box::new(BuiltinCadEngine::new())),
        DrawingBackend::Cadaver => {
            let cli = CadaverEngine::detect();
            if !cli.available() { return Err(werr("cadaver binary unavailable (use `--drawing-backend builtin` or install cadaver)")); }
            Ok(Box::new(cli))
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    use super::{BuiltinCadEngine, DrawingBackend, DrawingEngine, DrawingFormat, resolve_backend, select_drawing_engine, werr};
    use crate::cadaver::CadaverEngine;
    use crate::error::PaperError;
    use crate::native_2d::{LineInk, NativeSheet2D};

    static SEQ: AtomicU64 = AtomicU64::new(0);
    struct Scratch(PathBuf);

    impl Scratch {
        fn new() -> Result<Self, PaperError> {
            let dir = std::env::temp_dir().join(format!("arc-eng-{}-{}", std::process::id(), SEQ.fetch_add(1, Ordering::Relaxed)));
            fs::create_dir_all(&dir).map_err(|e| werr(e.to_string()))?;
            Ok(Self(dir))
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) { let _rm = fs::remove_dir_all(&self.0); }
    }

    fn sample_drawing(x0: f64) -> Result<crate::Drawing, PaperError> {
        let mut s = NativeSheet2D::a4_landscape(1.0)?;
        s.add_border(10.0)?.add_rect([40.0, 40.0], [160.0, 120.0], LineInk::Outline)?
            .add_circle([100.0, 80.0], 18.0, LineInk::Outline)?.add_line([x0, 80.0], [125.0, 80.0], LineInk::Center)?
            .add_text([42.0, 24.0], "BRACKET-01", 4.0)?;
        Ok(s.finish())
    }

    #[test]
    fn parse_backend_kinds() -> Result<(), PaperError> {
        if DrawingBackend::parse("acadrust")? != DrawingBackend::Builtin
            || DrawingBackend::parse("rust")? != DrawingBackend::Builtin
            || DrawingBackend::parse("builtin")? != DrawingBackend::Builtin
            || DrawingBackend::parse("cadaver")? != DrawingBackend::Cadaver
            || DrawingBackend::parse("auto")? != DrawingBackend::Auto
            || DrawingBackend::parse("")? != DrawingBackend::Auto
            || DrawingBackend::parse("unknown").is_ok()
        {
            return Err(werr("backend parse mismatch"));
        }
        Ok(())
    }

    #[test]
    fn builtin_native_dwg_roundtrip_and_audit() -> Result<(), PaperError> {
        let dwg = sample_drawing(75.0)?.dwg_with_engine(DrawingFormat::DwgR2018, DrawingBackend::Builtin)?;
        if dwg.get(..6) != Some(b"AC1032".as_slice()) { return Err(werr("expected AC1032 header")); }
        let dir = Scratch::new()?;
        let (dwg_p, dxf_p, moved_p) = (dir.0.join("native.dwg"), dir.0.join("converted.dxf"), dir.0.join("moved.dwg"));
        fs::write(&dwg_p, &dwg).map_err(|e| werr(e.to_string()))?;
        let eng = BuiltinCadEngine::new();
        let audit = eng.audit(&dwg_p)?;
        if !audit.passed || audit.errors != 0 { return Err(werr(format!("audit failed: {audit:?}"))); }
        let parity = eng.parity(&dwg_p)?;
        if parity.version.as_deref() != Some("AC1032") || parity.entity_count.unwrap_or(0) < 4 {
            return Err(werr(format!("unexpected parity: {parity:?}")));
        }
        let _msg = eng.convert(&dwg_p, &dxf_p, DrawingFormat::Dxf)?;
        let diff = eng.diff(&dwg_p, &dxf_p)?;
        if !diff.identical { return Err(werr(format!("DWG<->DXF diff mismatch: {diff:?}"))); }
        fs::write(&moved_p, sample_drawing(76.0)?.dwg_with_engine(DrawingFormat::DwgR2018, DrawingBackend::Builtin)?).map_err(|e| werr(e.to_string()))?;
        if eng.diff(&dwg_p, &moved_p)?.identical { return Err(werr("diff missed moved line coordinate")); }
        Ok(())
    }

    #[test]
    fn switchable_builtin_and_cadaver_cross_compat() -> Result<(), PaperError> {
        let d = sample_drawing(75.0)?;
        let b_eng = select_drawing_engine(DrawingBackend::Builtin)?;
        if b_eng.name() != "builtin" || !b_eng.available() { return Err(werr("builtin unavailable")); }
        let resolved = resolve_backend(DrawingBackend::Auto);
        if select_drawing_engine(DrawingBackend::Auto)?.name() != resolved.as_str() {
            return Err(werr("auto resolution mismatch"));
        }
        if !CadaverEngine::detect().available() { return Ok(()); }
        let c_eng = select_drawing_engine(DrawingBackend::Cadaver)?;
        if c_eng.name() != "cadaver" { return Err(werr("expected cadaver engine")); }
        let dir = Scratch::new()?;
        let dwg_b = d.dwg_with_engine(DrawingFormat::DwgR2018, DrawingBackend::Builtin)?;
        let dwg_c = d.dwg_with_engine(DrawingFormat::DwgR2018, DrawingBackend::Cadaver)?;
        if dwg_b.get(..6) != Some(b"AC1032".as_slice()) || dwg_c.get(..6) != Some(b"AC1032".as_slice()) {
            return Err(werr("both engines must emit AC1032 DWG"));
        }
        let (pb, pc) = (dir.0.join("b.dwg"), dir.0.join("c.dwg"));
        fs::write(&pb, &dwg_b).map_err(|e| werr(e.to_string()))?;
        fs::write(&pc, &dwg_c).map_err(|e| werr(e.to_string()))?;
        let (ca, ba) = (c_eng.audit(&pb)?, b_eng.audit(&pc)?);
        if !ca.passed || !ba.passed { return Err(werr(format!("cross audit failed: c={ca:?} b={ba:?}"))); }
        let (par_b, par_c) = (b_eng.parity(&pb)?, c_eng.parity(&pc)?);
        if par_b.entity_count.unwrap_or(0) == 0 || par_c.entity_count.unwrap_or(0) == 0 {
            return Err(werr(format!("zero entities: b={par_b:?} c={par_c:?}")));
        }
        if d.dxf_with_engine(DrawingBackend::Builtin)?.is_empty() || d.dxf_with_engine(DrawingBackend::Cadaver)?.is_empty() {
            return Err(werr("empty DXF"));
        }
        Ok(())
    }
}
