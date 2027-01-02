use std::collections::BTreeMap;
use std::fmt::Write as _;

use arc_compiler::air::SemVer;
use arc_compiler::check::{CheckError, CompiledUnit, compile_unit, stands_alone};
use arc_compiler::lint::{LintConfig, LintReport, unsourced};
use arc_compiler::syntax::parse;
use arc_sys::fs::Fs;

use arc_compiler::eval::FeaAnswer;
use crate::args::{FixArgs, GlobalOpts};
use crate::cmd::findings::{Findings, apply_fixes};
use crate::cmd::test::fea_answers;
use crate::cmd::test::solid::{SolidOpts, check_geometry};
pub(crate) use crate::cmd::verdict::compile_file;
use crate::cmd::verdict::{FastCheck, Verdict, evaluate_fast, faults_of, located, parent_dir, verdict};
use crate::error::{DriveError, EXIT_FAIL};
use crate::files::{collect_arcl_files, norm_rel_path, pkg_name_from_path, read_utf8};
use crate::guide::explain_code;
use crate::render::{CliOutput, OutputFormat, envelope_json, json_escape, paginate, revision_of, toon_kv};

fn dir_pkg_name(dir: &str, fallback: &str) -> String {
    if dir == "." || dir == "/" || dir.is_empty() {
        pkg_name_from_path(fallback)
    } else {
        pkg_name_from_path(dir)
    }
}

