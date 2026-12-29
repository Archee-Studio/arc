use std::fmt::Write as _;

use arc_compiler::syntax::{ItemKind, OriginKind, Stmt, parse};
use arc_sys::format::{Format, Found, detect};
use arc_sys::fs::Fs;

use crate::args::GlobalOpts;
use crate::cmd::show::collect_part_info;
use crate::error::DriveError;
use crate::files::{collect_arcl_files, ident_from_path, read_bytes, read_utf8};
use crate::render::{CliOutput, OutputFormat, json_escape};

#[derive(Clone, Copy, Debug)]
pub struct MapOpts {
    pub deps: bool,
    pub ports: bool,
    pub assumptions: bool,
    pub outline: bool,
    pub docs: bool,
}

pub fn cmd_map(
    fs: &dyn Fs,
    paths: &[String],
    opts: MapOpts,
    global: &GlobalOpts,
) -> Result<CliOutput, DriveError> {
    let MapOpts { deps, ports, assumptions, outline, docs } = opts;
    let files = collect_arcl_files(fs, paths)?;
    let show_all = !deps && !ports && !assumptions && !outline && !docs;
    let mut out = String::new();
    let mut items_json = Vec::new();

    for file in &files {
        let source = read_utf8(fs, file)?;
        let parsed = parse(&source);
        let file_docs = parsed.file.module_docs.clone();
        let mut file_deps = Vec::new();
        let mut file_ports = Vec::new();
        let mut file_assumptions = Vec::new();
        let mut file_outline = Vec::new();

        for item in &parsed.file.items {
            match &item.kind {
                ItemKind::Use(u) => {
                    file_deps.push(u.path.segments.join("."));
                }
                ItemKind::Part(p) => {
                    file_outline.push(format!("part {}", p.name));
                    if p.origin.as_ref().is_some_and(|o| o.kind == OriginKind::Assumed) {
                        file_assumptions.push(format!("part {}", p.name));
                    }
                    for prm in &p.params {
                        if let Some(org) = &prm.origin
                            && org.kind == OriginKind::Assumed
                        {
                            file_assumptions.push(format!("{}.{}", p.name, prm.name));
                        }
                    }
                    collect_part_info(&p.name, &p.members, &mut file_ports, &mut file_assumptions);
                }
                ItemKind::Port(pd) => file_outline.push(format!("port {}", pd.name)),
                ItemKind::Fn(f) => {
                    file_outline.push(format!("fn {}", f.name));
                    if f.origin.as_ref().is_some_and(|o| o.kind == OriginKind::Assumed) {
                        file_assumptions.push(format!("fn {}", f.name));
                    }
                    for prm in &f.params {
                        if let Some(o) = &prm.origin
                            && o.kind == OriginKind::Assumed
                        {
                            file_assumptions.push(format!("{}.{}", f.name, prm.name));
                        }
                    }
                }
                ItemKind::Type(t) => file_outline.push(format!("type {}", t.name)),
                ItemKind::Enum(e) => file_outline.push(format!("enum {}", e.name)),
                ItemKind::Trait(t) => file_outline.push(format!("trait {}", t.name)),
                ItemKind::Layer(l) => file_outline.push(format!("layer {}", l.name)),
                ItemKind::Test(t) => {
                    file_outline.push(format!("test {}", t.name));
                    if t.origin.as_ref().is_some_and(|o| o.kind == OriginKind::Assumed) {
                        file_assumptions.push(format!("test {}", t.name));
                    }
                    for stmt in &t.body {
                        match stmt {
                            Stmt::Let { name, origin: Some(o), .. }
                                if o.kind == OriginKind::Assumed =>
                            {
                                file_assumptions.push(format!("{}.{name}", t.name));
                            }
                            Stmt::Require { origin: Some(o), .. }
                                if o.kind == OriginKind::Assumed =>
                            {
                                file_assumptions.push(format!("{}.require", t.name));
                            }
                            _ => {}
                        }
                    }
                }
                ItemKind::Package(_) | ItemKind::Workspace(_) => {}
            }
        }

        if global.format == OutputFormat::Json {
            let enc = |xs: &[String]| -> String {
                xs.iter().map(|s| json_escape(s)).collect::<Vec<_>>().join(",")
            };
            items_json.push(format!(
                "{{\"file\":{},\"docs\":[{}],\"deps\":[{}],\"ports\":[{}],\"assumptions\":[{}],\"outline\":[{}]}}",
                json_escape(file),
                enc(&file_docs),
                enc(&file_deps),
                enc(&file_ports),
                enc(&file_assumptions),
                enc(&file_outline),
            ));
        } else {
            let _w = writeln!(&mut out, "{file}");
            if (show_all || docs) && !file_docs.is_empty() {
                let _w = writeln!(&mut out, "  docs: {}", file_docs.join(" "));
            }
            if (show_all || outline) && !file_outline.is_empty() {
                let _w = writeln!(&mut out, "  outline: {}", file_outline.join(", "));
            }
            if (show_all || deps) && !file_deps.is_empty() {
                let _w = writeln!(&mut out, "  deps: {}", file_deps.join(", "));
            }
            if (show_all || ports) && !file_ports.is_empty() {
                let _w = writeln!(&mut out, "  ports: {}", file_ports.join(", "));
            }
            if (show_all || assumptions) && !file_assumptions.is_empty() {
                let _w = writeln!(&mut out, "  assumptions: {}", file_assumptions.join(", "));
            }
        }
    }

    if global.format == OutputFormat::Json {
        return Ok(CliOutput::ok(format!(
            "{{\"ok\":true,\"files\":[{}]}}\n",
            items_json.join(",")
        )));
    }
    Ok(CliOutput::ok(out))
}

