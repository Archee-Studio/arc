use std::fmt::Write as _;

use arc_compiler::link::WorkspacePolicy;
use arc_compiler::lint::{LintConfig, lint_named_file};
use arc_paper::{Sheets, sheets};
use arc_sdk::formats::{Asked, asked, stage, write_all};
use arc_sys::format::{Carries, File, Format, Made, Shelf, Wish, Work, ending};
use arc_sys::fs::Fs;
use arc_sys::io::Severity;

use crate::args::{BuildArgs, GlobalOpts};
use crate::cmd::build_mfg;
use crate::cmd::check::compile_file;
use crate::cmd::core::cmd_link;
use crate::cmd::fixits::{build_fixits, error_fixits, fixits_json};
use crate::cmd::judge::judge;
use crate::error::{DriveError, EXIT_FAIL};
use crate::files::{join_path, pkg_name_from_path, read_utf8, resolve_primary_arcl, validate_out_path};
use crate::cmd::inspect::cmd_import;
use crate::render::{CliOutput, OutputFormat, envelope_json, json_escape, toon_kv, toon_table};
use crate::scene::dossier::{self, Source};
use crate::scene::focus_2d::flat_sheet;

const LINKED: &str = "air";

#[must_use]
pub fn formats() -> Vec<Format> {
    let mut rows = arc_sdk::formats::formats();
    rows.extend(dossier::FORMATS);
    rows.extend(arc_sim::fea::FORMATS);
    rows.extend(build_mfg::FORMATS);
    rows
}

fn jobs(rows: &[Format], args: &BuildArgs) -> Result<Vec<Asked>, DriveError> {
    let named: Vec<&str> = match args.into.as_deref() {
        Some(dest) if args.emit.is_empty() => vec![ending(dest)],
        _ => args.emit.iter().map(String::as_str).collect(),
    };
    if named == [""] {
        let text = "the file name has no ending, so its format is not known; add one, such as `part.step`";
        return Err(DriveError::Usage(text.to_owned()));
    }
    if named.is_empty() {
        let whole = rows.iter().filter(|row| row.carries == Carries::Machine);
        return Ok(whole.map(|row| (*row, None)).collect());
    }
    let jobs = named.into_iter().map(|name| asked(rows, name));
    jobs.collect::<Result<_, _>>().map_err(DriveError::Usage)
}

pub fn cmd_build(
    fs: &mut dyn Fs,
    rows: &[Format],
    args: &BuildArgs,
    global: &GlobalOpts,
) -> Result<CliOutput, DriveError> {
    if let Some(dir) = args.out_dir.as_deref() {
        validate_out_path(fs, dir)?;
    }
    if let Some(dest) = args.into.as_deref() {
        validate_out_path(fs, dest)?;
    }
    if args.emit.iter().any(|name| name.eq_ignore_ascii_case("arcl")) {
        let input = args
            .units
            .first()
            .ok_or_else(|| DriveError::Usage("`build --to arcl` requires an input file".to_owned()))?;
        return cmd_import(
            fs,
            rows,
            input,
            args.out_dir.as_deref(),
            args.dry_run,
            args.report,
            global,
        );
    }
    if args.emit.iter().any(|name| name == LINKED) {
        return build_air(fs, args, global);
    }
    if let Some(input) = args.units.first()
        && crate::cmd::asset::is_asset_path(input)
    {
        return crate::cmd::asset_build::cmd_build_asset(fs, input, args, global);
    }
    let jobs = jobs(rows, args)?;
    let file = resolve_primary_arcl(fs, args.units.first().map(String::as_str))?;
    let source = read_utf8(fs, &file)?;
    let pkg = pkg_name_from_path(&file);
    let unit = compile_file(fs, &pkg, &file, &source)?;
    let solved = match crate::sheet::machine(fs, &file) {
        Err(DriveError::Machine(why)) => Err(why),
        other => Ok(other?),
    };
    let unsolved = solved.as_ref().err().map(|why| format!("{why}: the digest covers the source only"));
    let (digest, shelf) = stage(&pkg, &unit, &WorkspacePolicy::default(), solved)?;
    let _held = shelf.put(Source(source.clone()));
    let wish = Wish {
        focus: args.focus.clone(),
        width_px: args.focus_width,
        engine: args.drawing_backend.clone(),
    };
    let on_sheet = jobs.iter().any(|(row, _)| row.carries == Carries::Sheet);
    if on_sheet && let Some(flat) = flat_sheet(&source)? {
        let _held = shelf.put(flat);
    }
    let warnings = if args.release || on_sheet {
        sheet_reasons(&file, &source, &pkg, &wish, &shelf)?
    } else {
        Vec::new()
    };
    if args.release && !warnings.is_empty() {
        return Ok(refused(&file, &warnings, global));
    }

    let mut notes: Vec<String> = Vec::new();
    let mut files: Vec<(&str, File)> = Vec::new();
    for (name, made) in write_all(&jobs, &pkg, &wish, &shelf).map_err(DriveError::Refused)? {
        let Made { files: own, notes: said, .. } = made;
        let own = match args.into.as_deref() {
            Some(dest) => vec![single(own, name, dest, &mut notes)?],
            None => own.into_iter().map(|file| File { path: join_path(args.out_dir.as_deref().unwrap_or("target/arc"), &file.path), ..file }).collect(),
        };
        files.extend(own.into_iter().map(|file| (name, file)));
        notes.extend(said);
    }
    if let Some(drawn) = shelf.find::<Sheets>() {
        notes.extend(drawn.notes());
    } else if on_sheet && let Some(flat) = shelf.find::<arc_paper::FlatSheet>() {
        notes.extend(flat.notes.iter().cloned());
    }
    notes.extend(unsolved);
    for (row, _) in jobs.iter().filter(|(row, _)| !row.without.is_empty()) {
        notes.push(format!("{} does not carry {}", row.name, row.without));
    }
    for (_, file) in &files {
        fs.write_atomic(&file.path, &file.bytes)?;
    }
    if args.into.is_some() && let Some((name, file)) = files.first() {
        return Ok(one(name, file, &warnings, &notes, global));
    }
    Ok(told(&pkg, &args.profile, &digest.to_string(), &files, &warnings, &notes, global))
}

