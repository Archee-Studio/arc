mod sweep;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

use arc_design::{Ask, Library, Node, Spot, Value, attempt, evaluate, explain};
use arc_syntax::{CompClause, Expr, ExprKind, Lines as _, Source};
use rayon::prelude::{IntoParallelIterator as _, ParallelIterator as _};
use serde::Serialize;

use crate::Outcome;
use crate::folder::project::{FsStore, LoadedProject};

#[derive(clap::Args)]
pub(super) struct Args {
    #[arg(help = "A .arcl/.test.arcl file or folder to discover tests in (defaults to .)")]
    path: Option<String>,
    #[arg(
        long,
        value_name = "NAME",
        help = "Run only tests whose name contains NAME (case-insensitive)"
    )]
    filter: Option<String>,
    #[arg(
        long,
        value_name = "SPEC",
        action = clap::ArgAction::Append,
        help = "Sweep a parameter grid: param=v1,v2,... or param=start..end:step"
    )]
    sweep: Vec<String>,
    #[arg(long, help = "Print JSON test report")]
    json: bool,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct SweepPointResult {
    pub(crate) label: String,
    pub(crate) pass: bool,
    pub(crate) failed: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct TestCaseResult {
    pub(crate) name: String,
    pub(crate) file: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) part: Option<String>,
    pub(crate) pass: bool,
    pub(crate) duration_ms: f64,
    pub(crate) failed: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) sweep_points: Vec<SweepPointResult>,
}

#[derive(Serialize)]
struct TestReport {
    pass: bool,
    passed: usize,
    failed: usize,
    duration_ms: f64,
    tests: Vec<TestCaseResult>,
}

struct TestEntry<'a> {
    name: &'a str,
    part: Option<&'a str>,
    checks: &'a [(Expr, Option<String>)],
}

fn skip_dir(path: &Path) -> bool {
    matches!(
        path.file_name().and_then(|name| name.to_str()),
        Some(".git" | "target" | "node_modules" | ".arc")
    )
}

fn is_arc_file(path: &Path) -> bool {
    path.extension().and_then(|ext| ext.to_str()) == Some("arcl")
}

fn collect_dir(root: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>) -> Result<(), String> {
    let entries =
        std::fs::read_dir(dir).map_err(|err| format!("read dir {}: {err}\n", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|err| format!("read entry {}: {err}\n", dir.display()))?;
        let path = entry.path();
        if path.is_dir() {
            if !skip_dir(&path) {
                collect_dir(root, &path, out)?;
            }
            continue;
        }
        if !is_arc_file(&path) {
            continue;
        }
        let rel = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        out.push((rel, path));
    }
    Ok(())
}

fn discover_files(target: &Path) -> Result<Vec<(String, PathBuf)>, String> {
    if !target.exists() {
        return Err(format!("path not found: {}\n", target.display()));
    }
    let mut files = Vec::new();
    if target.is_file() {
        if !is_arc_file(target) {
            return Err(format!(
                "`{}` is not a .arcl or .test.arcl file\n",
                target.display()
            ));
        }
        let rel = target.file_name().map_or_else(
            || target.to_string_lossy().replace('\\', "/"),
            |name| name.to_string_lossy().into_owned(),
        );
        files.push((rel, target.to_path_buf()));
    } else if target.is_dir() {
        collect_dir(target, target, &mut files)?;
    } else {
        return Err(format!(
            "`{}` is not a .arcl file or folder\n",
            target.display()
        ));
    }
    files.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(files)
}

fn test_display_name(rel: &str, test: &TestEntry<'_>) -> String {
    match test.part {
        Some(part) => format!("{rel}::{part}::{}", test.name),
        None => format!("{rel}::{}", test.name),
    }
}

fn matches_filter(full_name: &str, test: &TestEntry<'_>, filter: Option<&str>) -> bool {
    let Some(needle) = filter else {
        return true;
    };
    let needle = needle.to_ascii_lowercase();
    full_name.to_ascii_lowercase().contains(&needle)
        || test.name.to_ascii_lowercase().contains(&needle)
}

fn expr_text(source: &Source, expr: &Expr) -> String {
    source
        .text
        .get(expr.span.start..expr.span.end)
        .unwrap_or("check")
        .trim()
        .to_owned()
}

