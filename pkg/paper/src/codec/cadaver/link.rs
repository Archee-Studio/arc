use super::Sheet;
use super::read::is_ascii_dxf;
use crate::codec::SheetProvenance;
use crate::codec::provenance::read_dxf_provenance;
use arc_compiler::check::SpanRecord;
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::Path;

pub use cadaver_rs::Draft;
use cadaver_rs::{Drawing, open};
use serde_json::json;

use super::{DrawingAudit, DrawingDiff, DrawingParity, PaperError, Release};
use crate::codec::werr;

fn error(e: impl std::fmt::Display) -> PaperError {
    werr(format!("cadaver: {e}"))
}

fn read(path: &Path) -> Result<Vec<u8>, PaperError> {
    fs::read(path).map_err(|e| super::io_err(&path.display().to_string(), e))
}

pub(super) fn load(path: &Path) -> Result<Session, PaperError> {
    Session::open(&read(path)?)
}

fn write(path: &Path, bytes: &[u8], format: &str) -> Result<String, PaperError> {
    fs::write(path, bytes).map_err(|e| super::io_err(&path.display().to_string(), e))?;
    Ok(json!({"out_path": path, "bytes": bytes.len(), "format": format}).to_string())
}

pub(super) fn version() -> Result<String, PaperError> {
    cadaver_rs::version()
        .map(|v| format!("cadaver {v}"))
        .map_err(error)
}

pub(super) fn save(bytes: &[u8], format: Release) -> Result<Vec<u8>, PaperError> {
    Session::open(bytes)?.save(format)
}

pub(super) fn to_ascii_dxf(bytes: &[u8]) -> Result<Vec<u8>, PaperError> {
    if is_ascii_dxf(bytes) {
        return Ok(bytes.to_vec());
    }
    open(bytes)
        .map_err(error)?
        .save(Release::DXF.engine)
        .map_err(error)
}

pub(super) fn convert(input: &Path, output: &Path, format: Release) -> Result<String, PaperError> {
    write(output, &save(&read(input)?, format)?, format.engine)
}

pub(super) fn recover(
    input: &Path,
    output: &Path,
    format: Option<Release>,
) -> Result<String, PaperError> {
    let (drawing, report) = cadaver_rs::recover(&read(input)?).map_err(error)?;
    let dwg = output
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("dwg"));
    let target = format.unwrap_or(if dwg { Release::DWG } else { Release::DXF });
    write(
        output,
        &drawing.save(target.engine).map_err(error)?,
        target.engine,
    )?;
    Ok(report.to_string())
}

pub struct Session {
    drawing: Drawing,
    owner: Option<SheetProvenance>,
    filter: Option<Filter>,
}

impl std::fmt::Debug for Session {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Session")
            .field("entities", &self.drawing.entity_count())
            .finish_non_exhaustive()
    }
}

struct Filter {
    kind: Option<String>,
    layer: Option<String>,
    handles: HashSet<u64>,
}

impl Session {
    fn new(drawing: Drawing) -> Self {
        Self {
            drawing,
            owner: None,
            filter: None,
        }
    }

    pub fn open(bytes: &[u8]) -> Result<Self, PaperError> {
        open(bytes).map(Self::new).map_err(error)
    }

    pub fn draft(draft: Draft) -> Result<Self, PaperError> {
        draft.finish().map(Self::new).map_err(error)
    }

    pub fn sheet(sheet: &Sheet) -> Result<Self, PaperError> {
        Self::open(&super::dxf::dxf(sheet).map_err(PaperError::Write)?)
    }

