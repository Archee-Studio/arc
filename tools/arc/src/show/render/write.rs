use std::path::Path;

use arc_cad::Note;
use arc_design::{Design, Library};
use arc_solid::Body;
use arc_syntax::Lines as _;

use super::Dossier;
use super::Form;
use super::Made;
use super::StepMode;
use super::dossier;
use super::encoded;
use super::keep;
use super::laid;
use super::model;
use super::source;
use crate::ask::next;
use crate::folder::cache::render as render_cache;
use crate::folder::find;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Export<'k> {
    pub(crate) forms: &'k [Form],
    pub(crate) dossiers: &'k [Dossier],
    pub(crate) pmi: bool,
}

impl Export<'_> {
    pub(super) const fn reports(self) -> Self {
        Self {
            forms: &[],
            dossiers: self.dossiers,
            pmi: false,
        }
    }

    const fn many(self) -> bool {
        self.forms.len() + self.dossiers.len() > 1
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Writes<'k> {
    pub(crate) export: Export<'k>,
    pub(crate) out: Option<&'k str>,
}

pub(crate) fn along(
    file: &str,
    part: Option<&str>,
    params: Option<&str>,
    library: &Library,
    (design, bodies): (&Design, &[Body]),
    writes: Writes<'_>,
) -> Result<String, String> {
    let out = writes.out.map(str::to_owned);
    let swaps = match params {
        Some(source) => crate::tune::params::load(library, part, source)?,
        None => Vec::new(),
    };
    let text = if let Some((design, bodies)) = find::dotted(library, part, &swaps)? {
        let solved = Solved {
            design: &design,
            bodies: &bodies,
            report: &design,
        };
        write(file, writes.export, solved, part, out)?
    } else {
        let mut drawn = design.clone();
        find::finish(None, None, &mut drawn, bodies)?;
        let solved = Solved {
            design: &drawn,
            bodies,
            report: &drawn,
        };
        write(file, writes.export, solved, part, out)?
    };
    let told = text
        .lines()
        .filter(|line| !(line.starts_with("warning: ") && line.contains("run `arc verify")));
    let mut kept = String::new();
    for line in told {
        kept.line(format_args!("{line}"));
    }
    Ok(kept)
}

pub(crate) fn asked(to: &[Form], dossier: Option<Dossier>) -> (Vec<Form>, Vec<Dossier>) {
    let mut forms: Vec<Form> = Vec::new();
    let mut dossiers: Vec<Dossier> = Vec::new();
    for form in to {
        if *form == Form::Typ {
            dossiers.push(Dossier::Typ);
        } else if !forms.contains(form) {
            forms.push(*form);
        }
    }
    if let Some(dossier) = dossier {
        dossiers.push(dossier);
    }
    dossiers.dedup();
    if forms.is_empty() && dossiers.is_empty() {
        forms.push(Form::Dxf);
    }
    (forms, dossiers)
}

#[derive(Clone, Copy)]
pub(super) struct Solved<'d> {
    pub(super) design: &'d Design,
    pub(super) bodies: &'d [Body],
    pub(super) report: &'d Design,
}

pub(crate) fn ended(given: &str, kind: &str) -> String {
    if Path::new(given).extension().is_some() || given.ends_with('/') {
        given.to_owned()
    } else {
        format!("{given}.{kind}")
    }
}

pub(super) fn beside(given: &str, kind: &str, usual: &str) -> String {
    let path = Path::new(given);
    if path.is_dir() || given.ends_with('/') {
        let name = Path::new(usual).file_name().unwrap_or_default();
        return arc_syntax::slashed(&path.join(name).to_string_lossy()).into_owned();
    }
    if path
        .extension()
        .is_some_and(|end| end.eq_ignore_ascii_case(kind))
    {
        return given.to_owned();
    }
    arc_syntax::slashed(&path.with_extension(kind).to_string_lossy()).into_owned()
}