fn collect_node_env(node: &Node, prefix: &str, env: &mut BTreeMap<String, Value>) {
    for fact in &node.facts {
        let key = if prefix.is_empty() {
            fact.name.clone()
        } else {
            format!("{prefix}.{}", fact.name)
        };
        env.insert(key, fact.value.clone());
    }
    for child in &node.nodes {
        let next = if prefix.is_empty() {
            child.name.clone()
        } else {
            format!("{prefix}.{}", child.name)
        };
        collect_node_env(child, &next, env);
    }
}

fn inline_sweep_comp(expr: &Expr) -> Option<(&Expr, &[CompClause], bool)> {
    match &expr.kind {
        ExprKind::Comp { body, clauses } if !clauses.is_empty() => Some((body, clauses, true)),
        ExprKind::Call { name, args } if args.len() == 1 => {
            let require_all = match name.text.as_str() {
                "all" => true,
                "any" => false,
                _ => return None,
            };
            match &args.first()?.kind {
                ExprKind::Comp { body, clauses } if !clauses.is_empty() => {
                    Some((body, clauses, require_all))
                }
                _ => None,
            }
        }
        _ => None,
    }
}

fn eval_inline_sweep(
    env: &BTreeMap<String, Value>,
    source: &Source,
    expr: &Expr,
) -> Option<(bool, Vec<SweepPointResult>, Vec<String>)> {
    let (body, clauses, require_all) = inline_sweep_comp(expr)?;
    let first = clauses.first()?;
    let ExprKind::List(items) = &first.iter.kind else {
        return None;
    };
    if items.is_empty() {
        return None;
    }
    let lookup = |name: &str| env.get(name).cloned();
    let mut points = Vec::with_capacity(items.len());
    let mut failed = Vec::new();
    let mut any_pass = false;
    for item in items {
        let single_clause = CompClause {
            name: first.name.clone(),
            iter: Expr {
                kind: ExprKind::List(vec![item.clone()]),
                span: item.span,
            },
            guards: first.guards.clone(),
        };
        let mut new_clauses = Vec::with_capacity(clauses.len());
        new_clauses.push(single_clause);
        for extra in clauses.iter().skip(1) {
            new_clauses.push(extra.clone());
        }
        let single_comp = Expr {
            kind: ExprKind::Comp {
                body: Box::new(body.clone()),
                clauses: new_clauses,
            },
            span: expr.span,
        };
        let ok = match evaluate(&single_comp, source, &lookup) {
            Ok(Value::List(values)) => {
                !values.is_empty() && values.iter().all(|v| matches!(v, Value::Flag(true)))
            }
            Ok(Value::Flag(flag)) => flag,
            _ => false,
        };
        if ok {
            any_pass = true;
        }
        let item_txt = expr_text(source, item);
        let label = format!("{}={item_txt}", first.name.text);
        let mut pt_failed = Vec::new();
        if !ok {
            let body_txt = expr_text(source, body);
            let msg = format!("{body_txt} failed at {label}");
            pt_failed.push(msg.clone());
            if require_all {
                failed.push(msg);
            }
        }
        points.push(SweepPointResult {
            label,
            pass: ok,
            failed: pt_failed,
        });
    }
    let overall = if require_all {
        failed.is_empty()
    } else {
        any_pass
    };
    if !overall && !require_all && failed.is_empty() {
        failed.push(format!(
            "no sweep point satisfied `{}`",
            expr_text(source, expr)
        ));
    }
    Some((overall, points, failed))
}

fn eval_single_test(
    library: &Library,
    file_idx: usize,
    rel: &str,
    test: &TestEntry<'_>,
    swaps: &[(Spot, f64)],
) -> TestCaseResult {
    let started = Instant::now();
    let Some(loaded) = library.files.get(file_idx) else {
        return TestCaseResult {
            name: test_display_name(rel, test),
            file: rel.to_owned(),
            part: test.part.map(str::to_owned),
            pass: false,
            duration_ms: started.elapsed().as_secs_f64() * 1000.0,
            failed: vec!["file missing from loaded library".to_owned()],
            sweep_points: Vec::new(),
        };
    };
    let ask = Ask {
        swaps: swaps.to_vec(),
        study: false,
        light: true,
        hints: &crate::engine::ENGINE_HINTS,
    };
    let mut env = BTreeMap::new();
    if let Ok((design, _)) = attempt(library, test.part, &ask) {
        collect_node_env(&design.root, "", &mut env);
    }
    let lookup = |name: &str| env.get(name).cloned();
    let mut failed = Vec::new();
    let mut sweep_points = Vec::new();
    for (expr, say) in test.checks {
        if let Some((ok, points, pt_fails)) = eval_inline_sweep(&env, &loaded.source, expr) {
            sweep_points.extend(points);
            if !ok {
                failed.extend(pt_fails);
            }
            continue;
        }
        let val = evaluate(expr, &loaded.source, &lookup);
        let ok = matches!(val, Ok(Value::Flag(true)));
        if !ok {
            let text = expr_text(&loaded.source, expr);
            let eval_fn = |sub: &Expr| evaluate(sub, &loaded.source, &lookup).ok();
            let detail = explain(&loaded.source, expr, &eval_fn);
            let msg = match say.as_deref().filter(|s| !s.is_empty()) {
                Some(note) => format!("{note}: {text} ({detail})"),
                None => format!("{text} ({detail})"),
            };
            failed.push(msg);
        }
    }
    TestCaseResult {
        name: test_display_name(rel, test),
        file: rel.to_owned(),
        part: test.part.map(str::to_owned),
        pass: failed.is_empty(),
        duration_ms: started.elapsed().as_secs_f64() * 1000.0,
        failed,
        sweep_points,
    }
}

