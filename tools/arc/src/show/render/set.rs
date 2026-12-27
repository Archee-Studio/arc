use std::path::Path;

use arc_cad::{ERROR, Leaf, Note, Sheet, dwg_set, dxf_set, paged, pdf_set};
use arc_design::{Design, Library};
use arc_solid::Body;
use arc_syntax::Lines as _;

use super::write::models_cached;
use super::{Export, Form, StepMode, complete, encode_many, encoded, keep, laid, source};
use crate::Outcome;
use crate::ask::next;
use crate::folder::find;

type Solved = (Design, Vec<Body>);

struct Leafed {
    name: String,
    design: Design,
    bodies: Vec<Body>,
    sheet: Sheet,
    notes: Vec<Note>,
}

fn solved(
    library: &Library,
    names: &[String],
    params: Option<&str>,
) -> Result<Vec<Solved>, String> {
    let mut wholes: Vec<(&str, Vec<_>, Solved)> = Vec::new();
    let mut out = Vec::with_capacity(names.len());
    for name in names {
        let swaps = match params {
            Some(source) => crate::tune::params::load(library, Some(name), source)?,
            None => Vec::new(),
        };
        let head = name.split_once('.').map_or(name.as_str(), |(head, _)| head);
        let known = |own: &(&str, Vec<_>, Solved)| own.0 == head && own.1 == swaps;
        let at = if let Some(at) = wholes.iter().position(known) {
            at
        } else {
            let whole = find::raw_with(library, Some(head), &swaps)?;
            wholes.push((head, swaps, whole));
            wholes.len() - 1
        };
        let Some((_, swaps, (whole, bodies))) = wholes.get(at) else {
            continue;
        };
        let inner = match name.split_once('.') {
            Some((_, rest)) => {
                let item = super::item(&whole.root, bodies, rest);
                find::inner(whole, rest, item)?
            }
            None => None,
        };
        out.push(if let Some(found) = inner {
            found
        } else {
            let (mut design, bodies) = if name.contains('.') {
                find::raw_with(library, Some(name), swaps)?
            } else {
                (whole.clone(), bodies.clone())
            };
            find::finish(None, None, &mut design, &bodies)?;
            (design, bodies)
        });
    }
    Ok(out)
}

fn leafed(file: &str, names: &[String], params: Option<&str>) -> Result<Vec<Leafed>, String> {
    let library = find::library(file)?;
    let mut found = solved(&library, names, params)?;
    let count = found.len();
    for (at, (design, _)) in found.iter_mut().enumerate() {
        paged(design, at + 1, count);
    }
    let named: Vec<(&String, &Solved)> = names.iter().zip(&found).collect();
    let sheets = crate::pool::try_map_lpt(
        &named,
        |(_, (_, bodies))| bodies.len(),
        |(_, (design, bodies))| laid((design, bodies), source::named(file, design)),
    )?;
    let all = names.iter().zip(found).zip(sheets);
    Ok(all
        .map(|((name, (design, bodies)), (sheet, notes))| Leafed {
            name: name.clone(),
            design,
            bodies,
            sheet,
            notes,
        })
        .collect())
}

const fn gathers(form: Form) -> bool {
    matches!(form, Form::Dxf | Form::Dwg | Form::Pdf)
}

fn together(leaves: &[Leafed], form: Form) -> Result<Vec<u8>, String> {
    let sheets: Vec<Leaf<'_>> = leaves
        .iter()
        .map(|leaf| Leaf {
            name: &leaf.name,
            sheet: &leaf.sheet,
        })
        .collect();
    match form {
        Form::Dxf => dxf_set(&sheets),
        Form::Dwg => dwg_set(&sheets),
        _ => pdf_set(&leaves.iter().map(|leaf| &leaf.sheet).collect::<Vec<_>>()),
    }
}