fn spot(file: &str, part: Option<&str>, kind: &str, out: Option<&str>) -> String {
    let stem = file.trim_end_matches(".arcl");
    let usual = part.map_or_else(
        || format!("{stem}.{kind}"),
        |part| format!("{stem}.{part}.{kind}"),
    );
    match out {
        None => usual,
        Some(out) if Path::new(out).is_dir() || out.ends_with('/') => beside(out, kind, &usual),
        Some(out) => ended(out, kind),
    }
}

fn spots(
    file: &str,
    part: Option<&str>,
    export: Export<'_>,
    out: Option<&str>,
) -> (Vec<String>, Vec<String>) {
    let at = |kind: &str| match out {
        Some(given) if export.many() => beside(given, kind, &spot(file, part, kind, None)),
        given => spot(file, part, kind, given),
    };
    let sheets: Vec<String> = export.forms.iter().map(|form| at(form.ending())).collect();
    let dir_out = out.is_none_or(|given| given.ends_with('/') || Path::new(given).is_dir());
    let reports = export.dossiers.iter().map(|dossier| {
        if dir_out {
            let kind = format!("dossier.{}", dossier.ending());
            at(&kind)
        } else {
            let path = at(dossier.ending());
            if sheets.contains(&path) {
                let kind = format!("dossier.{}", dossier.ending());
                Path::new(&path)
                    .with_extension(kind)
                    .to_string_lossy()
                    .into_owned()
            } else {
                path
            }
        }
    });
    let reports = reports.collect();
    (sheets, reports)
}

struct Sheets {
    files: Vec<Vec<u8>>,
    zoom: Option<Vec<u8>>,
    about: String,
    notes: Vec<String>,
    lost_a_size: bool,
}

fn sheets(
    file: &str,
    forms: &[Form],
    (design, bodies): (&Design, &[Body]),
    zoom: Option<&str>,
) -> Result<Sheets, String> {
    let source = source::named(file, design);
    let shelf = render_cache::open();
    let base = shelf
        .as_ref()
        .and_then(|_| render_cache::sheet_base(design, bodies, source.as_deref()));
    let mut out: Vec<Option<Vec<u8>>> = vec![None; forms.len()];
    let mut misses: Vec<(usize, Form)> = Vec::new();
    let mut meta: Option<(String, Vec<String>, bool)> = None;
    for (idx, &form) in forms.iter().enumerate() {
        let hit = match (shelf.as_ref(), base.as_deref()) {
            (Some(shelf), Some(base)) => {
                let key = render_cache::entry_key("flat", base, form.ending());
                shelf.get(&key)
            }
            _ => None,
        };
        if let Some(artifact) = hit {
            if meta.is_none() {
                meta = Some((artifact.about, artifact.notes, artifact.lost_a_size));
            }
            if let Some(slot) = out.get_mut(idx) {
                *slot = Some(artifact.bytes);
            }
        } else {
            misses.push((idx, form));
        }
    }
    let mut zoom_bytes = if zoom.is_some() {
        match (shelf.as_ref(), base.as_deref()) {
            (Some(shelf), Some(base)) => {
                let key = render_cache::entry_key("flat", base, "zoom");
                shelf.get(&key).map(|artifact| {
                    if meta.is_none() {
                        meta = Some((artifact.about, artifact.notes, artifact.lost_a_size));
                    }
                    artifact.bytes
                })
            }
            _ => None,
        }
    } else {
        None
    };
    let need_zoom = zoom.is_some() && zoom_bytes.is_none();
    if !misses.is_empty() || need_zoom {
        let (sheet, notes) = laid((design, bodies), source)?;
        let miss_forms: Vec<Form> = misses.iter().map(|&(_, form)| form).collect();
        let (made_files, made_zoom) =
            if miss_forms.len() > 1 || (need_zoom && !miss_forms.is_empty()) {
                let (files_res, zoom_res) = crate::pool::join(
                    || crate::pool::try_map_lpt(&miss_forms, |_| 1, |form| encoded(&sheet, *form)),
                    || need_zoom.then(|| arc_cad::zoom_png(&sheet)).transpose(),
                );
                (files_res?, zoom_res?)
            } else {
                let files: Result<Vec<_>, String> = miss_forms
                    .iter()
                    .map(|form| encoded(&sheet, *form))
                    .collect();
                let zoomed = need_zoom.then(|| arc_cad::zoom_png(&sheet)).transpose()?;
                (files?, zoomed)
            };
        let about = format!("{} at scale {}", sheet.name, sheet.scale);
        let lost_a_size = notes.iter().any(Note::lost_a_size);
        let note_lines: Vec<String> = notes.into_iter().map(|note| note.0).collect();
        for ((idx, form), bytes) in misses.into_iter().zip(made_files) {
            if let (Some(shelf), Some(base)) = (shelf.as_ref(), base.as_deref()) {
                let key = render_cache::entry_key("flat", base, form.ending());
                shelf.put(&render_cache::Kept {
                    key: &key,
                    bytes: &bytes,
                    about: &about,
                    notes: &note_lines,
                    lost_a_size,
                });
            }
            if let Some(slot) = out.get_mut(idx) {
                *slot = Some(bytes);
            }
        }
        if let Some(bytes) = made_zoom {
            if let (Some(shelf), Some(base)) = (shelf.as_ref(), base.as_deref()) {
                let key = render_cache::entry_key("flat", base, "zoom");
                shelf.put(&render_cache::Kept {
                    key: &key,
                    bytes: &bytes,
                    about: &about,
                    notes: &note_lines,
                    lost_a_size,
                });
            }
            zoom_bytes = Some(bytes);
        }
        meta = Some((about, note_lines, lost_a_size));
    }
    let (about, notes, lost_a_size) = meta.unwrap_or_default();
    Ok(Sheets {
        files: out.into_iter().flatten().collect(),
        zoom: zoom_bytes,
        about,
        notes,
        lost_a_size,
    })
}

