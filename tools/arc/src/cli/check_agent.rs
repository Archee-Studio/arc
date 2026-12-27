use std::path::Path;

use arc_syntax::{DEFAULT_MAX_WIDTH, MachineFix, Source, parse};

use crate::Outcome;
use crate::body::clash::look_in;
use crate::cli::dispatch::params::{ResolvedParams, resolve as resolve_params};
use crate::cli::fmt::{FixMode, format_with_options};
use crate::folder::cache::laid;
use crate::folder::project::lint;
use crate::folder::record::{Cause, Problem};
use crate::show::owed::{Gap, Sheet};
use crate::show::steps::Yard;
use crate::verify::{Detail, Keep, Policy, Show, clash_fix, m6_patch, verify_with};

mod cad_check;
mod format;
use cad_check::{collect_cad_warnings, is_floating_problem, parse_brief_m6};
use format::{
    CheckDigest, FactsDigest, FixHint, LintItem, M6Digest, MAX_FAILS, MAX_FIXES, MAX_LINTS,
    MAX_OWED, MEND_CHARS, SAID_CHARS, clip, collect_facts, count_deprecations, format_json_capped,
    format_text, line_at,
};
#[cfg(test)]
use format::{MAX_BYTES, MAX_LINES};

#[derive(clap::Args)]
pub(super) struct Args {
    #[arg(help = "A .arcl file to check in one call")]
    pub(super) file: String,
    #[arg(
        long,
        help = "Print a compact agent digest: every failure in full, its fix, and what each sheet owes"
    )]
    pub(super) agent: bool,
    #[arg(long, help = "Print structured JSON digest")]
    pub(super) json: bool,
    #[arg(long, help = "Check this part instead of the main one")]
    pub(super) part: Option<String>,
    #[arg(
        long,
        value_name = "SPEC",
        allow_hyphen_values = true,
        help = "Override numeric inputs: k=v[,k2=v2], JSON file, or - (stdin)"
    )]
    pub(super) params: Option<String>,
    #[arg(long, help = "Rule files (.arql) to evaluate")]
    pub(super) rules: Vec<String>,
}

pub(crate) struct Request<'a> {
    pub(crate) file: &'a str,
    pub(crate) part: Option<&'a str>,
    pub(crate) params: Option<&'a str>,
    pub(crate) rules: &'a [String],
    pub(crate) json: bool,
    pub(crate) policy: Policy,
}

fn check_fmt(file: &str, raw: &str) -> bool {
    format_with_options(file, raw, DEFAULT_MAX_WIDTH, FixMode::Off)
        .is_ok_and(|formatted| formatted == raw)
}

fn fix_hint_from_machine(file_text: &str, target: &str, fix: &MachineFix) -> FixHint {
    let line = if fix.file == target {
        line_at(file_text, fix.start)
    } else {
        std::fs::read_to_string(&fix.file)
            .ok()
            .map_or(1, |text| line_at(&text, fix.start))
    };
    FixHint {
        path: format!("{}:{line}", fix.file),
        file: fix.file.clone(),
        line,
        title: clip(&fix.title, 72),
        replacement: clip(&fix.replacement, 72),
    }
}

fn collect_headroom(brief_text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut in_headroom = false;
    for line in brief_text.lines() {
        let trimmed = line.trim();
        if trimmed == "headroom:" {
            in_headroom = true;
            continue;
        }
        if in_headroom {
            if line.starts_with("  ") && !trimmed.is_empty() {
                out.push(clip(trimmed, 96));
            } else {
                break;
            }
        }
    }
    out.truncate(3);
    out
}

fn fallback_fix_hints(problems: &[Problem], fixes: &mut Vec<FixHint>) {
    for p in problems {
        if fixes.len() >= MAX_FIXES {
            break;
        }
        if p.cause == Cause::Clash && p.message.contains("are in the same place") {
            continue;
        }
        if p.fix.trim().is_empty()
            || fixes
                .iter()
                .any(|own| own.replacement == clip(&p.fix, MEND_CHARS))
        {
            continue;
        }
        fixes.push(FixHint {
            path: p.at.clone(),
            file: p.file.clone(),
            line: p.line,
            title: p.at.clone(),
            replacement: clip(&p.fix, MEND_CHARS),
        });
    }
}

fn owed_line(sheets: &[Sheet]) -> String {
    let owed: Vec<&Gap> = sheets.iter().flat_map(|sheet| &sheet.owed).collect();
    let owing = sheets.iter().filter(|sheet| !sheet.owed.is_empty()).count();
    match owed.first() {
        Some(_) => format!("{} owed on {owing} of {}", owed.len(), sheets.len()),
        None => "0 owed".to_owned(),
    }
}

