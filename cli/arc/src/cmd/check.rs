use std::collections::BTreeMap;
use std::fmt::Write as _;

use arc_compiler::air::SemVer;
use arc_compiler::check::{CheckError, CompiledUnit, compile_unit, faults, layer_gaps};
use arc_compiler::lint::{LintConfig, LintReport};
use arc_compiler::syntax::parse;
use arc_sys::fs::Fs;

use crate::args::{FixArgs, GlobalOpts};
use crate::cmd::findings::{Findings, apply_fixes};
use crate::error::{DriveError, EXIT_FAIL};
use crate::files::{
    collect_arcl_files, is_manifest_file, join_path, norm_rel_path, pkg_name_from_path,
    read_source_with_embedded, read_utf8,
};
use crate::guide::explain_code;
use crate::render::{CliOutput, OutputFormat, json_escape};

fn parent_dir(path: &str) -> &str {
    match path.rsplit_once('/') {
        Some(("", _)) => "/",
        Some((dir, _)) => dir,
        None => ".",
    }
}

fn dir_pkg_name(dir: &str, fallback: &str) -> String {
    if dir == "." || dir == "/" || dir.is_empty() {
        pkg_name_from_path(fallback)
    } else {
        pkg_name_from_path(dir)
    }
}

fn package_root(fs: &dyn Fs, target: &str) -> String {
    let mut dir = parent_dir(target).to_owned();
    for _ in 0..8 {
        let manifest = join_path(&dir, "package.arcl");
        if fs.exists(&manifest).unwrap_or(false) {
            return dir;
        }
        if dir == "." || dir == "/" || dir.is_empty() {
            break;
        }
        dir = parent_dir(&dir).to_owned();
    }
    parent_dir(target).to_owned()
}

fn collect_sibling_files(fs: &dyn Fs, target: &str, all_inputs: &[String]) -> Vec<String> {
    let root = package_root(fs, target);
    let target_norm = norm_rel_path(target);
    let root_norm = norm_rel_path(&root);
    let mut siblings = Vec::new();
    for item in all_inputs {
        if norm_rel_path(item) != target_norm
            && norm_rel_path(parent_dir(item)) == root_norm
            && !is_manifest_file(item, "package.arcl")
            && !is_manifest_file(item, "workspace.arcl")
        {
            siblings.push(item.clone());
        }
    }
    if let Ok(found) = collect_arcl_files(fs, &[root]) {
        for child in found {
            if norm_rel_path(&child) != target_norm
                && !is_manifest_file(&child, "package.arcl")
                && !is_manifest_file(&child, "workspace.arcl")
            {
                siblings.push(child);
            }
        }
    }
    siblings.sort_by(|a, b| norm_rel_path(a).cmp(norm_rel_path(b)));
    siblings.dedup_by(|a, b| norm_rel_path(a) == norm_rel_path(b));
    siblings
}

fn try_compile_with_siblings(
    fs: &dyn Fs,
    pkg: &str,
    file: &str,
    source: &str,
    all_inputs: &[String],
) -> Option<(CompiledUnit, usize)> {
    let sibling_paths = collect_sibling_files(fs, file, all_inputs);
    if sibling_paths.is_empty() {
        return None;
    }
    let mut loaded: Vec<(String, String)> = Vec::with_capacity(sibling_paths.len());
    for sib in sibling_paths {
        let Ok(sib_src) = read_utf8(fs, &sib) else {
            continue;
        };
        if parse(&sib_src).errors.is_empty() {
            loaded.push((sib, sib_src));
        }
    }
    if loaded.is_empty() {
        return None;
    }
    let mut sources: Vec<(&str, &str)> = Vec::with_capacity(loaded.len().saturating_add(1));
    sources.push((file, source));
    for (p, s) in &loaded {
        sources.push((p.as_str(), s.as_str()));
    }
    compile_unit(pkg, SemVer::new(0, 1, 0), &sources)
        .ok()
        .map(|unit| (unit, loaded.len()))
}

fn located(file: &str, source: &str, fault: &CheckError) -> String {
    let code = if matches!(fault, CheckError::MissingLayer { .. }) { "LAYER" } else { "CHECK" };
    let (line, col) = fault.span().map_or((1, 1), |span| span.line_col(source));
    format!("{file}:{line}:{col}: error[{code}]: {fault}")
}

