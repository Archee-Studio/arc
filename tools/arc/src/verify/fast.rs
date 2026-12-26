use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use arc_design::Design;
use arc_syntax::Lines as _;
use serde::Serialize;

use super::cascade;
use super::contract;
use crate::folder::find::Broken;
use crate::folder::project::{FsStore, LoadedProject, SolveMode, solve_library};
use crate::folder::record::{Cause, Problem};
use crate::gap::pull;
use crate::gap::stray;
use crate::verify::{Detail, Only};

#[derive(Clone, Copy)]
pub(crate) enum Mode {
    Text,
    Json,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum HeadroomMode {
    Summary,
    Ranked,
}

#[derive(Clone, Copy)]
pub(crate) struct View<'a> {
    pub(crate) mode: Mode,
    pub(crate) detail: Detail,
    pub(crate) only: &'a [Only],
    pub(crate) headroom: HeadroomMode,
    pub(crate) errors: cascade::Errors,
    pub(crate) diagnostics: bool,
}

#[derive(Serialize)]
struct Report<'a> {
    pass: bool,
    fast: bool,
    problems: Vec<&'a Problem>,
    #[serde(skip_serializing_if = "cascade::is_zero")]
    suppressed_cascades: usize,
    checks: usize,
    failed: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    headroom: Option<Vec<super::headroom::RankedMargin>>,
}

fn collect_design_problems(design: &Design, problems: &mut Vec<Problem>) -> (usize, usize) {
    problems.extend(stray::names(design));
    problems.extend(stray::words(design));
    problems.extend(pull::lost(design));
    let mut failed_checks = 0usize;
    for check in design.checks.iter().filter(|c| !c.pass) {
        failed_checks += 1;
        let msg = check.say.as_deref().filter(|s| !s.is_empty()).map_or_else(
            || format!("{} ({})", check.test, check.detail),
            |s| format!("{s}: {} ({})", check.test, check.detail),
        );
        problems.push(Problem {
            cause: Cause::Check,
            file: check.file.clone(),
            line: check.line,
            at: check.path.clone(),
            message: msg,
            fix: format!("adjust inputs so `{}` passes", check.test),
        });
    }
    (design.checks.len(), failed_checks)
}

struct FastOutcome<'a> {
    problems: &'a [Problem],
    pass: bool,
    total_checks: usize,
    failed_checks: usize,
    summary: Option<(usize, usize)>,
    headroom_on: Option<&'a Design>,
}

fn render_report(outcome: FastOutcome<'_>, view: View<'_>) -> Result<(String, bool), Broken> {
    let View {
        mode,
        detail,
        only,
        headroom: headroom_mode,
        errors,
        diagnostics,
    } = view;
    let FastOutcome {
        problems,
        pass,
        total_checks,
        failed_checks,
        summary,
        headroom_on,
    } = outcome;
    if diagnostics {
        let outcome = if pass {
            super::diagnostics::Outcome::Pass
        } else {
            super::diagnostics::Outcome::Fail
        };
        let text = super::diagnostics::render(outcome, problems, &[]).map_err(Broken::Plain)?;
        return Ok((text, pass));
    }
    let filtered = cascade::filter_with(problems, detail, errors);
    let show_fail = only.is_empty() || only.contains(&Only::Fail);
    let show_headroom = only.is_empty();
    let ranked = headroom_mode == HeadroomMode::Ranked;
    if matches!(mode, Mode::Json) {
        let (shown, suppressed_cascades) = if show_fail {
            (filtered.shown, filtered.suppressed)
        } else {
            (Vec::new(), 0)
        };
        let headroom = (ranked && pass)
            .then(|| headroom_on.map(|d| super::headroom::rank(d, &[], 10)))
            .flatten();
        let report = Report {
            pass,
            fast: true,
            problems: shown,
            suppressed_cascades,
            checks: total_checks,
            failed: failed_checks,
            headroom,
        };
        let text = serde_json::to_string_pretty(&report)
            .map_err(|err| Broken::Plain(format!("{err}\n")))?;
        return Ok((format!("{text}\n"), pass));
    }
    let mut out = String::new();
    if show_fail {
        for p in &filtered.shown {
            p.show(&mut out, "");
        }
        if let Some(footer) = filtered.footer() {
            out.line(format_args!("{footer}"));
        }
    }
    match (pass, summary) {
        (true, Some((files, designs))) => {
            out.line(format_args!(
                "pass (fast): {files} files, {designs} designs, {total_checks} checks, 0 problems (3D mesh and clash skipped; run full `arc verify` before render)"
            ));
        }
        (false, Some((files, designs))) => {
            out.line(format_args!(
                "fail (fast): {files} files, {designs} designs, {} problems ({failed_checks} of {total_checks} checks failed; 3D mesh skipped)",
                problems.len(),
            ));
        }
        (true, None) => {
            out.line(format_args!(
                "pass (fast): {total_checks} checks, 0 problems (3D mesh and clash skipped; run full `arc verify` before render)"
            ));
            if show_headroom && let Some(design) = headroom_on {
                if ranked {
                    super::headroom::show_ranked(design, &[], &mut out);
                } else {
                    super::headroom::show(design, &mut out);
                }
            }
        }
        (false, None) => {
            out.line(format_args!(
                "fail (fast): {} problems ({failed_checks} of {total_checks} checks failed; 3D mesh skipped)",
                problems.len(),
            ));
        }
    }
    Ok((out, pass))
}