pub(super) fn models_cached(
    design: &Design,
    bodies: &[Body],
    solid: &[Form],
    step_mode: StepMode,
) -> Result<Made, String> {
    let shelf = render_cache::open();
    let base = shelf
        .as_ref()
        .and_then(|_| render_cache::solid_base(design, bodies));
    let mut out: Vec<Option<Vec<u8>>> = vec![None; solid.len()];
    let mut misses: Vec<(usize, Form)> = Vec::new();
    let mut notes: Option<Vec<String>> = None;
    let cache_tag = |form: Form| {
        if form == Form::Step && step_mode == StepMode::Ap242Pmi {
            "step-pmi"
        } else {
            form.ending()
        }
    };
    for (idx, &form) in solid.iter().enumerate() {
        let hit = match (shelf.as_ref(), base.as_deref()) {
            (Some(shelf), Some(base)) => {
                let key = render_cache::entry_key("solid", base, cache_tag(form));
                shelf.get(&key)
            }
            _ => None,
        };
        if let Some(artifact) = hit {
            if notes.is_none() {
                notes = Some(artifact.notes);
            }
            if let Some(slot) = out.get_mut(idx) {
                *slot = Some(artifact.bytes);
            }
        } else {
            misses.push((idx, form));
        }
    }
    if !misses.is_empty() {
        let miss_forms: Vec<Form> = misses.iter().map(|&(_, form)| form).collect();
        let (made_files, made_notes) = model(design, bodies, &miss_forms, step_mode)?;
        for ((idx, form), bytes) in misses.into_iter().zip(made_files) {
            if let (Some(shelf), Some(base)) = (shelf.as_ref(), base.as_deref()) {
                let key = render_cache::entry_key("solid", base, cache_tag(form));
                shelf.put(&render_cache::Kept {
                    key: &key,
                    bytes: &bytes,
                    about: "",
                    notes: &made_notes,
                    lost_a_size: false,
                });
            }
            if let Some(slot) = out.get_mut(idx) {
                *slot = Some(bytes);
            }
        }
        notes = Some(made_notes);
    }
    Ok((
        out.into_iter().flatten().collect(),
        notes.unwrap_or_default(),
    ))
}