fn stem(file: &str, out: Option<&str>) -> String {
    let usual = file.trim_end_matches(".arcl");
    match out {
        None => format!("{usual}.set"),
        Some(out) if out.ends_with('/') || Path::new(out).is_dir() => {
            let name = Path::new(usual).file_name().unwrap_or_default();
            let name = format!("{}.set", name.to_string_lossy());
            Path::new(out).join(name).to_string_lossy().into_owned()
        }
        Some(out) => {
            let known = Path::new(out).extension().is_some_and(|end| {
                let end = end.to_string_lossy();
                <Form as clap::ValueEnum>::from_str(&end, true).is_ok()
            });
            if known {
                Path::new(out)
                    .with_extension("")
                    .to_string_lossy()
                    .into_owned()
            } else {
                out.to_owned()
            }
        }
    }
}

fn written(text: &mut String, out: &str, bytes: &[u8], about: &str) -> Result<(), String> {
    keep(out, bytes).map_err(|err| format!("{out} cannot be written: {err}\n"))?;
    text.line(format_args!("{out}  {about}"));
    Ok(())
}

fn noted(text: &mut String, name: &str, note: &str) {
    if let Some(fault) = note.strip_prefix(ERROR) {
        text.line(format_args!("{ERROR}{name}: {fault}"));
    } else {
        text.line(format_args!("note: {name}: {note}"));
    }
}

pub(crate) fn set(
    file: &str,
    export: Export<'_>,
    names: &[String],
    params: Option<&str>,
    out: Option<&str>,
) -> Outcome {
    if Path::new(file).is_dir() {
        return Err("--part needs one .arcl file, not a folder\n".to_owned());
    }
    let leaves = leafed(file, names, params)?;
    let stem = stem(file, out);
    let size = |leaf: &Leafed| format!("{} at scale {}", leaf.sheet.name, leaf.sheet.scale);
    let mut text = String::new();
    let whole: Vec<Form> = export
        .forms
        .iter()
        .copied()
        .filter(|form| gathers(*form))
        .collect();
    let rest = export.forms.iter().copied().filter(|form| !gathers(*form));
    let (solid, flat): (Vec<Form>, Vec<Form>) = rest.partition(|form| form.solid());
    let files = encode_many(&whole, |form| together(&leaves, form))?;
    let list: Vec<String> = leaves
        .iter()
        .map(|leaf| format!("{} ({})", leaf.name, size(leaf)))
        .collect();
    let about = format!("{} sheets: {}", leaves.len(), list.join(", "));
    for (form, bytes) in whole.iter().zip(&files) {
        written(
            &mut text,
            &format!("{stem}.{}", form.ending()),
            bytes,
            &about,
        )?;
    }
    let mode = if export.pmi {
        StepMode::Ap242Pmi
    } else {
        StepMode::Plain
    };
    for leaf in &leaves {
        let at = |form: Form| format!("{stem}.{}.{}", leaf.name, form.ending());
        let drawn = encode_many(&flat, |form| encoded(&leaf.sheet, form))?;
        for (form, bytes) in flat.iter().zip(&drawn) {
            written(&mut text, &at(*form), bytes, &size(leaf))?;
        }
        if !whole.is_empty() || !flat.is_empty() {
            for note in &leaf.notes {
                noted(&mut text, &leaf.name, &note.0);
            }
        }
        if !solid.is_empty() {
            let (made, notes) = models_cached(&leaf.design, &leaf.bodies, &solid, mode)?;
            for (form, bytes) in solid.iter().zip(&made) {
                written(&mut text, &at(*form), bytes, "in mm")?;
            }
            for note in &notes {
                noted(&mut text, &leaf.name, note);
            }
        }
    }
    let failed = |leaf: &Leafed| {
        leaf.design
            .checks
            .iter()
            .filter(|check| !check.pass)
            .count()
    };
    let failed = leaves.iter().map(failed).max().unwrap_or_default();
    if failed > 0 {
        text.line(format_args!(
            "warning: {failed} checks in this design fail; run `arc verify {file}`"
        ));
    }
    let lost = |leaf: &Leafed| leaf.notes.iter().any(Note::lost_a_size);
    if leaves.iter().any(lost) && next::can_change(file) {
        text.line(format_args!("{}", next::SIZES));
    }
    let ok = complete(&text);
    Ok((text, ok))
}

#[cfg(test)]
#[path = "set.test.rs"]
mod tests;