struct CheckState<'a> {
    global: &'a GlobalOpts,
    lint_cfg: LintConfig,
    failed: bool,
    bare: usize,
    faults: usize,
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
            bare: 0,
            faults: 0,
            findings: Findings::default(),
            entries_json: Vec::new(),
            out: String::new(),
            errs: String::new(),
        }
    }

    fn lint(&mut self, file: &str, source: &str) -> LintReport {
        self.bare = self.bare.saturating_add(unsourced(&parse(source).file).len());
        let report = self.findings.add(file, source, &self.lint_cfg, self.global, &mut self.out, &mut self.errs);
        if report.has_errors() {
            self.failed = true;
        }
        report
    }

    fn record_unit(
        &mut self,
        file: &str,
        source: &str,
        unit: &CompiledUnit,
        lint_rep: &LintReport,
        siblings: usize,
        checked: &FastCheck,
    ) {
        let powergraph = checked.powergraph.as_ref();
        let deferred = &checked.deferred;
        let pkg = pkg_name_from_path(file);
        let run = unit.checked.parts.is_empty() || stands_alone(file, source);
        let seal_hex = unit.seal_id.to_string();
        let body_hex = unit.body_id.to_string();
        let file_hex = unit.file_digest.to_string();
        if self.global.format == OutputFormat::Json {
            let sib_field = if siblings > 0 {
                format!(",\"siblings\":{siblings}")
            } else {
                String::new()
            };
            let pg_field = powergraph.filter(|p| !p.is_empty()).map_or_else(String::new, |p| {
                format!(",\"powergraph\":{}", p.summary_json())
            });
            let not_run_field = if deferred.is_empty() {
                String::new()
            } else {
                let items = deferred
                    .iter()
                    .map(|item| {
                        let (line, col) = item.fault.span().map_or((1, 1), |span| span.line_col(source));
                        format!(
                            "{{\"line\":{line},\"col\":{col},\"status\":\"not run\",\"message\":{}}}",
                            json_escape(&item.fault.to_string())
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(",");
                format!(",\"not_run\":[{items}]")
            };
            self.entries_json.push(format!(
                "{{\"file\":{},\"ok\":{},\"package\":{},\"air_version\":\"0.1.0\",\"seal_id\":{},\"body_id\":{},\"file_digest\":{},\"symbols\":{},\"parts\":{},\"ports\":{},\"lint_errors\":{},\"lint_warnings\":{},\"rules_run\":{run}{sib_field}{pg_field}{not_run_field}}}",
                json_escape(file),
                !lint_rep.has_errors(),
                json_escape(&pkg),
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
            let rules_note = if run { "" } else { ", rules not run: the part needs inputs" };
            let _w = writeln!(
                &mut self.out,
                "ok {file} (air 0.1.0, seal {}, body {}, {} parts, {} ports, {} lint warnings{sib_note}{rules_note})",
                seal_hex.get(..12).unwrap_or(&seal_hex),
                body_hex.get(..12).unwrap_or(&body_hex),
                unit.checked.parts.len(),
                unit.checked.ports.len(),
                lint_rep.warning_count,
            );
            for item in deferred {
                let (line, col) = item.fault.span().map_or((1, 1), |span| span.line_col(source));
                let _w = writeln!(
                    &mut self.out,
                    "  [not run] {file}:{line}:{col}: {}",
                    item.fault
                );
            }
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
        self.report_fast(file, source, fault, "check", "");
    }

    fn report_fast(&mut self, file: &str, source: &str, fault: &CheckError, kind: &str, hint: &str) {
        self.failed = true;
        self.faults = self.faults.saturating_add(1);
        let msg = fault.to_string();
        let _w = writeln!(&mut self.errs, "{}", located(file, source, fault));
        if self.global.format != OutputFormat::Json
            && !hint.is_empty()
            && matches!(kind, "require" | "powergraph")
        {
            let _w = writeln!(&mut self.errs, "  hint: {hint}");
        }
        if self.global.format == OutputFormat::Json {
            let (line, col) = fault.span().map_or((1, 1), |span| span.line_col(source));
            self.entries_json.push(format!(
                "{{\"file\":{},\"ok\":false,\"line\":{line},\"col\":{col},\"kind\":{},\"error\":{},\"message\":{},\"hint\":{}}}",
                json_escape(file),
                json_escape(kind),
                json_escape(&msg),
                json_escape(&msg),
                json_escape(hint),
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
                self.faults = self.faults.saturating_add(parsed.errors.len());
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
                self.faults = self.faults.saturating_add(1);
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
        opts: &CheckOpts<'_>,
        fixes: &[String],
        revision: Option<&str>,
    ) -> Result<CliOutput, DriveError> {
        let CheckOpts { ratchet, limit, offset, count_only, .. } = *opts;
        let ratchet_ok = match ratchet {
            Some(path) => self.findings.within(fs, path)?,
            None => true,
        };
        self.failed |= !ratchet_ok;
        let (errors, warnings) = (self.findings.errors.saturating_add(self.faults), self.findings.warnings);
        let code = if self.failed { EXIT_FAIL } else { 0 };
        let (findings_page, truncated) = paginate(
            &self.findings.json,
            offset,
            if count_only { Some(0) } else { limit },
        );
        if self.global.format == OutputFormat::Json {
            let warn_list: Vec<String> = Vec::new();
            let err_list: Vec<String> = if self.failed && !self.errs.is_empty() {
                self.errs.lines().filter(|l| !l.is_empty()).map(str::to_owned).collect()
            } else {
                Vec::new()
            };
            let body = format!(
                "{{\"units\":[{}],\"errors_count\":{errors},\"warnings_count\":{warnings},\"ratchet_ok\":{ratchet_ok},\"unsourced\":{},\"truncated\":{truncated},\"findings\":[{}],\"fixes\":[{}]}}",
                self.entries_json.join(","),
                self.bare,
                findings_page.join(","),
                fixes.join(",")
            );
            let extra = format!(
                "\"units\":[{}],\"error_count\":{errors},\"warning_count\":{warnings},\"ratchet_ok\":{ratchet_ok},\"unsourced\":{},\"truncated\":{truncated},\"findings\":[{}],\"fixes\":[{}]",
                self.entries_json.join(","),
                self.bare,
                findings_page.join(","),
                fixes.join(",")
            );
            return Ok(CliOutput::fail(
                code,
                envelope_json(!self.failed, "check", revision, &body, &warn_list, &err_list, &extra),
                self.errs,
            ));
        }
        if self.global.format == OutputFormat::Toon {
            let out = toon_kv(&[
                ("verb", "check".to_owned()),
                ("ok", (!self.failed).to_string()),
                ("errors", errors.to_string()),
                ("warnings", warnings.to_string()),
                ("unsourced", self.bare.to_string()),
                ("truncated", truncated.to_string()),
            ]);
            return Ok(CliOutput::fail(code, out, self.errs));
        }
        if ratchet.is_some() {
            let _w = writeln!(&mut self.out, "ratchet: {}", if ratchet_ok { "pass" } else { "regressed" });
        }
        if errors > 0 || warnings > 0 {
            let _w = writeln!(&mut self.out, "check summary: {errors} errors, {warnings} warnings");
        }
        if !self.global.quiet {
            let many = if self.bare == 1 { "number used by a require has" } else { "numbers used by a require have" };
            let _w = writeln!(&mut self.out, "{} {many} no source (arc show FILE lists them)", self.bare);
        }
        Ok(CliOutput::fail(code, self.out, self.errs))
    }
}

#[derive(Debug)]
pub struct CheckOpts<'a> {
    pub paths: &'a [String],
    pub strict_release: bool,
    pub package_check: bool,
    pub fea: bool,
    pub with: &'a [String],
    pub explain: Option<&'a str>,
    pub ratchet: Option<&'a str>,
    pub fix: Option<&'a FixArgs>,
    pub limit: Option<usize>,
    pub offset: usize,
    pub count_only: bool,
}

pub fn cmd_check(
    fs: &mut dyn Fs,
    opts: CheckOpts<'_>,
    global: &GlobalOpts,
) -> Result<CliOutput, DriveError> {
    let CheckOpts {
        paths,
        strict_release,
        package_check,
        fea,
        with: _,
        explain,
        ratchet: _,
        fix,
        limit: _,
        offset: _,
        count_only: _,
    } = opts;
    if let Some(code) = explain {
        let text = explain_code(code)?;
        if global.format == OutputFormat::Json {
            let data = format!(
                "{{\"code\":{},\"explanation\":{}}}",
                json_escape(code),
                json_escape(text)
            );
            let extra = format!("\"code\":{},\"explanation\":{}", json_escape(code), json_escape(text));
            return Ok(CliOutput::ok(envelope_json(true, "check", None, &data, &[], &[], &extra)));
        }
        return Ok(CliOutput::ok(format!("{text}\n")));
    }

    if let [only] = paths
        && crate::cmd::asset::is_asset_path(only)
    {
        return crate::cmd::asset::cmd_check_asset(fs, only, global);
    }
    let files = collect_arcl_files(fs, paths)?;
    if files.is_empty() {
        return Err(DriveError::MissingFile("no .arcl files to check".to_owned()));
    }
    let revision = match files.as_slice() {
        [only] => read_utf8(fs, only).ok().map(|s| revision_of(s.as_bytes())),
        _ => None,
    };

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
        return state.finish(fs, &opts, &fixes, revision.as_deref());
    }

    for file in &files {
        let source = read_utf8(fs, file)?;
        let lint = state.lint(file, &source);
        match verdict(fs, file, &source, &files) {
            Verdict::Unread(errors) => {
                state.failed = true;
                state.faults = state.faults.saturating_add(errors.len());
                for e in &errors {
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
                        errors.len()
                    ));
                }
            }
            Verdict::Refused(found) => {
                for fault in &found {
                    state.report(file, &source, fault);
                }
            }
            Verdict::Passed { unit, siblings } => {
                let fea_map: BTreeMap<String, Result<FeaAnswer, String>> = if fea && stands_alone(file, &source) {
                    let opts = SolidOpts { fea: true, clearance_mm: 0.0, max_bodies: None };
                    check_geometry(fs, file, opts, global)
                        .ok()
                        .map(|g| fea_answers(&g))
                        .unwrap_or_default()
                } else {
                    BTreeMap::new()
                };
                let checked = evaluate_fast(fs, file, &source, strict_release, &fea_map);
                for item in &checked.faults {
                    state.report_fast(file, &source, &item.fault, item.kind, &item.hint);
                }
                if !checked.faults.is_empty() {
                    continue;
                }
                state.record_unit(file, &source, &unit, &lint, siblings, &checked);
            }
        }
    }

    state.finish(fs, &opts, &fixes, revision.as_deref())
}