pub(super) fn write(
    file: &str,
    export: Export<'_>,
    solved: Solved<'_>,
    part: Option<&str>,
    out: Option<String>,
) -> Result<String, String> {
    write_zoom(file, export, solved, part, out, None)
}

pub(super) fn write_zoom(
    file: &str,
    export: Export<'_>,
    solved: Solved<'_>,
    part: Option<&str>,
    out: Option<String>,
    zoom: Option<&str>,
) -> Result<String, String> {
    let Solved {
        design,
        bodies,
        report,
    } = solved;
    let (flat, solid): (Vec<Form>, Vec<Form>) = export.forms.iter().partition(|form| !form.solid());
    let drawn = if flat.is_empty() && zoom.is_none() {
        None
    } else {
        Some(sheets(file, &flat, (design, bodies), zoom)?)
    };
    let step_mode = if export.pmi {
        StepMode::Ap242Pmi
    } else {
        StepMode::Plain
    };
    let made = if solid.is_empty() {
        None
    } else {
        Some(models_cached(design, bodies, &solid, step_mode)?)
    };
    let count = bodies.len();
    let pieces = if count == 1 { "piece" } else { "pieces" };
    let pieces = format!("{count} {pieces}, in mm");
    let (sheet_at, report_at) = spots(file, part, export, out.as_deref());
    let about = drawn.as_ref().map_or("", |drawn| drawn.about.as_str());
    let mut flat_files = drawn.iter().flat_map(|drawn| &drawn.files);
    let mut solid_files = made.iter().flat_map(|(files, _)| files);
    let mut text = String::new();
    for (form, out) in export.forms.iter().zip(&sheet_at) {
        let (bytes, about) = if form.solid() {
            (solid_files.next(), pieces.as_str())
        } else {
            (flat_files.next(), about)
        };
        let bytes = bytes.ok_or_else(|| format!("{out} was not made\n"))?;
        keep(out, bytes).map_err(|err| format!("{out} cannot be written: {err}\n"))?;
        text.line(format_args!("{out}  {about}"));
    }
    if let (Some(zoom_out), Some(bytes)) = (zoom, drawn.as_ref().and_then(|d| d.zoom.as_deref())) {
        keep(zoom_out, bytes).map_err(|err| format!("{zoom_out} cannot be written: {err}\n"))?;
        text.line(format_args!("{zoom_out}  zoom 2x3"));
    }
    let reported = if export.forms.is_empty() {
        report
    } else {
        design
    };
    for (kind, out) in export.dossiers.iter().zip(&report_at) {
        text.push_str(&dossier::write(file, *kind, (report, bodies), out)?);
    }
    let flat_notes = drawn.iter().flat_map(|drawn| &drawn.notes);
    for note in flat_notes.chain(made.iter().flat_map(|(_, notes)| notes)) {
        if note.starts_with(arc_cad::ERROR) {
            text.line(format_args!("{note}"));
        } else {
            text.line(format_args!("note: {note}"));
        }
    }
    let failed = reported.checks.iter().filter(|check| !check.pass).count();
    if failed > 0 {
        text.line(format_args!(
            "warning: {failed} checks in this design fail; run `arc verify {file}`"
        ));
    }
    let lost_a_size = drawn.as_ref().is_some_and(|drawn| drawn.lost_a_size);
    let unchosen = drawn.is_some()
        && part.is_none()
        && !design.root.facts.iter().any(|fact| fact.name == "cad");
    if lost_a_size && next::can_change(file) {
        text.line(format_args!("{}", next::SIZES));
    }
    if unchosen && next::can_change(file) {
        text.line(format_args!("{}", next::CHOICES));
    }
    Ok(text)
}

#[cfg(test)]
#[path = "write.test.rs"]
mod tests;