pub fn cmd_import(
    fs: &mut dyn Fs,
    rows: &[Format],
    file: &str,
    out_path: Option<&str>,
    dry_run: bool,
    report: bool,
    global: &GlobalOpts,
) -> Result<CliOutput, DriveError> {
    let bytes = read_bytes(fs, file)?;
    let row = detect(rows, file, &bytes);
    let known = || {
        let reads: Vec<&str> = rows.iter().filter(|row| row.read.is_some()).map(|row| row.name).collect();
        DriveError::Usage(format!("no format fits `{file}`; arc reads {}", reads.join(", ")))
    };
    let row = row.ok_or_else(known)?;
    let read = row
        .read
        .ok_or_else(|| DriveError::Usage(format!("arc writes `{}` and does not read it", row.name)))?;
    let Found { count: imported, skipped, summary, lines } = read(&bytes).map_err(DriveError::Refused)?;
    let kind_name = row.name;

    if !dry_run
        && let Some(dest) = out_path
    {
        let part_ident = ident_from_path(file);
        let origin_note = json_escape(&format!("imported from {file}"));
        let arcl = format!(
            "pub part {part_ident}_imported() {{\n    let source_format: str = \"{kind_name}\" per given({origin_note})\n}}\n"
        );
        fs.write_atomic(dest, arcl.as_bytes())?;
    }

    if global.format == OutputFormat::Json {
        return Ok(CliOutput::ok(format!(
            "{{\"ok\":true,\"format\":{},\"dry_run\":{dry_run},\"report\":{report},\"imported_entities\":{imported},\"skipped_entities\":{skipped},\"summary\":{},\"lines\":[{}]}}\n",
            json_escape(kind_name),
            json_escape(&summary),
            lines.iter().map(|line| json_escape(line)).collect::<Vec<_>>().join(",")
        )));
    }
    let prefix = if dry_run { "import --dry-run" } else { "import" };
    let mut out = format!(
        "{prefix} {file} ({kind_name}): imported={imported}, skipped={skipped} ({summary})\n"
    );
    for line in lines.iter().filter(|_| report) {
        let _w = writeln!(&mut out, "  {line}");
    }
    Ok(CliOutput::ok(out))
}