fn faults_of(fs: &dyn Fs, file: &str) -> Vec<CheckError> {
    let read = |path: &str| read_source_with_embedded(fs, path);
    let mut found = faults(file, &read, &arc_std::home);
    found.extend(layer_gaps(file, &read));
    found
}

pub(crate) fn compile_file(fs: &dyn Fs, pkg: &str, file: &str, source: &str) -> Result<CompiledUnit, DriveError> {
    let refused = |found: &[CheckError]| {
        let lines: Vec<String> = found.iter().map(|one| located(file, source, one)).collect();
        DriveError::Refused(lines.join("\n"))
    };
    let found = faults_of(fs, file);
    if !found.is_empty() {
        return Err(refused(&found));
    }
    compile_unit(pkg, SemVer::new(0, 1, 0), &[(file, source)]).map_err(|err| refused(&[err]))
}

struct CheckState<'a> {
    global: &'a GlobalOpts,
    lint_cfg: LintConfig,
    failed: bool,
    findings: Findings,
    entries_json: Vec<String>,
    out: String,
    errs: String,
}

impl<'a> CheckState<'a> {
    fn new(strict_release: bool, global: &'a GlobalOpts) -> Self {
        let lint_cfg = if strict_release {
            LintConfig::strict_release()
        } else {
            LintConfig::new()
        };
        Self {
            global,
            lint_cfg,
            failed: false,
            findings: Findings::default(),
            entries_json: Vec::new(),
            out: String::new(),
            errs: String::new(),
        }
    }

    fn lint(&mut self, file: &str, source: &str) -> LintReport {
        let report = self.findings.add(file, source, &self.lint_cfg, self.global, &mut self.out, &mut self.errs);
        if report.has_errors() {
            self.failed = true;
        }
        report
    }

    fn record_unit(&mut self, file: &str, pkg: &str, unit: &CompiledUnit, lint_rep: &LintReport, siblings: usize) {
        let seal_hex = unit.seal_id.to_string();
        let body_hex = unit.body_id.to_string();
        let file_hex = unit.file_digest.to_string();
        if self.global.format == OutputFormat::Json {
            let sib_field = if siblings > 0 {
                format!(",\"siblings\":{siblings}")
            } else {
                String::new()
            };
            self.entries_json.push(format!(
                "{{\"file\":{},\"ok\":{},\"package\":{},\"air_version\":\"0.1.0\",\"seal_id\":{},\"body_id\":{},\"file_digest\":{},\"symbols\":{},\"parts\":{},\"ports\":{},\"lint_errors\":{},\"lint_warnings\":{}{sib_field}}}",
                json_escape(file),
                !lint_rep.has_errors(),
                json_escape(pkg),
                json_escape(&seal_hex),
                json_escape(&body_hex),
                json_escape(&file_hex),
                unit.checked.symbols.len(),
                unit.checked.parts.len(),
                unit.checked.ports.len(),
                lint_rep.error_count,
                lint_rep.warning_count,
            ));
        } else if !self.global.quiet {
            let sib_note = if siblings > 0 {
                format!(", +{siblings} sibling(s)")
            } else {
                String::new()
            };
            let _w = writeln!(
                &mut self.out,
                "ok {file} (air 0.1.0, seal {}, body {}, {} parts, {} ports, {} lint warnings{sib_note})",
                seal_hex.get(..12).unwrap_or(&seal_hex),
                body_hex.get(..12).unwrap_or(&body_hex),
                unit.checked.parts.len(),
                unit.checked.ports.len(),
                lint_rep.warning_count,
            );
        }
    }

    fn has_faults(&mut self, fs: &dyn Fs, file: &str, source: &str) -> bool {
        let found = faults_of(fs, file);
        for fault in &found {
            self.report(file, source, fault);
        }
        self.failed |= !found.is_empty();
        !found.is_empty()
    }

    fn report(&mut self, file: &str, source: &str, fault: &CheckError) {
        self.failed = true;
        let _w = writeln!(&mut self.errs, "{}", located(file, source, fault));
        if self.global.format == OutputFormat::Json {
            let (line, col) = fault.span().map_or((1, 1), |span| span.line_col(source));
            self.entries_json.push(format!(
                "{{\"file\":{},\"ok\":false,\"line\":{line},\"col\":{col},\"error\":{}}}",
                json_escape(file),
                json_escape(&fault.to_string())
            ));
        }
    }

