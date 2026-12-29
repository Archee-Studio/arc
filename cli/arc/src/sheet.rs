use arc_cad::mcad::{emit_step_solids, encode_stl_solids};
use arc_paper::{Drawing, DrawingBackend, DrawingFormat, Model, model};
use arc_sys::fs::Fs;

use crate::error::DriveError;
use crate::files::read_utf8;

pub(crate) fn load(fs: &dyn Fs, file: &str) -> Result<Model, DriveError> {
    let read = |path: &str| read_utf8(fs, path).ok();
    Ok(model(file, &read)?)
}

pub(crate) fn solid(model: &Model, name: &str, kind: &str) -> Result<Vec<u8>, DriveError> {
    Ok(match kind {
        "step" => emit_step_solids(name, &model.skins()?)?,
        "stl" => encode_stl_solids(name, &model.skins()?)?,
        "glb" => arc_playground::encode_model_glb(model)
            .map_err(|err| DriveError::Io(err.to_string()))?,
        other => {
            return Err(DriveError::Usage(format!(
                "`--emit {other}` is not made from a drawn design yet; use step, stl or glb"
            )));
        }
    })
}

pub(crate) fn parse_backend(raw: Option<&str>) -> Result<DrawingBackend, DriveError> {
    match raw {
        Some(v) => DrawingBackend::parse(v).map_err(|err| DriveError::Usage(err.to_string())),
        None => Ok(DrawingBackend::Auto),
    }
}

pub(crate) fn sheet_extension(kind: &str) -> &str {
    match DrawingFormat::parse_emit_target(kind) {
        Some(fmt) => fmt.extension(),
        None => kind,
    }
}

pub(crate) fn encode_with_engine(
    drawing: &Drawing,
    kind: &str,
    backend: DrawingBackend,
) -> Result<Vec<u8>, DriveError> {
    if kind == "dxf" {
        return Ok(drawing.dxf_with_engine(backend)?);
    }
    if let Some(fmt) = DrawingFormat::parse_emit_target(kind) {
        return Ok(drawing.dwg_with_engine(fmt, backend)?);
    }
    Ok(match kind {
        "pdf" => drawing.pdf()?,
        "png" => drawing.png()?,
        _ => drawing.svg().into_bytes(),
    })
}
