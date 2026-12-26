use std::path::Path;

use arc_syntax::Lines as _;

use super::agent;
use super::raw;
use super::sheet::{Form, Sheet};
use crate::Outcome;
use crate::change::apply;
use crate::change::text::tell;
use crate::show::render;

pub(in crate::change) fn open(file: &str) -> Result<Sheet, String> {
    let sheet = Sheet::open(file).map_err(|err| format!("{err}\n"))?;
    if sheet.unread() > 0 {
        return Err(format!(
            "{file}: {} could not be read, so writing the drawing would lose them\n    fix: save it again in a CAD program, as DWG 2018 or DXF 2018\n",
            tell::many(sheet.unread(), "record")
        ));
    }
    Ok(sheet)
}

pub(in crate::change) fn saved(
    sheet: &Sheet,
    file: &str,
    to: Form,
    said: &mut String,
) -> Result<Vec<u8>, String> {
    let saved = sheet.save(to).map_err(|err| format!("{file}: {err}\n"))?;
    let (grave, mild): (Vec<_>, Vec<_>) = saved.drifts.into_iter().partition(raw::Drift::grave);
    if !grave.is_empty() {
        let mut text = format!(
            "{file}: {} would come back different, so nothing was written\n",
            tell::many(grave.len(), "record")
        );
        for line in tell::grouped(&grave) {
            text.line(format_args!("    {line}"));
        }
        let fix = if to == sheet.form() {
            "save the drawing as DXF in a CAD program and change that; a DXF keeps every other byte"
        } else {
            "write the same kind of file as the drawing is; a DXF keeps every other byte"
        };
        text.line(format_args!("    fix: {fix}"));
        return Err(text);
    }
    said.line(format_args!(
        "; the other {} stay as they are",
        tell::many(saved.kept, "entity")
    ));
    for line in tell::grouped(&mild) {
        said.line(format_args!(
            "note: nothing drawn changes, but the file loses a little: {line}"
        ));
    }
    Ok(saved.bytes)
}

pub(crate) fn check(file: &str, edits: &[String]) -> Outcome {
    if edits.is_empty() {
        return Err(format!(
            "{file} is a drawing; give the .arql file that holds its changes\n    fix: arc verify {file} edit.arql\n"
        ));
    }
    if edits.iter().any(|path| agent::listed(path)) {
        return agent::check(file, edits);
    }
    let mut sheet = open(file)?;
    let mut said = apply(file, &mut sheet, edits)?;
    saved(&sheet, file, sheet.form(), &mut said)?;
    said.line(format_args!("nothing was written"));
    Ok((said, true))
}

pub(crate) fn write(file: &str, edits: &[String], out: Option<&str>) -> Outcome {
    let Some(out) = out else {
        return Err("say where the changed drawing goes, with -o\n".to_owned());
    };
    let Some(to) = Form::of(out) else {
        return Err(format!("{out} must end in .dxf or .dwg\n"));
    };
    let same = |path: &str| Path::new(path).canonicalize().ok();
    if same(out).is_some_and(|out| same(file) == Some(out)) {
        return Err(format!(
            "{out} is the drawing itself; write to a new file\n"
        ));
    }
    let (mut said, bytes) = if edits.iter().any(|path| agent::listed(path)) {
        agent::write(file, edits, to)?
    } else {
        let mut sheet = open(file)?;
        let mut said = apply(file, &mut sheet, edits)?;
        let bytes = saved(&sheet, file, to, &mut said)?;
        (said, bytes)
    };
    render::keep(out, &bytes).map_err(|err| format!("{out} cannot be written: {err}\n"))?;
    said.line(format_args!("{out}"));
    Ok((said, true))
}