    fn check_package_group(
        &mut self,
        fs: &dyn Fs,
        dir: &str,
        group: &[String],
    ) -> Result<(), DriveError> {
        let mut loaded: Vec<(String, String)> = Vec::with_capacity(group.len());
        let mut parse_failed = false;
        let mut total_parse_errors = 0_usize;
        for file in group {
            let source = read_utf8(fs, file)?;
            let parsed = parse(&source);
            if !parsed.errors.is_empty() {
                parse_failed = true;
                self.failed = true;
                total_parse_errors = total_parse_errors.saturating_add(parsed.errors.len());
                for e in &parsed.errors {
                    let (line, col) = e.span.line_col(&source);
                    let _w = writeln!(
                        &mut self.errs,
                        "{file}:{line}:{col}: error[PARSE]: {}",
                        e.message
                    );
                }
            }
            let _ = parsed.errors.is_empty() && self.has_faults(fs, file, &source);
            loaded.push((file.clone(), source));
        }
        let (mut lint_errors, mut lint_warnings) = (0_usize, 0_usize);
        for (file, source) in &loaded {
            let rep = self.lint(file, source);
            lint_errors = lint_errors.saturating_add(rep.error_count);
            lint_warnings = lint_warnings.saturating_add(rep.warning_count);
        }
        if parse_failed {
            if self.global.format == OutputFormat::Json {
                let files_json: Vec<String> = group.iter().map(|p| json_escape(p)).collect();
                self.entries_json.push(format!(
                    "{{\"file\":{},\"files\":[{}],\"package_check\":true,\"ok\":false,\"parse_errors\":{total_parse_errors}}}",
                    json_escape(dir),
                    files_json.join(",")
                ));
            }
            return Ok(());
        }
        let first = group.first().map(String::as_str).unwrap_or(dir);
        let pkg = dir_pkg_name(dir, first);
        let refs: Vec<(&str, &str)> = loaded
            .iter()
            .map(|(p, s)| (p.as_str(), s.as_str()))
            .collect();
        match compile_unit(&pkg, SemVer::new(0, 1, 0), &refs) {
            Ok(unit) => {
                let seal_hex = unit.seal_id.to_string();
                let body_hex = unit.body_id.to_string();
                let file_hex = unit.file_digest.to_string();
                if self.global.format == OutputFormat::Json {
                    let files_json: Vec<String> = group.iter().map(|p| json_escape(p)).collect();
                    self.entries_json.push(format!(
                        "{{\"file\":{},\"files\":[{}],\"package_check\":true,\"ok\":{},\"package\":{},\"air_version\":\"0.1.0\",\"seal_id\":{},\"body_id\":{},\"file_digest\":{},\"symbols\":{},\"parts\":{},\"ports\":{},\"lint_errors\":{lint_errors},\"lint_warnings\":{lint_warnings}}}",
                        json_escape(dir),
                        files_json.join(","),
                        lint_errors == 0,
                        json_escape(&pkg),
                        json_escape(&seal_hex),
                        json_escape(&body_hex),
                        json_escape(&file_hex),
                        unit.checked.symbols.len(),
                        unit.checked.parts.len(),
                        unit.checked.ports.len(),
                    ));
                } else if !self.global.quiet {
                    let _w = writeln!(
                        &mut self.out,
                        "ok package {dir} ({} files, air 0.1.0, seal {}, body {}, {} parts, {} ports, {lint_warnings} lint warnings)",
                        group.len(),
                        seal_hex.get(..12).unwrap_or(&seal_hex),
                        body_hex.get(..12).unwrap_or(&body_hex),
                        unit.checked.parts.len(),
                        unit.checked.ports.len(),
                    );
                }
            }
            Err(err) => {
                self.failed = true;
                let _w = writeln!(&mut self.errs, "{dir}: error[CHECK]: {err}");
                if self.global.format == OutputFormat::Json {
                    let files_json: Vec<String> = group.iter().map(|p| json_escape(p)).collect();
                    self.entries_json.push(format!(
                        "{{\"file\":{},\"files\":[{}],\"package_check\":true,\"ok\":false,\"error\":{}}}",
                        json_escape(dir),
                        files_json.join(","),
                        json_escape(&err.to_string())
                    ));
                }
            }
        }
        Ok(())
    }

