use std::collections::BTreeMap;
use std::time::Instant;

use arc_design::{Ask, Design, Library, Spot, attempt};
use arc_solid::Body;
use arc_syntax::Unit;
use rayon::prelude::{IntoParallelIterator as _, ParallelIterator as _};

use super::{TestCaseResult, TestEntry, eval_single_test, matches_filter, test_display_name};
use crate::body::clash::{broadphase, declared, excused, met};
use crate::body::mate::Threads;
use crate::folder::project::LoadedProject;
use crate::tune::params::{
    display_unit, format_quantity, parse_term, resolve_spot, resolve_term, study,
};

const CLASH_ALLOWED: f64 = 0.05;
const MAX_SWEEP_GRID: usize = 1024;

type SwapList = Vec<(Spot, String)>;
type GridPoint = (String, SwapList);

struct SweepAxis {
    param: String,
    spot: Spot,
    values: Vec<f64>,
    unit: Option<Unit>,
}

fn literal_end(text: &str, start: usize) -> usize {
    let tail = text.get(start..).unwrap_or("");
    let stop = tail
        .find([',', ')', '}', '\n', '\r', ';'])
        .unwrap_or(tail.len());
    let slice = tail.get(..stop).unwrap_or("");
    let trimmed = slice.trim_end();
    start.saturating_add(trimmed.len())
}

fn library_with_swaps(
    library: &Library,
    project: &LoadedProject,
    entry: &str,
    overrides: &[(Spot, String)],
) -> Result<Library, String> {
    let mut by_file: BTreeMap<usize, Vec<(usize, usize, &str)>> = BTreeMap::new();
    for (spot, replacement) in overrides {
        if let Some(loaded) = library.files.get(spot.file) {
            let end = literal_end(&loaded.source.text, spot.start);
            by_file
                .entry(spot.file)
                .or_default()
                .push((spot.start, end, replacement.as_str()));
        }
    }
    let mut patched: BTreeMap<String, String> = BTreeMap::new();
    for (file_idx, mut edits) in by_file {
        let Some(loaded) = library.files.get(file_idx) else {
            continue;
        };
        edits.sort_by_key(|a| std::cmp::Reverse(a.0));
        let mut text = loaded.source.text.clone();
        for (start, end, replacement) in edits {
            if start <= end && end <= text.len() {
                text.replace_range(start..end, replacement);
            }
        }
        patched.insert(loaded.source.name.clone(), text);
    }
    Library::load(entry, &|name| {
        patched
            .get(name)
            .cloned()
            .or_else(|| project.read_text(name))
    })
    .map_err(|reports| crate::folder::find::shown(&reports))
}

fn parse_sweep_axis(library: &Library, spec: &str) -> Result<SweepAxis, String> {
    let usage = "expected `param=v1,v2,...` or `param=start..end:step`\n";
    let (param, rhs) = spec
        .split_once('=')
        .ok_or_else(|| format!("invalid --sweep `{spec}`: {usage}"))?;
    let param = param.trim();
    if param.is_empty() {
        return Err(format!(
            "invalid --sweep `{spec}`: empty parameter; {usage}"
        ));
    }
    let found = study(library, None)?;
    let (spot, dims) = resolve_spot(&found, param)?;
    let (values, unit) = if let Some((bounds, step_text)) = rhs.split_once(':') {
        let (start_text, end_text) = bounds
            .split_once("..")
            .ok_or_else(|| format!("invalid --sweep `{spec}`: missing `..`; {usage}"))?;
        let start_t = parse_term(start_text)?;
        let end_t = parse_term(end_text)?;
        let step_t = parse_term(step_text)?;
        let fallback = start_t
            .unit
            .as_ref()
            .or(end_t.unit.as_ref())
            .or(step_t.unit.as_ref());
        let start = resolve_term(&start_t, fallback, param, dims)?;
        let end = resolve_term(&end_t, fallback, param, dims)?;
        let step = resolve_term(&step_t, fallback, param, dims)?;
        if !step.is_finite() || step <= 0.0 || end < start {
            return Err(format!("invalid --sweep range `{spec}`\n"));
        }
        let mut vals = Vec::new();
        let mut idx = 0_u32;
        loop {
            let value = f64::from(idx).mul_add(step, start);
            if value > end + step * 1e-9 || vals.len() >= MAX_SWEEP_GRID {
                break;
            }
            vals.push(value.min(end));
            idx += 1;
        }
        let unit = fallback.cloned().or_else(|| display_unit(&found, spot));
        (vals, unit)
    } else {
        let raw_terms: Vec<&str> = rhs
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();
        if raw_terms.is_empty() {
            return Err(format!(
                "invalid --sweep `{spec}`: empty value list; {usage}"
            ));
        }
        let mut parsed = Vec::with_capacity(raw_terms.len());
        let mut fallback: Option<Unit> = None;
        for item in raw_terms {
            let term = parse_term(item)?;
            if fallback.is_none() {
                fallback.clone_from(&term.unit);
            }
            parsed.push(term);
        }
        let mut vals = Vec::with_capacity(parsed.len());
        for term in &parsed {
            vals.push(resolve_term(term, fallback.as_ref(), param, dims)?);
        }
        let unit = fallback.or_else(|| display_unit(&found, spot));
        (vals, unit)
    };
    Ok(SweepAxis {
        param: param.to_owned(),
        spot,
        values,
        unit,
    })
}

