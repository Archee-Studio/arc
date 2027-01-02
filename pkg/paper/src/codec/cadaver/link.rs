use std::collections::HashSet;
use std::fs;
use std::path::Path;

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

fn load(path: &Path) -> Result<Drawing, PaperError> {
    open(&read(path)?).map_err(error)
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
    open(bytes)
        .and_then(|d| d.save(format.engine))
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

pub(super) fn parity(path: &Path) -> Result<DrawingParity, PaperError> {
    let summary = load(path)?.summary().map_err(error)?;
    Ok(DrawingParity {
        raw_json: serde_json::to_string(&summary).map_err(error)?,
        version: Some(summary.version),
        entity_count: Some(summary.entity_count),
        layer_count: Some(summary.layer_count),
    })
}

pub(super) fn audit(path: &Path) -> Result<DrawingAudit, PaperError> {
    let report = load(path)?.audit(false).map_err(error)?;
    Ok(DrawingAudit {
        raw_output: serde_json::to_string(&report).map_err(error)?,
        errors: report.errors,
        warnings: report.warnings,
        passed: report.clean,
    })
}

pub(super) fn diff(a: &Path, b: &Path) -> Result<DrawingDiff, PaperError> {
    let report = load(a)?.diff(&load(b)?, 1e-6).map_err(error)?;
    Ok(DrawingDiff {
        raw_output: serde_json::to_string(&report).map_err(error)?,
        identical: report.added == 0 && report.removed == 0 && report.modified == 0,
    })
}

pub(super) fn query(
    path: &Path,
    low: [f64; 2],
    high: [f64; 2],
    kind: Option<&str>,
    layer: Option<&str>,
) -> Result<String, PaperError> {
    let [x, y] = low;
    let [u, v] = high;
    let drawing = load(path)?;
    let hits = drawing.query([x, y, -1e9], [u, v, 1e9]).map_err(error)?;
    let count = if kind.is_none() && layer.is_none() {
        hits.len()
    } else {
        let window = hits.into_iter().collect::<HashSet<_>>();
        let mut offset = 0;
        let mut count = 0;
        loop {
            let page = drawing.entities(kind, layer, offset, 1024).map_err(error)?;
            for row in page.entities {
                let text = row
                    .get("handle")
                    .and_then(serde_json::Value::as_str)
                    .ok_or_else(|| werr("missing drawing handle"))?;
                let handle = u64::from_str_radix(text, 16).map_err(error)?;
                count += usize::from(window.contains(&handle));
            }
            offset += page.returned;
            if page.returned == 0 || offset >= page.total_matched {
                break;
            }
        }
        count
    };
    Ok(json!({"hits": count}).to_string())
}

pub(super) fn render(
    input: &Path,
    output: &Path,
    width: u32,
    height: u32,
) -> Result<String, PaperError> {
    let png = load(input)?
        .png(width, height, 0x181A_1FFF)
        .map_err(error)?;
    write(output, &png, "png")
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::super::{CadCodec, CadaverCodec, PaperError, Release, TempDir};
    use crate::codec::{AcadrustCodec, read_provenance_bytes, werr};
    use crate::ink::flat::{Ink, P2, Path2, Stroke};
    use crate::ink::paper::{Drawing, Item, Sheet};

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
        let dxf = AcadrustCodec::new().encode(&sheet, Release::DXF)?;
        let owner = read_provenance_bytes(&dxf)?;
        let span = arc_compiler::check::SpanRecord {
            file: "pump.arcl".to_owned(),
            symbol: "flange".to_owned(),
            span: arc_compiler::syntax::Span::new(20, 80),
        };
        if owner.sources(std::slice::from_ref(&span)).len() != 2
            || !owner.sources(&[span.clone(), span]).is_empty()
        {
            return Err(werr("expected two handles and no ambiguous matches"));
        }
        let bytes = codec.transcode_bytes(&dxf, Release::DWG)?;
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