fn owed_rows(sheets: &[Sheet]) -> Vec<String> {
    let mut rows: Vec<String> = Vec::new();
    let all = sheets
        .iter()
        .flat_map(|sheet| sheet.owed.iter().map(move |gap| (sheet, gap)));
    for (sheet, gap) in all {
        let row = clip(
            &format!("{}: {} -> {}", sheet.name, gap.what, gap.fix),
            SAID_CHARS,
        );
        if !rows.contains(&row) {
            rows.push(row);
        }
    }
    let more = rows.len().saturating_sub(MAX_OWED);
    if more > 0 {
        rows.truncate(MAX_OWED);
        rows.push(format!(
            "and {more} more, all under `sheets` in `arc verify FILE --json`"
        ));
    }
    rows
}

fn build_digest(req: &Request<'_>) -> Result<CheckDigest, String> {
    let path = Path::new(req.file);
    if !path.is_file() {
        return Err(format!("file not found: {}\n", req.file));
    }
    let resolved_params = resolve_params(req.params)?;
    let param_path = resolved_params.as_ref().map(ResolvedParams::as_str);
    let raw =
        std::fs::read_to_string(path).map_err(|err| format!("read {}: {err}\n", path.display()))?;
    let source = Source::new(req.file, raw.as_str());
    let (parsed, parse_reports) = parse(&source);
    let fmt_clean = parse_reports.is_empty() && check_fmt(req.file, &raw);
    let lint_findings = if parse_reports.is_empty() {
        lint(&source, &parsed)
    } else {
        Vec::new()
    };
    let mut lint_count = lint_findings.len();
    let mut fixes = Vec::new();
    let mut lints: Vec<LintItem> = lint_findings
        .into_iter()
        .take(MAX_LINTS)
        .map(|f| LintItem {
            line: f.line,
            at: clip(&f.at, 32),
            message: clip(&f.message, 72),
            fix: clip(&f.fix, 72),
        })
        .collect();
    for report in &parse_reports {
        for fix in &report.fixes {
            if fixes.len() < MAX_FIXES {
                fixes.push(fix_hint_from_machine(&raw, req.file, fix));
            }
        }
    }
    let policy = Policy {
        brief: true,
        headroom: true,
        ..req.policy
    };
    let show = Show {
        policy,
        json: false,
        only: &[],
        detail: Detail::Slim,
    };
    match verify_with(req.file, req.rules, req.part, show, param_path, Keep::Built) {
        Ok(verified) => {
            let headroom = collect_headroom(&verified.text);
            let brief_m6 = parse_brief_m6(&verified.text);
            let clash_count_from_failed = verified
                .failed
                .iter()
                .filter(|p| p.cause == Cause::Clash && p.message.contains("are in the same place"))
                .count();
            let float_count_from_failed = verified
                .failed
                .iter()
                .filter(|p| is_floating_problem(p))
                .count();
            let skipped = verified.unchecked;
            let mut later: Vec<FixHint> = Vec::new();
            let (
                checks_passed,
                checks_total,
                bodies,
                deprecations,
                floating,
                clashes,
                facts,
                m6,
                sheets,
            ) = match verified.built.as_ref() {
                Some((design, body_list)) => {
                    let cp = design.checks.iter().filter(|c| c.pass).count();
                    let ct = design.checks.len();
                    let deps = count_deprecations(design);
                    let cad_warnings = collect_cad_warnings(design);
                    lint_count += cad_warnings.len();
                    for warn in cad_warnings {
                        if lints.len() < MAX_LINTS {
                            lints.push(warn);
                        }
                    }
                    if clash_count_from_failed > 0 {
                        let yard = Yard::new(design, body_list);
                        let seen = look_in(design, body_list, &yard);
                        if let Some(lib) = verified.library.as_ref() {
                            for mfix in clash_fix::fixes_for_clashes(lib, &seen.clashes) {
                                later.push(fix_hint_from_machine(&raw, req.file, &mfix));
                            }
                        }
                    }
                    let facts = collect_facts(design, body_list);
                    let has_cad = design.root.fact("cad").is_some();
                    let laid = has_cad.then(|| {
                        verified
                            .laid
                            .clone()
                            .unwrap_or_else(|| laid::compose(design, body_list))
                    });
                    let m6_digest = brief_m6.unwrap_or_else(|| {
                        M6Digest::new(
                            laid.as_ref()
                                .map_or((0, 0, 0, 0), |laid| arc_cad::audit_m6(&laid.0).counts()),
                        )
                    });
                    if !m6_digest.clean
                        && let Some(laid) = &laid
                    {
                        let patches = m6_patch::audit_and_patch(&laid.0).patches;
                        let own = patches.iter().filter(|patch| patch.kind != "duplicate");
                        later.extend(own.take(2).map(|patch| FixHint {
                            path: clip(&patch.a, 36),
                            file: req.file.to_owned(),
                            line: 1,
                            title: clip(&format!("m6 {}: {}", patch.kind, patch.detail), 68),
                            replacement: clip(&patch.snippet, 80),
                        }));
                    }
                    let sheets = has_cad.then(|| owed_line(&verified.sheets));
                    (
                        cp,
                        ct,
                        body_list.len(),
                        deps,
                        float_count_from_failed,
                        clash_count_from_failed,
                        facts,
                        Some(m6_digest),
                        sheets,
                    )
                }
                None => (0, 0, 0, 0, 0, 0, FactsDigest::default(), None, None),
            };
            fallback_fix_hints(&verified.failed, &mut fixes);
            let room = MAX_FIXES.saturating_sub(fixes.len());
            fixes.extend(later.into_iter().take(room));
            let owed = if sheets.is_some() {
                owed_rows(&verified.sheets)
            } else {
                Vec::new()
            };
            let m6_collisions = m6.as_ref().map_or(0, |m| m.total);
            let failed: Vec<String> = verified
                .failed
                .iter()
                .take(MAX_FAILS)
                .map(|p| {
                    clip(
                        &format!("{}:{} {}: {}", p.file, p.line, p.at, p.message),
                        SAID_CHARS,
                    )
                })
                .collect();
            let next_fix = fixes
                .first()
                .map(|f| format!("{}:{} {} -> {}", f.file, f.line, f.title, f.replacement))
                .or_else(|| verified.failed.first().map(|p| clip(&p.fix, SAID_CHARS)))
                .or_else(|| (!fmt_clean).then(|| format!("run `arc fmt {}`", req.file)));
            let truncated = verified.failed.len() > MAX_FAILS || lint_count > MAX_LINTS;
            let pass = verified.pass;
            Ok(CheckDigest {
                pass,
                status: if pass { "PASS" } else { "FAIL" },
                file: req.file.to_owned(),
                fmt_clean,
                lint_count,
                lints,
                deprecations,
                verify_pass: verified.pass,
                checks_passed,
                checks_total,
                bodies,
                clashes,
                floating,
                skipped,
                m6_collisions,
                sheets,
                owed,
                facts,
                failed,
                fixes,
                headroom,
                m6,
                next_fix,
                truncated,
            })
        }
        Err(broken) => {
            let shown = broken.shown();
            let all_lines: Vec<&str> = shown
                .lines()
                .filter(|line| !line.trim().is_empty())
                .collect();
            let failed: Vec<String> = all_lines
                .iter()
                .take(MAX_FAILS)
                .map(|line| clip(line, SAID_CHARS))
                .collect();
            let next_fix = fixes
                .first()
                .map(|f| format!("{}:{} {} -> {}", f.file, f.line, f.title, f.replacement))
                .or_else(|| {
                    failed
                        .iter()
                        .find(|line| line.trim_start().starts_with("fix:"))
                        .cloned()
                });
            Ok(CheckDigest {
                pass: false,
                status: "FAIL",
                file: req.file.to_owned(),
                fmt_clean,
                lint_count,
                lints,
                deprecations: 0,
                verify_pass: false,
                checks_passed: 0,
                checks_total: 0,
                bodies: 0,
                clashes: 0,
                floating: 0,
                skipped: 0,
                m6_collisions: 0,
                sheets: None,
                owed: Vec::new(),
                facts: FactsDigest::default(),
                failed,
                fixes,
                headroom: Vec::new(),
                m6: None,
                next_fix,
                truncated: all_lines.len() > MAX_FAILS || lint_count > MAX_LINTS,
            })
        }
    }
}

pub(crate) fn run_request(req: &Request<'_>) -> Outcome {
    let digest = build_digest(req)?;
    let pass = digest.pass;
    let text = if req.json {
        format_json_capped(digest)?
    } else {
        format_text(&digest)
    };
    Ok((text, pass))
}

pub(super) fn run(args: Args) -> Outcome {
    run_request(&Request {
        file: &args.file,
        part: args.part.as_deref(),
        params: args.params.as_deref(),
        rules: &args.rules,
        json: args.json,
        policy: Policy::default(),
    })
}

#[cfg(test)]
#[path = "check_agent.test.rs"]
mod tests;