fn cartesian_grid(axes: &[SweepAxis]) -> Result<Vec<GridPoint>, String> {
    let mut grid: Vec<(Vec<String>, SwapList)> = vec![(Vec::new(), Vec::new())];
    for axis in axes {
        let mut next = Vec::with_capacity(grid.len().saturating_mul(axis.values.len()));
        for (labels, swaps) in &grid {
            for &val in &axis.values {
                if next.len() >= MAX_SWEEP_GRID {
                    return Err(format!("sweep grid exceeds {MAX_SWEEP_GRID} points\n"));
                }
                let shown = format_quantity(val, axis.unit.as_ref());
                let mut l = labels.clone();
                l.push(format!("{}={shown}", axis.param));
                let mut s = swaps.clone();
                s.push((axis.spot, shown));
                next.push((l, s));
            }
        }
        grid = next;
    }
    Ok(grid
        .into_iter()
        .map(|(labels, swaps)| (labels.join(", "), swaps))
        .collect())
}

fn clash_messages(design: &Design, bodies: &[Body]) -> Vec<String> {
    let threads = Threads::of(design);
    let mut msgs = Vec::new();
    for (ai, bi) in broadphase(bodies, CLASH_ALLOWED) {
        let (Some(a), Some(b)) = (bodies.get(ai), bodies.get(bi)) else {
            continue;
        };
        if declared(design, &a.path, &b.path) {
            continue;
        }
        if met(a, b, &threads).is_some() && !excused(a, b, &design.meets, &threads) {
            msgs.push(format!("clash between {} and {}", a.path, b.path));
        }
    }
    msgs
}

pub(super) fn run_file_sweeps(
    project: &LoadedProject,
    entry: &str,
    library: &Library,
    rel: &str,
    filter: Option<&str>,
    sweep_specs: &[String],
) -> Result<Vec<TestCaseResult>, String> {
    let mut axes = Vec::with_capacity(sweep_specs.len());
    for spec in sweep_specs {
        axes.push(parse_sweep_axis(library, spec)?);
    }
    let grid = cartesian_grid(&axes)?;
    let results: Vec<TestCaseResult> = grid
        .into_par_iter()
        .map(|(label, overrides)| {
            let started = Instant::now();
            let mut failed = Vec::new();
            let swept_lib = match library_with_swaps(library, project, entry, &overrides) {
                Ok(lib) => lib,
                Err(msg) => {
                    return TestCaseResult {
                        name: format!("{rel}::sweep[{label}]"),
                        file: rel.to_owned(),
                        part: None,
                        pass: false,
                        duration_ms: started.elapsed().as_secs_f64() * 1000.0,
                        failed: vec![msg.trim().to_owned()],
                        sweep_points: Vec::new(),
                    };
                }
            };
            let ask = Ask {
                swaps: Vec::new(),
                study: false,
                light: false,
                hints: &crate::engine::ENGINE_HINTS,
            };
            match attempt(&swept_lib, None, &ask) {
                Ok((design, bodies)) => {
                    for check in design.checks.iter().filter(|c| !c.pass) {
                        failed.push(format!(
                            "check failed: {}: {} ({})",
                            check.path, check.test, check.detail
                        ));
                    }
                    failed.extend(clash_messages(&design, &bodies));
                }
                Err(reports) => {
                    failed.push(crate::folder::find::shown(&reports).trim().to_owned());
                }
            }
            let file_idx = swept_lib.root();
            if let Some(loaded) = swept_lib.files.get(file_idx) {
                let inline_tests: Vec<TestEntry<'_>> = loaded
                    .file
                    .tests
                    .iter()
                    .chain(loaded.file.parts.iter().flat_map(|p| p.tests.iter()))
                    .map(|test| TestEntry {
                        name: test.name.text.as_str(),
                        part: test.part.as_ref().map(|p| p.text.as_str()),
                        checks: test.checks.as_slice(),
                    })
                    .filter(|test| matches_filter(&test_display_name(rel, test), test, filter))
                    .collect();
                for test in &inline_tests {
                    let res = eval_single_test(&swept_lib, file_idx, rel, test, &[]);
                    for err in res.failed {
                        failed.push(format!("{}: {err}", test.name));
                    }
                }
            }
            TestCaseResult {
                name: format!("{rel}::sweep[{label}]"),
                file: rel.to_owned(),
                part: None,
                pass: failed.is_empty(),
                duration_ms: started.elapsed().as_secs_f64() * 1000.0,
                failed,
                sweep_points: Vec::new(),
            }
        })
        .collect();
    Ok(results)
}