fn single(
    files: Vec<File>,
    name: &str,
    dest: &str,
    notes: &mut Vec<String>,
) -> Result<File, DriveError> {
    let at = files.iter().position(|file| file.ending() == ending(dest)).unwrap_or(0);
    let mut kept = None;
    for (index, file) in files.into_iter().enumerate() {
        if index == at {
            kept = Some(file);
        } else {
            notes.push(format!("`{}` is not in this file; `--emit {name}` writes it", file.path));
        }
    }
    let kept = kept.ok_or_else(|| DriveError::Refused(format!("{name} wrote nothing")))?;
    Ok(File { path: dest.to_owned(), ..kept })
}

fn finger(bytes: &[u8]) -> String {
    blake3::hash(bytes).to_hex().to_string()
}

fn short(digest: &str) -> &str {
    digest.get(..12).unwrap_or(digest)
}

fn aside(mut out: String, warnings: &[String], notes: &[String]) -> CliOutput {
    for note in notes {
        let _w = writeln!(&mut out, "  note: {note}");
    }
    let mut errs = String::new();
    for reason in warnings {
        let _w = writeln!(&mut errs, "warning: {reason}");
    }
    CliOutput::fail(0, out, errs)
}

fn one(name: &str, file: &File, warnings: &[String], notes: &[String], global: &GlobalOpts) -> CliOutput {
    let digest = finger(&file.bytes);
    if global.format == OutputFormat::Json {
        let fixits = build_fixits(warnings, notes);
        let data = format!(
            "{{\"format\":{},\"path\":{},\"bytes\":{},\"blake3\":{},\"notes\":[{}],\"fixits\":[{}]}}",
            json_escape(name),
            json_escape(&file.path),
            file.bytes.len(),
            json_escape(&digest),
            json_list(notes),
            fixits_json(&fixits)
        );
        let extra = format!(
            "\"format\":{},\"path\":{},\"bytes\":{},\"blake3\":{},\"notes\":[{}],\"fixits\":[{}]",
            json_escape(name),
            json_escape(&file.path),
            file.bytes.len(),
            json_escape(&digest),
            json_list(notes),
            fixits_json(&fixits)
        );
        return CliOutput::ok(envelope_json(true, "build", None, &data, warnings, &[], &extra));
    }
    if global.format == OutputFormat::Toon {
        return CliOutput::ok(toon_kv(&[
            ("verb", "build".to_owned()),
            ("format", name.to_owned()),
            ("path", file.path.clone()),
            ("bytes", file.bytes.len().to_string()),
        ]));
    }
    let head = format!(
        "wrote `{}` ({name}, {} bytes, blake3:{})\n",
        file.path,
        file.bytes.len(),
        short(&digest)
    );
    aside(head, warnings, notes)
}

