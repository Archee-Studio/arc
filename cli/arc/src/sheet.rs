use arc_machine::{Draft, Machine};
use arc_paper::{Model, model};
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

pub(crate) fn draft(fs: &dyn Fs, file: &str) -> Result<Draft, DriveError> {
    let read = |path: &str| read_utf8(fs, path).ok();
    Ok(arc_machine::draft(file, &read)?)
}