    fn finish(
        mut self,
        fs: &dyn Fs,
        ratchet: Option<&str>,
        fixes: &[String],
    ) -> Result<CliOutput, DriveError> {
        let ratchet_ok = match ratchet {
            Some(path) => self.findings.within(fs, path)?,
            None => true,
        };
        self.failed |= !ratchet_ok;
        let (errors, warnings) = (self.findings.errors, self.findings.warnings);
        let code = if self.failed { EXIT_FAIL } else { 0 };
        if self.global.format == OutputFormat::Json {
            let json = format!(
                "{{\"ok\":{},\"units\":[{}],\"errors\":{errors},\"warnings\":{warnings},\"ratchet_ok\":{ratchet_ok},\"findings\":[{}],\"fixes\":[{}]}}\n",
                !self.failed,
                self.entries_json.join(","),
                self.findings.json.join(","),
                fixes.join(",")
            );
            return Ok(CliOutput::fail(code, json, self.errs));
        }
        if ratchet.is_some() {
            let _w = writeln!(&mut self.out, "ratchet: {}", if ratchet_ok { "pass" } else { "regressed" });
        }
        if errors > 0 || warnings > 0 {
            let _w = writeln!(&mut self.out, "check summary: {errors} errors, {warnings} warnings");
        }
        Ok(CliOutput::fail(code, self.out, self.errs))
    }
}

#[derive(Debug)]
pub struct CheckOpts<'a> {
    pub paths: &'a [String],
    pub strict_release: bool,
    pub package_check: bool,
    pub explain: Option<&'a str>,
    pub ratchet: Option<&'a str>,
    pub fix: Option<&'a FixArgs>,
}

pub fn cmd_check(
    fs: &mut dyn Fs,
    opts: CheckOpts<'_>,
    global: &GlobalOpts,
) -> Result<CliOutput, DriveError> {
    let CheckOpts { paths, strict_release, package_check, explain, ratchet, fix } = opts;
    if let Some(code) = explain {
        let text = explain_code(code)?;
        if global.format == OutputFormat::Json {
            return Ok(CliOutput::ok(format!(
                "{{\"ok\":true,\"code\":{},\"explanation\":{}}}\n",
                json_escape(code),
                json_escape(text)
            )));
        }
        return Ok(CliOutput::ok(format!("{text}\n")));
    }

    let files = collect_arcl_files(fs, paths)?;
    if files.is_empty() {
        return Err(DriveError::MissingFile("no .arcl files to check".to_owned()));
    }

    let fixed = match fix {
        Some(fix) => Some(apply_fixes(fs, &files, fix)?),
        None => None,
    };
    let fixes = fixed.as_ref().map_or_else(Vec::new, |f| f.json.clone());

    let mut state = CheckState::new(strict_release, global);
    if global.format != OutputFormat::Json
        && let Some(done) = &fixed
    {
        state.out.push_str(&done.text);
    }
    if package_check {
        let mut groups: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for file in &files {
            groups
                .entry(norm_rel_path(parent_dir(file)).to_owned())
                .or_default()
                .push(file.clone());
        }
        for (dir, group) in &groups {
            state.check_package_group(fs, dir, group)?;
        }
        return state.finish(fs, ratchet, &fixes);
    }

    for file in &files {
        let source = read_utf8(fs, file)?;
        let parsed = parse(&source);
        let lint = state.lint(file, &source);
        if !parsed.errors.is_empty() {
            state.failed = true;
            for e in &parsed.errors {
                let (line, col) = e.span.line_col(&source);
                let _w = writeln!(
                    &mut state.errs,
                    "{file}:{line}:{col}: error[PARSE]: {}",
                    e.message
                );
            }
            if global.format == OutputFormat::Json {
                state.entries_json.push(format!(
                    "{{\"file\":{},\"ok\":false,\"parse_errors\":{}}}",
                    json_escape(file),
                    parsed.errors.len()
                ));
            }
            continue;
        }
        if state.has_faults(fs, file, &source) {
            continue;
        }
        let pkg = pkg_name_from_path(file);
        match compile_unit(&pkg, SemVer::new(0, 1, 0), &[(file.as_str(), source.as_str())]) {
            Ok(unit) => state.record_unit(file, &pkg, &unit, &lint, 0),
            Err(err) => {
                if matches!(err, CheckError::UnresolvedSymbol { .. })
                    && let Some((unit, sib_count)) =
                        try_compile_with_siblings(fs, &pkg, file, &source, &files)
                {
                    state.record_unit(file, &pkg, &unit, &lint, sib_count);
                    continue;
                }
                state.report(file, &source, &err);
            }
        }
    }

    state.finish(fs, ratchet, &fixes)
}