    pub fn sources<'a>(
        &mut self,
        spans: &'a [SpanRecord],
    ) -> Result<BTreeMap<u64, &'a SpanRecord>, PaperError> {
        if let Some(owner) = &self.owner {
            return Ok(owner.sources(spans));
        }
        let dxf = self.drawing.save(Release::DXF.engine).map_err(error)?;
        let (owner, _) = read_dxf_provenance(&dxf)?;
        Ok(self.owner.insert(owner).sources(spans))
    }

    pub fn save(&self, format: Release) -> Result<Vec<u8>, PaperError> {
        self.drawing.save(format.engine).map_err(error)
    }

    pub fn png(&self, width: u32, height: u32) -> Result<Vec<u8>, PaperError> {
        self.drawing.png(width, height, 0x181A_1FFF).map_err(error)
    }

    pub fn parity(&self) -> Result<DrawingParity, PaperError> {
        let summary = self.drawing.summary().map_err(error)?;
        Ok(DrawingParity {
            raw_json: serde_json::to_string(&summary).map_err(error)?,
            version: Some(summary.version),
            entity_count: Some(summary.entity_count),
            layer_count: Some(summary.layer_count),
        })
    }

    pub fn audit(&self) -> Result<DrawingAudit, PaperError> {
        let report = self.drawing.audit(false).map_err(error)?;
        Ok(DrawingAudit {
            raw_output: serde_json::to_string(&report).map_err(error)?,
            errors: report.errors,
            warnings: report.warnings,
            passed: report.clean,
        })
    }

    pub fn diff(&self, other: &Self) -> Result<DrawingDiff, PaperError> {
        let report = self.drawing.diff(&other.drawing, 1e-6).map_err(error)?;
        Ok(DrawingDiff {
            raw_output: serde_json::to_string(&report).map_err(error)?,
            identical: report.added == 0 && report.removed == 0 && report.modified == 0,
        })
    }

    pub fn query(
        &mut self,
        low: [f64; 2],
        high: [f64; 2],
        kind: Option<&str>,
        layer: Option<&str>,
    ) -> Result<Vec<u64>, PaperError> {
        let [x, y] = low;
        let [u, v] = high;
        if ![x, y, u, v].iter().all(|n| n.is_finite()) || u < x || v < y {
            return Err(werr("invalid query window"));
        }
        let drawing = &self.drawing;
        let hits = drawing.query([x, y, -1e9], [u, v, 1e9]).map_err(error)?;
        if kind.is_none() && layer.is_none() {
            return Ok(hits);
        }
        if self
            .filter
            .as_ref()
            .is_none_or(|f| f.kind.as_deref() != kind || f.layer.as_deref() != layer)
        {
            let mut offset = 0;
            let mut handles = HashSet::new();
            loop {
                let page = drawing.entities(kind, layer, offset, 1024).map_err(error)?;
                for row in page.entities {
                    let text = row
                        .get("handle")
                        .and_then(serde_json::Value::as_str)
                        .ok_or_else(|| werr("missing drawing handle"))?;
                    let handle = u64::from_str_radix(text, 16).map_err(error)?;
                    handles.insert(handle);
                }
                offset += page.returned;
                if page.returned == 0 || offset >= page.total_matched {
                    break;
                }
            }
            self.filter = Some(Filter {
                kind: kind.map(str::to_owned),
                layer: layer.map(str::to_owned),
                handles,
            });
        }
        let filter = self
            .filter
            .as_ref()
            .ok_or_else(|| werr("missing query filter"))?;
        Ok(hits
            .into_iter()
            .filter(|h| filter.handles.contains(h))
            .collect())
    }
}

