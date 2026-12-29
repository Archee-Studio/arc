use std::fmt::Write as _;

use arc_compiler::air::{SemVer, decode_unit_hot, verify_file_digest};
use arc_compiler::check::compile_unit;
use arc_compiler::link::{WorkspacePolicy, diff_interfaces, link_units};
use arc_compiler::lint::{LintConfig, LintRuleId, RatchetBudget, compare_ratchet, lint_named_file};
use arc_compiler::syntax::{format_file, parse};
use arc_sys::fs::Fs;
use arc_sys::io::Severity;

use crate::args::GlobalOpts;
pub use crate::cmd::check::cmd_check;
use crate::error::{DriveError, EXIT_FAIL};
use crate::files::{collect_arcl_files, join_path, pkg_name_from_path, read_bytes, read_utf8};
use crate::render::{CliOutput, OutputFormat, err_json, json_escape};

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
            "arcl 0.1.0\n\nworkspace {ws_ident} {{\n    name: {pkg_lit},\n    version: \"0.1.0\",\n    grants: [],\n    members: [\"core\"],\n}}\n"
        );
        fs.write_atomic(&ws_path, ws.as_bytes())?;
        created.push(ws_path);
        let pkg_dir = join_path(path, "core");
        let pkg_path = join_path(&pkg_dir, "package.arcl");
        let src_path = join_path(&pkg_dir, "lib.arcl");
        let manifest = format!(
            "arcl 0.1.0\n\npackage {{\n    name: {core_lit},\n    version: \"0.1.0\",\n    grants: [],\n    deps: [],\n}}\n"
        );
        let src = "arcl 0.1.0\n\npub type WallThickness = Length where self >= 1.0 mm\n";
        fs.write_atomic(&pkg_path, manifest.as_bytes())?;
        fs.write_atomic(&src_path, src.as_bytes())?;
        created.push(pkg_path);
        created.push(src_path);
    } else {
        let pkg_path = join_path(path, "package.arcl");
        let manifest = format!(
            "arcl 0.1.0\n\npackage {{\n    name: {pkg_lit},\n    version: \"0.1.0\",\n    grants: [],\n    deps: [],\n}}\n"
        );
        fs.write_atomic(&pkg_path, manifest.as_bytes())?;
        created.push(pkg_path);
        let src_name = if lib { "lib.arcl".to_owned() } else { format!("{pkg}.arcl") };
        let src_path = join_path(path, &src_name);
        let src = if lib {
            "arcl 0.1.0\n\npub type wall_thickness = length\n\npub fn hoop_ratio(p: pressure, r: length, t: length) -> pressure {\n    p * r / t\n}\n".to_owned()
        } else {
            "arcl 0.1.0\n\npub part Housing(\n    wall: length = 4 mm given \"initial wall target\",\n    outer_dia: length = 80 mm given \"envelope limit\",\n) {\n    invariant wall >= 2 mm, \"minimum wall thickness\"\n    invariant outer_dia > 2 * wall, \"positive inner bore\"\n}\n".to_owned()
        };
        fs.write_atomic(&src_path, src.as_bytes())?;
        created.push(src_path);
    }

    if global.format == OutputFormat::Json {
        let files_json: Vec<String> = created.iter().map(|p| json_escape(p)).collect();
        Ok(CliOutput::ok(format!(
            "{{\"ok\":true,\"package\":{},\"files\":[{}]}}\n",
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
            "{{\"ok\":{},\"check\":{},\"files\":[{}]}}\n",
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

pub fn cmd_lint(
    fs: &dyn Fs,
    paths: &[String],
    strict_release: bool,
    ratchet_path: Option<&str>,
    global: &GlobalOpts,
) -> Result<CliOutput, DriveError> {
    let files = collect_arcl_files(fs, paths)?;
    if files.is_empty() {
        return Err(DriveError::MissingFile("no .arcl files to lint".to_owned()));
    }
    let cfg = if strict_release {
        LintConfig::strict_release()
    } else {
        LintConfig::new()
    };

    let mut total_errors = 0_usize;
    let mut total_warnings = 0_usize;
    let mut total_counts = [0_usize; 8];
    let mut findings_json = Vec::new();
    let mut out = String::new();
    let mut last_report = None;

    for file in &files {
        let source = read_utf8(fs, file)?;
        let report = lint_named_file(file, &source, &cfg);
        total_errors = total_errors.saturating_add(report.error_count);
        total_errors = total_errors.saturating_add(report.parse_error_count);
        total_warnings = total_warnings.saturating_add(report.warning_count);
        if report.parse_error_count > 0 && global.format != OutputFormat::Json {
            let _w = writeln!(&mut out, "{file}: error[PARSE]: {} syntax error(s)", report.parse_error_count);
        }
        for (slot, src) in total_counts.iter_mut().zip(report.counts.iter()) {
            *slot = slot.saturating_add(*src);
        }
        for finding in &report.findings {
            let sev = match finding.diagnostic.severity {
                Severity::Error => "error",
                Severity::Warning => "warning",
                Severity::Note => "note",
                Severity::Help => "help",
            };
            if global.format == OutputFormat::Json {
                let (line, col) = finding.diagnostic.span.as_ref().map_or((0, 0), |s| (s.line, s.col));
                findings_json.push(format!(
                    "{{\"file\":{},\"line\":{line},\"col\":{col},\"rule\":{},\"severity\":{},\"message\":{}}}",
                    json_escape(file),
                    json_escape(finding.rule.code()),
                    json_escape(sev),
                    json_escape(&finding.diagnostic.message)
                ));
            } else {
                let _w = writeln!(
                    &mut out,
                    "{file}: {sev}[{}]: {}",
                    finding.rule.code(),
                    finding.diagnostic.message
                );
            }
        }
        last_report = Some(report);
    }

    let mut ratchet_ok = true;
    if let Some(rp) = ratchet_path {
        let raw = read_utf8(fs, rp)?;
        let budget = parse_ratchet_budget(&raw)?;
        let mut combined = last_report.unwrap_or_default();
        combined.counts = total_counts;
        combined.error_count = total_errors;
        combined.warning_count = total_warnings;
        let verdict = compare_ratchet(&budget, &RatchetBudget::from_report(&combined));
        ratchet_ok = verdict.is_pass();
        if global.format != OutputFormat::Json {
            let _w = writeln!(&mut out, "ratchet: {}", if ratchet_ok { "pass" } else { "regressed" });
        }
    }

    let failed = total_errors > 0 || !ratchet_ok;
    if global.format == OutputFormat::Json {
        let json = format!(
            "{{\"ok\":{},\"errors\":{total_errors},\"warnings\":{total_warnings},\"ratchet_ok\":{ratchet_ok},\"findings\":[{}]}}\n",
            !failed,
            findings_json.join(",")
        );
        return Ok(CliOutput::fail(if failed { EXIT_FAIL } else { 0 }, json, String::new()));
    }
    let _w = writeln!(&mut out, "lint summary: {total_errors} errors, {total_warnings} warnings");
    Ok(CliOutput::fail(if failed { EXIT_FAIL } else { 0 }, out, String::new()))
}

fn parse_ratchet_budget(raw: &str) -> Result<RatchetBudget, DriveError> {
    let mut budget = RatchetBudget::zero();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Some((k, v)) = trimmed.split_once('=') else {
            return Err(DriveError::Usage(format!("invalid ratchet line `{trimmed}`")));
        };
        let count = v.trim().parse::<usize>().map_err(|err| {
            DriveError::Usage(format!("invalid ratchet value `{v}`: {err}"))
        })?;
        let key = k.trim();
        if key == "errors" {
            budget.total_errors = count;
        } else if key == "warnings" {
            budget.total_warnings = count;
        } else {
            budget = budget.with_rule_count(LintRuleId::from_code(key)?, count);
        }
    }
    Ok(budget)
}

pub fn cmd_link(
    fs: &mut dyn Fs,
    unit_paths: &[String],
    out_path: Option<&str>,
    eco_path: Option<&str>,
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
    let linked = link_units(&refs, &policy)?;
    let world_hex = linked.world_digest.to_string();

    if let Some(dest) = out_path {
        fs.write_atomic(dest, &linked.packet.bytes)?;
    }

    let eco_summary = if let (Some(old_file), Some(first_buf)) = (eco_path, unit_buffers.first()) {
        let old_bytes = read_bytes(fs, old_file)?;
        let old_unit = decode_unit_hot(&old_bytes)?;
        let new_unit = decode_unit_hot(first_buf)?;
        let report = diff_interfaces(&old_unit.interface, &new_unit.interface, old_unit.seal_id, new_unit.seal_id);
        Some(format!("{:?} ({} changes)", report.impact, report.changes.len()))
    } else {
        None
    };

    if global.format == OutputFormat::Json {
        let eco_json = eco_summary
            .as_deref()
            .map_or_else(|| "null".to_owned(), json_escape);
        let json = format!(
            "{{\"ok\":true,\"world_digest\":{},\"packages\":{},\"ports\":{},\"nets\":{},\"folded_duplicates\":{},\"eco\":{eco_json}}}\n",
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
    if let Some(dest) = out_path {
        let _w = writeln!(&mut text, "  wrote {dest} ({} bytes)", linked.packet.bytes.len());
    }
    if let Some(eco) = eco_summary {
        let _w = writeln!(&mut text, "  eco: {eco}");
    }
    Ok(CliOutput::ok(text))
}

pub fn format_error_output(err: &DriveError, global: &GlobalOpts) -> CliOutput {
    let code = err.exit_code();
    let msg = err.to_string();
    if global.format == OutputFormat::Json {
        CliOutput::fail(code, err_json(code, &msg), String::new())
    } else {
        CliOutput::fail(code, String::new(), format!("error: {msg}\n"))
    }
}