fn fast_folder(
    dir: &str,
    part: Option<&str>,
    params: Option<&str>,
    view: View<'_>,
) -> Result<(String, bool), Broken> {
    if part.is_some() {
        return Err(Broken::Plain(
            "--part needs one .arcl file, not a folder\n".to_owned(),
        ));
    }
    if params.is_some() {
        return Err(Broken::Plain(
            "--params needs one .arcl file, not a folder\n".to_owned(),
        ));
    }
    let project = LoadedProject::load(Path::new(dir), &[], &FsStore)?;
    let record = project.record();
    let mut problems: Vec<Problem> = project.lock_problems();
    let mut libraries = BTreeMap::new();
    let mut used: BTreeSet<String> = BTreeSet::new();
    for name in &project.files {
        match project.library(name) {
            Ok(library) => {
                let others = library.files.iter().map(|f| f.source.name.clone());
                used.extend(others.filter(|other| other != name));
                libraries.insert(name.clone(), library);
            }
            Err(found) => problems.extend(found.into_iter().map(Problem::from)),
        }
    }
    libraries.retain(|name, _| !used.contains(name));
    let mut designs: BTreeMap<String, Design> = BTreeMap::new();
    let mut total_checks = 0usize;
    let mut failed_checks = 0usize;
    for (name, library) in &libraries {
        match solve_library(library, None, &[], SolveMode::Light) {
            Ok((design, _)) => {
                let (checks, failed) = collect_design_problems(&design, &mut problems);
                total_checks += checks;
                failed_checks += failed;
                designs.insert(name.clone(), design);
            }
            Err(found) => problems.extend(found.into_iter().map(Problem::from)),
        }
    }
    problems.extend(contract::check_all(&project.root, &designs));
    let pass = problems.is_empty() && !record.files.is_empty();
    render_report(
        FastOutcome {
            problems: &problems,
            pass,
            total_checks,
            failed_checks,
            summary: Some((record.files.len(), designs.len())),
            headroom_on: None,
        },
        view,
    )
}

pub(crate) fn fast(
    file: &str,
    rules: &[String],
    part: Option<&str>,
    params: Option<&str>,
    view: View<'_>,
) -> Result<(String, bool), Broken> {
    if crate::lift::drawn(file) {
        return Err(Broken::Plain(
            "--fast works on .arcl files, not drawings; omit --fast to review a drawing\n"
                .to_owned(),
        ));
    }
    if !rules.is_empty() {
        return Err(Broken::Plain(
            "--fast skips 3D meshing and .arql rules; omit --fast to run rules\n".to_owned(),
        ));
    }
    if Path::new(file).is_dir() {
        return fast_folder(file, part, params, view);
    }
    let project = LoadedProject::load(Path::new(file), &[], &FsStore)?;
    let library = project.library(file)?;
    let swaps = match params {
        Some(source) => crate::tune::params::load(&library, part, source).map_err(Broken::Plain)?,
        None => Vec::new(),
    };
    let (design, _) = solve_library(&library, part, &swaps, SolveMode::Light)?;
    let mut problems: Vec<Problem> = Vec::new();
    let (total_checks, failed_checks) = collect_design_problems(&design, &mut problems);
    problems.extend(contract::check_on(&project.root, &design));
    let pass = problems.is_empty();
    render_report(
        FastOutcome {
            problems: &problems,
            pass,
            total_checks,
            failed_checks,
            summary: None,
            headroom_on: Some(&design),
        },
        view,
    )
}

#[cfg(test)]
#[path = "fast.test.rs"]
mod tests;
