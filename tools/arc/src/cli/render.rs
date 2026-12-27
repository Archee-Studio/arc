use std::io::Cursor;
use std::path::Path;

use acadrust::{DwgReader, DwgWriter, DxfReader, DxfWriter};
use arc_syntax::Lines as _;
use clap::ValueEnum as _;

mod batch;
pub(crate) use batch::json_line;
pub(super) use batch::{BatchArgs, BatchOrder, run_batch};
use batch::{BatchItem, RenderSummary, parse_outputs};

use super::Verb;
use super::package;
use crate::Outcome;
use crate::change;
use crate::lift;
use crate::show::render::{self, Dossier, Export, Form};

fn kinds(to: Vec<Form>, dossier: Option<Dossier>, out: Option<&str>) -> Result<Vec<Form>, String> {
    let Some(out) = out.filter(|out| !out.ends_with('/') && !Path::new(out).is_dir()) else {
        return Ok(to);
    };
    let Some(end) = Path::new(out).extension() else {
        return Ok(to);
    };
    let end = end.to_string_lossy().to_lowercase();
    let mut asked: Vec<&str> = to.iter().map(|form| form.ending()).collect();
    asked.extend(dossier.map(Dossier::ending));
    asked.dedup();
    match asked.as_slice() {
        [] => Form::from_str(&end, true).map(|form| vec![form]).map_err(|_unknown| {
            let known = Form::value_variants().iter().map(|form| form.ending());
            format!(
                "`{out}` ends in .{end}, which is no kind arc writes\n    fix: end -o in one of {}; a report in another kind takes --dossier KIND\n",
                known.collect::<Vec<_>>().join(", ")
            )
        }),
        [one] if *one != end && !(*one == "gcode" && end == "nc") => Err(format!(
            "`{out}` ends in .{end}, but this call writes {one}\n    fix: name the file .{one}, or leave out --to and --dossier so the ending picks the kind\n"
        )),
        _ => Ok(to),
    }
}

fn named(mut verb: Verb) -> Result<Verb, String> {
    if let Verb::Render {
        file: Some(file),
        change,
        to,
        dossier,
        parts: false,
        into: None,
        out,
        wanted: package::Args { package: false, .. },
        batch: BatchArgs { batch, .. },
        ..
    } = &mut verb
        && batch.is_empty()
        && change.is_empty()
        && !Path::new(file.as_str()).is_dir()
    {
        *to = kinds(std::mem::take(to), *dossier, out.as_deref())?;
    }
    Ok(verb)
}

fn ext_is(path: &str, exts: &[&str]) -> bool {
    Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| exts.iter().any(|k| e.eq_ignore_ascii_case(k)))
}

fn is_step_file(path: &str) -> bool {
    ext_is(path, &["step", "stp"])
}

fn cad_form_of(path: &str) -> Option<Form> {
    if ext_is(path, &["dxf"]) {
        Some(Form::Dxf)
    } else if ext_is(path, &["dwg"]) {
        Some(Form::Dwg)
    } else {
        None
    }
}

const fn is_cad_form(f: Form) -> bool {
    matches!(f, Form::Dxf | Form::Dwg)
}

const fn is_picture_form(f: Form) -> bool {
    matches!(f, Form::Svg | Form::Png | Form::Pdf)
}