fn run_file(
    rel: &str,
    path: &Path,
    filter: Option<&str>,
    sweep_specs: &[String],
) -> Result<Vec<TestCaseResult>, String> {
    let project = LoadedProject::load(path, &[], &FsStore).map_err(|err| err.shown())?;
    let entry = path.to_string_lossy().into_owned();
    let library = project
        .library(&entry)
        .map_err(|reports| crate::folder::find::shown(&reports))?;
    if !sweep_specs.is_empty() {
        return sweep::run_file_sweeps(&project, &entry, &library, rel, filter, sweep_specs);
    }
    let file_idx = library.root();
    let Some(loaded) = library.files.get(file_idx) else {
        return Ok(Vec::new());
    };
    let all_tests: Vec<TestEntry<'_>> = loaded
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
    let results: Vec<TestCaseResult> = all_tests
        .into_par_iter()
        .map(|test| eval_single_test(&library, file_idx, rel, &test, &[]))
        .collect();
    Ok(results)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Output {
    Text,
    Json,
}

pub(crate) fn run_path(
    target: &str,
    filter: Option<&str>,
    sweep_specs: &[String],
    output: Output,
) -> Outcome {
    let started = Instant::now();
    let files = discover_files(Path::new(target))?;
    let per_file: Vec<Result<Vec<TestCaseResult>, String>> = files
        .into_par_iter()
        .map(|(rel, path)| run_file(&rel, &path, filter, sweep_specs))
        .collect();
    let mut tests = Vec::new();
    for item in per_file {
        tests.extend(item?);
    }
    tests.sort_by(|a, b| a.name.cmp(&b.name));
    let passed = tests.iter().filter(|t| t.pass).count();
    let failed = tests.len().saturating_sub(passed);
    let pass = failed == 0;
    let duration_ms = started.elapsed().as_secs_f64() * 1000.0;
    if output == Output::Json {
        let report = TestReport {
            pass,
            passed,
            failed,
            duration_ms,
            tests,
        };
        let mut text = serde_json::to_string_pretty(&report).map_err(|err| format!("{err}\n"))?;
        text.push('\n');
        return Ok((text, pass));
    }
    let mut out = String::new();
    out.line(format_args!("running {} tests", tests.len()));
    for result in &tests {
        let status = if result.pass { "ok" } else { "FAILED" };
        out.line(format_args!(
            "test {} ... {status} ({:.1} ms)",
            result.name, result.duration_ms
        ));
        for pt in &result.sweep_points {
            let tag = if pt.pass { "PASS" } else { "FAIL" };
            out.line(format_args!("  [{tag}] {}", pt.label));
        }
        for err in &result.failed {
            out.line(format_args!("  {err}"));
        }
    }
    let verdict = if pass { "ok" } else { "FAILED" };
    out.line(format_args!(
        "\ntest result: {verdict}. {passed} passed; {failed} failed; 0 ignored; finished in {duration_ms:.1} ms"
    ));
    Ok((out, pass))
}

pub(super) fn run(args: Args) -> Outcome {
    let target = args.path.as_deref().unwrap_or(".");
    let output = if args.json {
        Output::Json
    } else {
        Output::Text
    };
    run_path(target, args.filter.as_deref(), &args.sweep, output)
}

#[cfg(test)]
#[path = "test.test.rs"]
mod tests;