fn told(
    pkg: &str,
    profile: &str,
    digest: &str,
    files: &[(&str, File)],
    warnings: &[String],
    notes: &[String],
    global: &GlobalOpts,
) -> CliOutput {
    if global.format == OutputFormat::Json {
        let items: Vec<String> = files
            .iter()
            .map(|(_, file)| {
                format!(
                    "{{\"path\":{},\"bytes\":{},\"blake3\":{}}}",
                    json_escape(&file.path),
                    file.bytes.len(),
                    json_escape(&finger(&file.bytes))
                )
            })
            .collect();
        let fixits = build_fixits(warnings, notes);
        let data = format!(
            "{{\"profile\":{},\"world_digest\":{},\"artifacts\":[{}],\"notes\":[{}],\"fixits\":[{}]}}",
            json_escape(profile),
            json_escape(digest),
            items.join(","),
            json_list(notes),
            fixits_json(&fixits)
        );
        let extra = format!(
            "\"profile\":{},\"world_digest\":{},\"artifacts\":[{}],\"notes\":[{}],\"fixits\":[{}]",
            json_escape(profile),
            json_escape(digest),
            items.join(","),
            json_list(notes),
            fixits_json(&fixits)
        );
        return CliOutput::ok(envelope_json(true, "build", None, &data, warnings, &[], &extra));
    }
    if global.format == OutputFormat::Toon {
        let mut out = toon_kv(&[
            ("verb", "build".to_owned()),
            ("profile", profile.to_owned()),
            ("artifacts", files.len().to_string()),
        ]);
        let rows: Vec<Vec<String>> = files
            .iter()
            .map(|(_, f)| vec![f.path.clone(), f.bytes.len().to_string()])
            .collect();
        out.push_str(&toon_table(&["path", "bytes"], &rows));
        return CliOutput::ok(out);
    }
    let mut out = format!(
        "built `{pkg}` ({profile}) -> {} artifact(s), world_digest={digest}\n",
        files.len()
    );
    for (_, file) in files {
        let digest = finger(&file.bytes);
        let _w = writeln!(&mut out, "  {} ({} bytes, blake3:{})", file.path, file.bytes.len(), short(&digest));
    }
    aside(out, warnings, notes)
}

fn build_air(
    fs: &mut dyn Fs,
    args: &BuildArgs,
    global: &GlobalOpts,
) -> Result<CliOutput, DriveError> {
    let dest = match args.out_dir.as_deref() {
        Some(file) if file.ends_with(".air") => file.to_owned(),
        dir => {
            let first = args.units.first().map_or("unit", String::as_str);
            join_path(dir.unwrap_or("target/arc"), &format!("{}.air", pkg_name_from_path(first)))
        }
    };
    cmd_link(fs, &args.units, Some(&dest), global)
}

fn sheet_reasons(
    file: &str,
    source: &str,
    name: &str,
    wish: &Wish,
    shelf: &Shelf,
) -> Result<Vec<String>, DriveError> {
    let mut reasons: Vec<String> = lint_named_file(file, source, &LintConfig::new())
        .findings
        .iter()
        .filter(|f| f.diagnostic.severity == Severity::Error)
        .map(|f| format!("{}: {}", f.rule.code(), f.diagnostic.message))
        .collect();
    if arc_paper::drawable(source) {
        let work = Work { name, setting: None, wish, shelf };
        reasons.extend(judge(&sheets(&work).map_err(DriveError::Refused)?.main));
    }
    Ok(reasons)
}

fn json_list(items: &[String]) -> String {
    items.iter().map(|s| json_escape(s)).collect::<Vec<_>>().join(",")
}

fn refused(file: &str, reasons: &[String], global: &GlobalOpts) -> CliOutput {
    let mut errs = String::new();
    for reason in reasons {
        let _w = writeln!(&mut errs, "error: sheet refused: {reason}");
    }
    let out = if global.format == OutputFormat::Json {
        let fixits = error_fixits(reasons);
        format!(
            "{{\"ok\":false,\"file\":{},\"reasons\":[{}],\"fixits\":[{}]}}\n",
            json_escape(file),
            json_list(reasons),
            fixits_json(&fixits)
        )
    } else {
        String::new()
    };
    CliOutput::fail(EXIT_FAIL, out, errs)
}
