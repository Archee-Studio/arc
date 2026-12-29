use arc_cad::mcad::{NamedSkin, write_solids};
use arc_machine::Machine;
use arc_paper::{Drawing, DrawingBackend, Model, Release, model};
use arc_sys::fs::Fs;

use crate::error::DriveError;
use crate::files::read_utf8;

pub(crate) fn load(fs: &dyn Fs, file: &str) -> Result<Model, DriveError> {
    let read = |path: &str| read_utf8(fs, path).ok();
    Ok(model(file, &read)?)
}

pub(crate) fn machine(fs: &dyn Fs, file: &str) -> Result<Machine, DriveError> {
    let read = |path: &str| read_utf8(fs, path).ok();
    Ok(arc_machine::machine(file, &read, None)?)
}

pub(crate) struct Solids {
    machine: Machine,
    skins: Vec<NamedSkin>,
}

impl Solids {
    pub(crate) fn load(fs: &dyn Fs, file: &str) -> Result<Self, DriveError> {
        let machine = machine(fs, file)?;
        let skins = machine.skins()?;
        Ok(Self { machine, skins })
    }

    pub(crate) fn write(&self, name: &str, kind: &str) -> Result<Vec<u8>, DriveError> {
        let material = |path: &str| self.machine.design.root.stated(path, "material");
        Ok(write_solids(kind, name, &self.skins, &material)?)
    }
}

pub(crate) fn parse_backend(raw: Option<&str>) -> Result<DrawingBackend, DriveError> {
    match raw {
        Some(v) => DrawingBackend::parse(v).map_err(|err| DriveError::Usage(err.to_string())),
        None => Ok(DrawingBackend::Auto),
    }
}

pub(crate) fn release(kind: &str) -> Option<Release> {
    let kind = kind.to_ascii_lowercase();
    let (ending, setting) = kind.split_once('-').map_or((kind.as_str(), None), |(a, b)| (a, Some(b)));
    Release::of(ending, setting)
}

pub(crate) fn sheet_extension(kind: &str) -> &str {
    release(kind).map_or(kind, |release| release.ending)
}

pub(crate) fn encode_with_engine(
    drawing: &Drawing,
    kind: &str,
    backend: DrawingBackend,
) -> Result<Vec<u8>, DriveError> {
    if let Some(release) = release(kind) {
        return Ok(drawing.cad(release, backend)?);
    }
    Ok(match kind {
        "pdf" => drawing.pdf_with(&[])?,
        "png" => drawing.png()?,
        _ => drawing.svg().into_bytes(),
    })
}
