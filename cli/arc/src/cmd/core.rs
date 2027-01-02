use std::fmt::Write as _;

use arc_compiler::air::{SemVer, verify_file_digest};
use arc_compiler::check::compile_unit;
use arc_compiler::link::{WorkspacePolicy, link_machine};
use arc_compiler::syntax::{format_file, parse};
use arc_machine::{Machine, MachineError, machine};
use arc_sys::fs::Fs;

use crate::args::GlobalOpts;
use crate::error::{DriveError, EXIT_FAIL};
use crate::files::{collect_arcl_files, join_path, pkg_name_from_path, read_bytes, read_utf8};
use crate::render::{CliOutput, OutputFormat, err_envelope, json_escape};

pub fn cmd_new(
    fs: &mut dyn Fs,
    path: &str,
    lib: bool,
    workspace: bool,
    name: Option<&str>,
    global: &GlobalOpts,
) -> Result<CliOutput, DriveError> {
    let pkg = name.map_or_else(|| pkg_name_from_path(path), str::to_owned);
    let pkg_lit = json_escape(&pkg);
    let core_lit = json_escape(&format!("{pkg}.core"));
    let mut created = Vec::new();
    if workspace {
        let mut ws_ident: String = pkg
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '_' })
            .collect();
        if ws_ident.is_empty() {
            ws_ident = "arc_workspace".to_owned();
        } else if ws_ident.chars().next().is_some_and(|c| c.is_ascii_digit()) {
            ws_ident.insert(0, '_');
        }
        let ws_path = join_path(path, "workspace.arcl");
        let ws = format!(
            "workspace {ws_ident} {{\n    name: {pkg_lit},\n    version: \"0.1.0\",\n    grants: [],\n    members: [\"core\"],\n}}\n"
        );
        fs.write_atomic(&ws_path, ws.as_bytes())?;
        created.push(ws_path);
        let pkg_dir = join_path(path, "core");
        let pkg_path = join_path(&pkg_dir, "package.arcl");
        let src_path = join_path(&pkg_dir, "lib.arcl");
        let manifest = format!(
            "package {{\n    name: {core_lit},\n    version: \"0.1.0\",\n    grants: [],\n    deps: [],\n}}\n"
        );
        let src = "pub type WallThickness = Length require self >= 1.0 mm\n";
        fs.write_atomic(&pkg_path, manifest.as_bytes())?;
        fs.write_atomic(&src_path, src.as_bytes())?;
        created.push(pkg_path);
        created.push(src_path);
    } else {
        let pkg_path = join_path(path, "package.arcl");
        let manifest = format!(
            "package {{\n    name: {pkg_lit},\n    version: \"0.1.0\",\n    grants: [],\n    deps: [],\n}}\n"
        );
        fs.write_atomic(&pkg_path, manifest.as_bytes())?;
        created.push(pkg_path);
        let src_name = if lib { "lib.arcl".to_owned() } else { format!("{pkg}.arcl") };
        let src_path = join_path(path, &src_name);
        let src = if lib {
            "pub type wall_thickness = length\n\npub fn hoop_ratio(p: pressure, r: length, t: length) -> pressure {\n    p * r / t\n}\n".to_owned()
        } else {
            "pub part Housing(\n    wall: length = 4 mm,\n    outer_dia: length = 80 mm,\n) {\n    require wall >= 2 mm, \"minimum wall thickness\"\n    require outer_dia > 2 * wall, \"positive inner bore\"\n}\n".to_owned()
        };
        fs.write_atomic(&src_path, src.as_bytes())?;
        created.push(src_path);
    }

    if global.format == OutputFormat::Json {
        let files_json: Vec<String> = created.iter().map(|p| json_escape(p)).collect();
        Ok(CliOutput::ok(format!(
            "{{\"ok\":true,\"engine\":\"arc\",\"verb\":\"new\",\"package\":{},\"files\":[{}]}}\n",
            json_escape(&pkg),
            files_json.join(",")
        )))
    } else {
        let mut out = format!("created package `{pkg}` (0.1.0)\n");
        for f in created {
            let _w = writeln!(&mut out, "  {f}");
        }
        Ok(CliOutput::ok(out))
    }
}