pub(super) fn render(
    input: &Path,
    output: &Path,
    width: u32,
    height: u32,
) -> Result<String, PaperError> {
    let png = load(input)?.png(width, height)?;
    write(output, &png, "png")
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::super::{CadCodec, CadaverCodec, PaperError, Release, TempDir};
    use crate::codec::{dxf, read_provenance_bytes, werr};
    use crate::ink::flat::{Ink, P2, Path2, Stroke};
    use crate::ink::paper::{Drawing, Item, Sheet};

    #[test]
    fn bore() -> Result<(), PaperError> {
        let mut draft = super::Draft::new();
        let handle = draft.circle([0.; 3], 10.).map_err(super::error)?;
        draft.line([0.; 3], [40., 0., 0.]).map_err(super::error)?;
        let mut session = super::Session::draft(draft)?;
        if session.query([-12.; 2], [12.; 2], Some("CIRCLE"), None)? != [handle] {
            return Err(werr("lost bore handle"));
        }
        for format in [Release::DWG, Release::DXF] {
            let saved = super::Session::open(&session.save(format)?)?;
            if !saved.audit()?.passed || saved.parity()?.entity_count != Some(2) {
                return Err(werr("incomplete bore drawing"));
            }
        }
        Ok(())
    }

    #[test]
    fn flange() -> Result<(), PaperError> {
        let codec = CadaverCodec::linked();
        let mut sheet = Sheet::blank(1.0);
        let mut paths = Vec::new();
        for y in [20.0, 48.0] {
            let path = Path2::Line(P2::new(20.0, y), P2::new(140.0, y));
            sheet.items.push(Item::Stroke(Stroke {
                ink: Ink::Outline,
                path: path.clone(),
            }));
            paths.push(path);
        }
        sheet.parts.push(Drawing {
            part: "pump.flange".to_owned(),
            paths,
            axes: Vec::new(),
            faces: Vec::new(),
            layer: None,
            cast: false,
        });
        let dxf = dxf::dxf(&sheet).map_err(PaperError::Write)?;
        let owner = read_provenance_bytes(&dxf)?;
        let span = arc_compiler::check::SpanRecord {
            file: "pump.arcl".to_owned(),
            symbol: "flange".to_owned(),
            span: arc_compiler::syntax::Span::new(20, 80),
        };
        if owner.sources(std::slice::from_ref(&span)).len() != 2
            || !owner.sources(&[span.clone(), span.clone()]).is_empty()
        {
            return Err(werr("expected two handles and no ambiguous matches"));
        }
        let mut session = super::Session::sheet(&sheet)?;
        let handles = session.sources(std::slice::from_ref(&span))?;
        for kind in ["LINE", "LINE", "ARC", "LINE"] {
            let hits = session.query([0., 0.], [150., 70.], Some(kind), None)?;
            if hits.len() != if kind == "LINE" { 2 } else { 0 }
                || hits.iter().any(|h| !handles.contains_key(h))
            {
                return Err(werr("stale filter or missing source"));
            }
        }
        if session.query([1., 0.], [0., 2.], None, None).is_ok() {
            return Err(werr("accepted inverted window"));
        }
        let bytes = session.save(Release::DWG)?;
        if !session.diff(&super::Session::open(&dxf)?)?.identical || !session.audit()?.passed {
            return Err(werr("save changed sheet"));
        }
        let copy = read_provenance_bytes(&bytes)?;
        if copy.units != owner.units
            || copy.layers != owner.layers
            || copy.parts != owner.parts
            || codec.decode(&bytes)?.items.is_empty()
        {
            return Err(werr("flange lost geometry or provenance"));
        }
        let dir = TempDir::create()?;
        let input = dir.path().join("pump.dwg");
        let png = dir.path().join("pump.png");
        let recovered = dir.path().join("copy.dwg");
        fs::write(&input, &bytes).map_err(|e| werr(e.to_string()))?;
        if codec.query_window(&input, 0., 0., 150., 70., Some("LINE"), None)? != r#"{"hits":2}"#
            || !codec.audit(&input)?.passed
            || !codec.diff(&input, &input)?.identical
        {
            return Err(werr("flange failed query, audit or diff"));
        }
        codec.render_png(&input, &png, 320, 180)?;
        if !fs::metadata(&png).is_ok_and(|m| m.len() > 8) {
            return Err(werr("empty flange preview"));
        }
        codec.recover(&input, &recovered, None)?;
        if codec.parity(&input)?.entity_count != codec.parity(&recovered)?.entity_count {
            return Err(werr("flange recovery changed the entity count"));
        }
        Ok(())
    }
}