fn default_drawing_form(file: &str) -> Form {
    match cad_form_of(file) {
        Some(Form::Dxf) => Form::Dwg,
        Some(Form::Dwg) => Form::Dxf,
        _ => Form::Png,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Outputs {
    One,
    Many,
}

fn output_path(file: &str, given: Option<&str>, kind: &str, mode: Outputs) -> String {
    let usual = format!(
        "{}.{kind}",
        Path::new(file).with_extension("").to_string_lossy()
    );
    match given {
        None => usual,
        Some(out) if Path::new(out).is_dir() || out.ends_with('/') => Path::new(out)
            .join(Path::new(&usual).file_name().unwrap_or_default())
            .to_string_lossy()
            .into_owned(),
        Some(out) if mode == Outputs::Many && !ext_is(out, &[kind]) => Path::new(out)
            .with_extension(kind)
            .to_string_lossy()
            .into_owned(),
        Some(out) => render::ended(out, kind),
    }
}

fn same_file(a: &str, b: &str) -> bool {
    let (Ok(a), Ok(b)) = (Path::new(a).canonicalize(), Path::new(b).canonicalize()) else {
        return false;
    };
    a == b
}

fn draw_step(file: &str, to: Vec<Form>, out: Option<String>) -> Outcome {
    let mut forms = if to.is_empty() { vec![Form::Glb] } else { to };
    forms.dedup();
    if forms.iter().any(|f| !matches!(f, Form::Glb | Form::Svg)) {
        return Err(
            "a .step/.stp file renders to glb or svg\n    fix: pass `--to glb` or `--to svg`\n"
                .to_owned(),
        );
    }
    let bytes = std::fs::read(file).map_err(|e| format!("{file}: {e}\n"))?;
    let step = arc_model::parse_step(&bytes).map_err(|e| format!("{file}: {e}\n"))?;
    let mode = if forms.len() > 1 {
        Outputs::Many
    } else {
        Outputs::One
    };
    let mut text = String::new();
    for form in forms {
        let dest = output_path(file, out.as_deref(), form.ending(), mode);
        let encoded = match form {
            Form::Glb => arc_model::step_preview_glb(&step),
            _ => arc_model::project_step_silhouette_svg(&step).into_bytes(),
        };
        render::keep(&dest, &encoded).map_err(|e| format!("{dest}: {e}\n"))?;
        text.line(format_args!("{dest}  from step ({})", form.ending()));
    }
    Ok((text, true))
}

fn convert_drawing(file: &str, targets: &[Form], out: Option<&str>, mode: Outputs) -> Outcome {
    let Some(src) = cad_form_of(file) else {
        return Err("conversion needs a .dxf or .dwg input\n    fix: pass a .dxf/.dwg or `--to svg|png|pdf`\n".to_owned());
    };
    let mut dests = Vec::with_capacity(targets.len());
    for target in targets {
        let dest = output_path(file, out, target.ending(), mode);
        if same_file(file, &dest) {
            return Err(format!(
                "{dest} is the drawing itself\n    fix: pass a different `-o`\n"
            ));
        }
        dests.push((*target, dest));
    }
    let bytes = std::fs::read(file).map_err(|e| format!("{file}: {e}\n"))?;
    let stream = Cursor::new(bytes);
    let read = match src {
        Form::Dwg => DwgReader::from_stream(stream).read_with_stats(),
        _ => DxfReader::from_reader(stream).and_then(DxfReader::read_with_stats),
    }
    .map_err(|e| format!("{file}: {e}\n"))?;
    let unread = read.stats.skipped_source_records + read.stats.recovered_errors;
    let mut doc = read.document;
    arc_drawing::pictured(&mut doc);
    let count = doc.entities().count();
    let mut text = String::new();
    for (target, dest) in dests {
        let encoded = match target {
            Form::Dwg => DwgWriter::write_to_vec(&doc),
            _ => DxfWriter::new(&doc).write_to_vec(),
        }
        .map_err(|e| format!("{dest}: {e}\n"))?;
        render::keep(&dest, &encoded).map_err(|e| format!("{dest}: {e}\n"))?;
        text.line(format_args!(
            "{dest}  converted from {} ({count} entities)",
            src.ending()
        ));
    }
    if unread > 0 {
        text.line(format_args!(
            "note: {unread} source records skipped/recovered in {file}"
        ));
    }
    Ok((text, true))
}

fn draw_existing(
    file: &str,
    to: Vec<Form>,
    view: Option<&str>,
    zoom: Option<&str>,
    out: Option<String>,
) -> Outcome {
    let mut forms = if to.is_empty() {
        vec![default_drawing_form(file)]
    } else {
        to
    };
    forms.dedup();
    if forms
        .iter()
        .any(|f| !is_cad_form(*f) && !is_picture_form(*f))
    {
        return Err("a drawing can be written as dxf, dwg, svg, png or pdf\n    fix: pass `--to dxf`, `--to dwg`, `--to svg`, `--to png`, or `--to pdf`\n".to_owned());
    }
    let convert: Vec<Form> = forms.iter().copied().filter(|f| is_cad_form(*f)).collect();
    let pics: Vec<Form> = forms
        .iter()
        .copied()
        .filter(|f| is_picture_form(*f))
        .collect();
    if pics.is_empty() {
        if view.is_some() {
            return Err("--view plots a layout or spot to svg, png or pdf, not dxf or dwg\n    fix: omit --view, or pass `--to png`\n".to_owned());
        }
        if zoom.is_some() {
            return Err("--zoom writes a contact sheet alongside svg, png or pdf\n    fix: pass `--to png` with --zoom\n".to_owned());
        }
        let mode = if convert.len() > 1 {
            Outputs::Many
        } else {
            Outputs::One
        };
        return convert_drawing(file, &convert, out.as_deref(), mode);
    }
    let mode = if forms.len() > 1 {
        Outputs::Many
    } else {
        Outputs::One
    };
    let mut text = String::new();
    if !convert.is_empty() {
        text.push_str(&convert_drawing(file, &convert, out.as_deref(), mode)?.0);
    }
    let pic_out = match (mode, pics.as_slice()) {
        (Outputs::Many, [one]) => Some(output_path(
            file,
            out.as_deref(),
            one.ending(),
            Outputs::Many,
        )),
        _ => out,
    };
    text.push_str(&render::picture(file, &pics, view, pic_out, zoom)?.0);
    Ok((text, true))
}

fn chosen(verb: &mut Verb) -> Result<(), String> {
    let Verb::Render {
        file,
        part,
        batch,
        view,
        crop,
        zoom,
        dossier,
        to,
        wanted,
        ..
    } = verb
    else {
        return Ok(());
    };
    let mut names: Vec<String> = Vec::new();
    for name in part.iter().map(|name| name.trim()) {
        if !name.is_empty() && !names.iter().any(|known| known == name) {
            names.push(name.to_owned());
        }
    }
    if names.is_empty() && !part.is_empty() {
        return Err(
            "--part names no part\n    fix: `--part frame.post`, or leave it out\n".to_owned(),
        );
    }
    *part = names;
    if part.len() < 2 {
        return Ok(());
    }
    if file
        .as_deref()
        .is_some_and(|file| lift::drawn(file) || is_step_file(file))
    {
        return Err(
            "--part chooses parts of a .arcl design\n    fix: give the design, not a drawing\n"
                .to_owned(),
        );
    }
    let wrong = [
        (!batch.batch.is_empty(), "--batch"),
        (view.is_some(), "--view"),
        (crop.is_some(), "--crop"),
        (zoom.is_some(), "--zoom"),
        (wanted.package, "--package"),
        (dossier.is_some() || to.contains(&Form::Typ), "a report"),
    ];
    match wrong.iter().find(|(given, _)| *given) {
        Some((_, word)) => Err(format!(
            "{word} does not go with many parts in --part, which make one set of sheets\n    fix: `arc render FILE.arcl --part {} --to dxf,pdf -o set.dxf`; ask for {word} in a call of its own\n",
            part.join(",")
        )),
        None => Ok(()),
    }
}

pub(super) fn drawing(mut verb: Verb) -> Outcome {
    chosen(&mut verb)?;
    if let Verb::Render {
        ref file,
        ref batch,
        ref to,
        pmi,
        dossier,
        ref part,
        ref params,
        ref out,
        ref zoom,
        ..
    } = verb
        && !batch.batch.is_empty()
    {
        let mut files = Vec::with_capacity(batch.batch.len() + usize::from(file.is_some()));
        if let Some(first) = file {
            files.push(first.clone());
        }
        files.extend(batch.batch.iter().cloned());
        return run_batch(BatchOrder {
            files: &files,
            to,
            pmi,
            dossier,
            part: part.first().map(String::as_str),
            params: params.as_deref(),
            out: out.as_deref(),
            zoom: zoom.as_deref(),
            json_summary: batch.json_summary,
        });
    }
    let json_summary = matches!(
        &verb,
        Verb::Render {
            batch: BatchArgs {
                json_summary: true,
                ..
            },
            ..
        }
    );
    let outcome = match named(verb)? {
        Verb::Render { file: None, .. } => {
            return Err(
                "arc render needs <FILE> or --batch <FILES>...\n    fix: `arc render design/part.arcl --to dxf`\n"
                    .to_owned(),
            );
        }
        Verb::Render {
            file: Some(file),
            wanted:
                package::Args {
                    package: true,
                    quantity,
                    date,
                    place,
                },
            out,
            ..
        } => {
            if lift::drawn(&file) || std::path::Path::new(&file).is_dir() {
                return Err("--package needs one .arcl design\n".to_owned());
            }
            let wanted = render::Wanted {
                quantity,
                date,
                place,
            };
            render::package(&file, &wanted, out)
        }
        Verb::Render {
            file: Some(file),
            to,
            pmi,
            part,
            params,
            out,
            ..
        } if part.len() > 1 => {
            let (forms, _) = render::asked(&to, None);
            let export = Export {
                forms: &forms,
                dossiers: &[],
                pmi,
            };
            render::set(&file, export, &part, params.as_deref(), out.as_deref())
        }
        Verb::Render {
            file: Some(file),
            crop: Some(spec),
            part,
            params,
            view,
            to,
            out,
            ..
        } => {
            if to.iter().any(|form| *form != Form::Png) {
                return Err(
                    "--crop writes PNG only\n    fix: pass `--to png` or omit `--to`\n".to_owned(),
                );
            }
            render::cropped(
                &file,
                part.first().map(String::as_str),
                params.as_deref(),
                view.as_deref(),
                &spec,
                out,
            )
        }
        Verb::Render {
            file: Some(file),
            change,
            out,
            ..
        } if !change.is_empty() => {
            if !lift::drawn(&file) {
                return Err("--change works on a .dxf or .dwg drawing\n".to_owned());
            }
            change::write(&file, &change, out.as_deref())
        }
        Verb::Render {
            file: Some(file),
            dossier: Some(_),
            ..
        } if lift::drawn(&file) => {
            Err("--dossier needs a .arcl design or a folder, not a drawing\n".to_owned())
        }
        Verb::Render {
            file: Some(file),
            to,
            pmi,
            dossier,
            part,
            params,
            parts: true,
            out,
            ..
        } if part.is_empty() => {
            if to.contains(&Form::Typ) {
                return Err(
                "a report covers the whole design\n    fix: leave out --parts, or write it with --dossier typ\n"
                    .to_owned(),
            );
            }
            let (mut forms, dossiers) = render::asked(&to, dossier);
            if forms.is_empty() {
                forms.push(Form::Dxf);
            }
            let export = Export {
                forms: &forms,
                dossiers: &dossiers,
                pmi,
            };
            render::parts(&file, export, params.as_deref(), out)
        }
        Verb::Render {
            file: Some(file),
            to,
            part,
            params,
            view: Some(view),
            into,
            at,
            out,
            ..
        } if into.is_some() || !lift::drawn(&file) => {
            if to.len() > 1 {
                return Err(
                    "--view draws one view to one kind of file\n    fix: give --to one kind\n"
                        .to_owned(),
                );
            }
            let order = render::Order {
                file: &file,
                part: part.first().map(String::as_str),
                params: params.as_deref(),
                view: &view,
                to: to.first().copied(),
                out,
            };
            match into {
                Some(sheet) => render::into(order, &sheet, at.as_deref()),
                None => render::alone(order),
            }
        }
        Verb::Render {
            file: Some(file),
            to,
            view,
            zoom,
            out,
            ..
        } if lift::drawn(&file) => draw_existing(&file, to, view.as_deref(), zoom.as_deref(), out),
        Verb::Render {
            file: Some(file),
            to,
            out,
            ..
        } if is_step_file(&file) => draw_step(&file, to, out),
        Verb::Render {
            file: Some(file),
            mut to,
            pmi,
            dossier,
            zoom,
            part,
            params,
            out,
            ..
        } => {
            if pmi && to.is_empty() && dossier.is_none() {
                to.push(Form::Step);
            }
            let (forms, dossiers) = render::asked(&to, dossier);
            let export = Export {
                forms: &forms,
                dossiers: &dossiers,
                pmi,
            };
            render::render_zoom(
                &file,
                export,
                part.first().map(String::as_str),
                params.as_deref(),
                out,
                zoom.as_deref(),
            )
        }
        _ => Err("give a command, or run `arc --help`\n".to_owned()),
    };
    if !json_summary {
        return outcome;
    }
    match outcome {
        Ok((text, ok)) => {
            let outputs = parse_outputs(&text);
            let line = json_line(&RenderSummary {
                cmd: "render",
                ok,
                total: 1,
                succeeded: usize::from(ok),
                failed: usize::from(!ok),
                items: vec![BatchItem {
                    file: outputs.first().cloned().unwrap_or_default(),
                    ok,
                    outputs,
                    error: None,
                }],
            })?;
            Ok((line, ok))
        }
        Err(err) => {
            let line = json_line(&RenderSummary {
                cmd: "render",
                ok: false,
                total: 1,
                succeeded: 0,
                failed: 1,
                items: vec![BatchItem {
                    file: String::new(),
                    ok: false,
                    outputs: Vec::new(),
                    error: Some(err.trim().to_owned()),
                }],
            })?;
            Ok((line, false))
        }
    }
}

#[cfg(test)]
#[path = "render.test.rs"]
mod tests;