pub fn cmd_fmt(
    fs: &mut dyn Fs,
    paths: &[String],
    check: bool,
    global: &GlobalOpts,
) -> Result<CliOutput, DriveError> {
    let files = collect_arcl_files(fs, paths)?;
    if files.is_empty() {
        return Err(DriveError::MissingFile("no .arcl files to format".to_owned()));
    }
    let mut drifted = Vec::new();
    let mut formatted = Vec::new();
    for file in &files {
        let source = read_utf8(fs, file)?;
        let parsed = parse(&source);
        if let Some(first) = parsed.errors.first() {
            return Err(DriveError::Syntax(format!("{file}: {}", first.message)));
        }
        let canon = format_file(&parsed.file);
        if canon != source {
            if check {
                drifted.push(file.clone());
            } else {
                fs.write_atomic(file, canon.as_bytes())?;
                formatted.push(file.clone());
            }
        }
    }
    let failed = check && !drifted.is_empty();
    if global.format == OutputFormat::Json {
        let changed: Vec<String> = if check { &drifted } else { &formatted }
            .iter()
            .map(|p| json_escape(p))
            .collect();
        let json = format!(
            "{{\"ok\":{},\"engine\":\"arc\",\"verb\":\"fmt\",\"check\":{},\"files\":[{}]}}\n",
            !failed,
            check,
            changed.join(",")
        );
        return Ok(CliOutput::fail(if failed { EXIT_FAIL } else { 0 }, json, String::new()));
    }
    if failed {
        let mut msg = String::from("formatting drift detected:\n");
        for f in drifted {
            let _w = writeln!(&mut msg, "  {f}");
        }
        return Ok(CliOutput::fail(EXIT_FAIL, String::new(), msg));
    }
    let count = formatted.len();
    Ok(CliOutput::ok(if check {
        format!("fmt check ok ({} files)\n", files.len())
    } else {
        format!("formatted {count} of {} files\n", files.len())
    }))
}

fn solved(fs: &dyn Fs, path: &str) -> Result<Option<Machine>, DriveError> {
    match machine(path, &|file| read_utf8(fs, file).ok(), None) {
        Ok(made) => Ok(Some(made)),
        Err(MachineError::Empty(_)) => Ok(None),
        Err(err) => Err(arc_paper::PaperError::from(err).into()),
    }
}

pub fn cmd_link(
    fs: &mut dyn Fs,
    unit_paths: &[String],
    out_path: Option<&str>,
    global: &GlobalOpts,
) -> Result<CliOutput, DriveError> {
    let mut unit_buffers: Vec<Vec<u8>> = Vec::with_capacity(unit_paths.len());
    for path in unit_paths {
        if path.ends_with(".air") {
            let bytes = read_bytes(fs, path)?;
            let _digest = verify_file_digest(&bytes)?;
            unit_buffers.push(bytes);
        } else {
            let source = read_utf8(fs, path)?;
            let pkg = pkg_name_from_path(path);
            let unit = compile_unit(&pkg, SemVer::new(0, 1, 0), &[(path.as_str(), source.as_str())])?;
            unit_buffers.push(unit.packet.bytes.clone());
        }
    }
    let refs: Vec<&[u8]> = unit_buffers.iter().map(Vec::as_slice).collect();
    let policy = WorkspacePolicy::default();
    let solved = match unit_paths {
        [only] if !only.ends_with(".air") => solved(fs, only)?,
        _ => None,
    };
    let linked = link_machine(&refs, &policy, solved.as_ref().map(Machine::pack))?;
    let world_hex = linked.world_digest.to_string();

    if let Some(dest) = out_path {
        fs.write_atomic(dest, &linked.packet.bytes)?;
    }

    if global.format == OutputFormat::Json {
        let json = format!(
            "{{\"ok\":true,\"engine\":\"arc\",\"verb\":\"build\",\"world_digest\":{},\"packages\":{},\"ports\":{},\"nets\":{},\"folded_duplicates\":{},\"warnings\":[],\"errors\":[]}}\n",
            json_escape(&world_hex),
            linked.metrics.packages,
            linked.metrics.total_ports,
            linked.metrics.conservation_nets,
            linked.metrics.folded_duplicates,
        );
        return Ok(CliOutput::ok(json));
    }
    let mut text = format!(
        "linked {} unit(s): world_digest={world_hex}\n  ports={} nets={} folded_duplicates={}\n",
        linked.metrics.packages,
        linked.metrics.total_ports,
        linked.metrics.conservation_nets,
        linked.metrics.folded_duplicates,
    );
    let _w = match &solved {
        Some(made) => writeln!(&mut text, "  machine={} part(s)", made.bodies.len()),
        None => writeln!(&mut text, "  no machine: one design with a solid gives one"),
    };
    if let Some(dest) = out_path {
        let _w = writeln!(&mut text, "  wrote {dest} ({} bytes)", linked.packet.bytes.len());
    }
    Ok(CliOutput::ok(text))
}

pub fn format_error_output(err: &DriveError, global: &GlobalOpts) -> CliOutput {
    format_error_for_verb(err, global, "")
}

pub fn format_error_for_verb(err: &DriveError, global: &GlobalOpts, verb: &str) -> CliOutput {
    let exit_code = err.exit_code();
    let msg = err.to_string();
    if global.format == OutputFormat::Json {
        let payload = err_envelope(exit_code, err.code(), verb, &msg, &err.hint(verb));
        CliOutput::fail(exit_code, String::new(), payload)
    } else {
        CliOutput::fail(exit_code, String::new(), format!("error: {msg}\n"))
    }
}
