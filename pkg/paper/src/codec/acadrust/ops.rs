use std::fs;
use std::io::Cursor;
use std::path::Path;

use acadrust::{CadDocument, DwgReader, DwgWriter, DxfReader, DxfVersion, DxfWriter};

use crate::codec::acadrust::sig;
use crate::codec::{DrawingAudit, DrawingDiff, DrawingFormat, DrawingParity, werr};
use crate::error::PaperError;

pub(super) fn read_doc(path: &Path) -> Result<CadDocument, PaperError> {
    let bytes = fs::read(path).map_err(|e| werr(format!("read `{}`: {e}", path.display())))?;
    read_doc_bytes(&bytes)
}

pub(crate) fn read_doc_bytes(bytes: &[u8]) -> Result<CadDocument, PaperError> {
    if bytes.get(..4) == Some(b"AC10".as_slice()) {
        DwgReader::from_stream(Cursor::new(bytes.to_vec()))
            .read()
            .map_err(|e| werr(format!("builtin DWG read: {e}")))
    } else {
        DxfReader::from_reader(Cursor::new(bytes.to_vec()))
            .map_err(|e| werr(format!("builtin DXF init: {e}")))?
            .read()
            .map_err(|e| werr(format!("builtin DXF read: {e}")))
    }
}

pub(super) fn write_doc_bytes(
    doc: &mut CadDocument,
    format: DrawingFormat,
) -> Result<Vec<u8>, PaperError> {
    doc.version = format.acadrust_version().ok_or_else(|| {
        werr(format!(
            "builtin unsupported `{}`; use `--drawing-backend cadaver`",
            format.cadaver_format()
        ))
    })?;
    let res = match format {
        DrawingFormat::DwgR2000
        | DrawingFormat::DwgR2004
        | DrawingFormat::DwgR2007
        | DrawingFormat::DwgR2010
        | DrawingFormat::DwgR2013
        | DrawingFormat::DwgR2018 => DwgWriter::write_to_vec(doc).map_err(|e| format!("DWG write: {e}")),
        DrawingFormat::Dxf => DxfWriter::new(doc)
            .write_to_vec()
            .map_err(|e| format!("DXF write: {e}")),
        DrawingFormat::DxfBinary => DxfWriter::new_binary(doc)
            .write_to_vec()
            .map_err(|e| format!("binary DXF write: {e}")),
        DrawingFormat::DxfR12 => DxfWriter::new(doc)
            .with_version(DxfVersion::AC1009)
            .write_to_vec()
            .map_err(|e| format!("DXF R12 write: {e}")),
        DrawingFormat::Glb => Err("GLB export unsupported; use `--drawing-backend cadaver`".to_owned()),
    };
    res.map_err(|e| werr(format!("builtin {e}")))
}

fn to_u64(n: usize) -> u64 {
    u64::try_from(n).unwrap_or(u64::MAX)
}

pub(super) fn parity(drawing: &Path) -> Result<DrawingParity, PaperError> {
    let doc = read_doc(drawing)?;
    let version = doc.version.as_str().to_owned();
    let entities = to_u64(doc.entity_count());
    let layers = to_u64(doc.layers.len());
    Ok(DrawingParity {
        raw_json: format!(
            "{{\"engine\":\"builtin\",\"version\":\"{version}\",\"entity_count\":{entities},\"layer_count\":{layers}}}"
        ),
        version: Some(version),
        entity_count: Some(entities),
        layer_count: Some(layers),
    })
}

pub(super) fn audit(drawing: &Path) -> Result<DrawingAudit, PaperError> {
    let doc = read_doc(drawing)?;
    let rep = doc.audit();
    let errors = to_u64(rep.error_count());
    let warnings = to_u64(rep.warning_count());
    let passed = errors == 0;
    Ok(DrawingAudit {
        raw_output: format!(
            "{{\"engine\":\"builtin\",\"checked_entities\":{},\"errors\":{errors},\"warnings\":{warnings},\"clean\":{passed}}}",
            rep.scanned_entities
        ),
        errors,
        warnings,
        passed,
    })
}

pub(super) fn diff(a: &Path, b: &Path) -> Result<DrawingDiff, PaperError> {
    let da = read_doc(a)?;
    let db = read_doc(b)?;
    let identical = da.version == db.version
        && sig::entity_signatures(&da) == sig::entity_signatures(&db)
        && sig::layer_names(&da) == sig::layer_names(&db);
    let added = db.entity_count().saturating_sub(da.entity_count());
    let removed = da.entity_count().saturating_sub(db.entity_count());
    let modified = usize::from(!identical && added == 0 && removed == 0);
    Ok(DrawingDiff {
        raw_output: format!(
            "{{\"engine\":\"builtin\",\"identical\":{identical},\"added\":{added},\"removed\":{removed},\"modified\":{modified}}}"
        ),
        identical,
    })
}
