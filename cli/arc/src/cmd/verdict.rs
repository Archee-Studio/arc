use std::collections::BTreeMap;

use arc_compiler::air::SemVer;
use arc_compiler::check::{
    CheckError, CompiledUnit, compile_unit, faults, layer_gaps, place_of, stands_alone, worked,
};
use arc_compiler::eval::{EvalConfig, FeaAnswer, trace_program_with_fea};
use arc_compiler::syntax::{ItemKind, ParseError, parse};
use arc_machine::MachineError;
use arc_machine::powergraph::PowerGraph;
use arc_paper::PaperError;
use arc_sys::fs::Fs;

const EVAL_STEPS: usize = 10_000_000;

pub(crate) struct FastFault {
    pub fault: CheckError,
    pub kind: &'static str,
    pub hint: String,
}

pub(crate) struct FastCheck {
    pub faults: Vec<FastFault>,
    pub deferred: Vec<FastFault>,
    pub powergraph: Option<PowerGraph>,
}

use crate::cmd::judge::judge;
use crate::error::DriveError;
use crate::files::{
    collect_arcl_files, is_manifest_file, join_path, norm_rel_path, pkg_name_from_path,
    read_source_with_embedded, read_utf8,
};

pub(crate) enum Verdict {
    Unread(Vec<ParseError>),
    Refused(Vec<CheckError>),
    Passed { unit: Box<CompiledUnit>, siblings: usize },
}

pub(crate) fn parent_dir(path: &str) -> &str {
    match path.rsplit_once('/') {
        Some(("", _)) => "/",
        Some((dir, _)) => dir,
        None => ".",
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

pub(crate) const fn code_of(fault: &CheckError) -> &'static str {
    if matches!(fault, CheckError::MissingLayer { .. }) { "LAYER" } else { "CHECK" }
}

pub(crate) fn located(file: &str, source: &str, fault: &CheckError) -> String {
    let (line, col) = fault.span().map_or((1, 1), |span| span.line_col(source));
    format!("{file}:{line}:{col}: error[{}]: {fault}", code_of(fault))
}

pub(crate) fn faults_of(fs: &dyn Fs, file: &str) -> Vec<CheckError> {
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

fn uses_cad_sheet(source: &str) -> bool {
    source.contains("Cad {")
}

fn plain_name(name: &str) -> String {
    name.chars().filter(|c| *c != '_').collect::<String>().to_lowercase()
}

fn main_part_name(path: &str, source: &str) -> Option<String> {
    let parsed = parse(source);
    let name = path.rsplit('/').next().unwrap_or(path);
    let stem = plain_name(name.strip_suffix(".arcl").unwrap_or(name));
    let mut parts = parsed.file.items.iter().filter_map(|item| match &item.kind {
        ItemKind::Part(part) => Some(part),
        _ => None,
    });
    let first_clone: Vec<_> = parts.by_ref().collect();
    let named = first_clone.iter().find(|part| plain_name(&part.name) == stem);
    named.or_else(|| first_clone.last()).map(|part| part.name.clone())
}

fn require_hint(message: &str) -> String {
    let lower = message.to_ascii_lowercase();
    if lower.contains("division by zero") {
        "guard the divisor with a non-zero `require` or adjust the subtracted term".to_owned()
    } else if lower.contains("helix") || lower.contains("axial thrust") {
        "negate one helix angle so external parallel gears use opposite hands and thrusts cancel".to_owned()
    } else if lower.contains("center distance") || lower.contains("centre distance") {
        "adjust tooth counts, module, or helix angle so (d1 + d2) / 2 matches target center distance".to_owned()
    } else if lower.contains("clear") || lower.contains("collide") || lower.contains("clash") {
        "increase shaft/face spacing or narrow face width to restore clearance".to_owned()
    } else if lower.contains("must hold") {
        "adjust the evaluated input value to satisfy the rule, or revise the rule threshold with a citation".to_owned()
    } else {
        "inspect the evaluated values above and adjust the input or constraint".to_owned()
    }
}

pub(crate) fn powergraph_of(fs: &dyn Fs, file: &str, source: &str) -> Option<PowerGraph> {
    if !stands_alone(file, source) {
        return None;
    }
    let part = main_part_name(file, source)?;
    let read = |path: &str| {
        read_source_with_embedded(fs, path).or_else(|| arc_std::norms::text(path).map(str::to_owned))
    };
    let config = EvalConfig { max_steps: EVAL_STEPS, ..EvalConfig::default() };
    let evaluated = trace_program_with_fea(file, &part, &read, &config, &BTreeMap::new()).ok()?;
    let pg = PowerGraph::from_evaluated(&evaluated);
    (!pg.is_empty()).then_some(pg)
}

pub(crate) fn evaluate_fast(
    fs: &dyn Fs,
    file: &str,
    source: &str,
    whole: bool,
    fea: &BTreeMap<String, Result<FeaAnswer, String>>,
) -> FastCheck {
    let placed = |message: String| {
        let span = place_of(file, source, &message);
        CheckError::Taught { message, span }
    };
    if !stands_alone(file, source) {
        return FastCheck { faults: Vec::new(), deferred: Vec::new(), powergraph: None };
    }
    let read = |path: &str| {
        read_source_with_embedded(fs, path).or_else(|| arc_std::norms::text(path).map(str::to_owned))
    };
    let config = EvalConfig { max_steps: EVAL_STEPS, ..EvalConfig::default() };
    let evaluated = main_part_name(file, source)
        .and_then(|name| trace_program_with_fea(file, &name, &read, &config, fea).ok());
    let deferred: Vec<FastFault> = evaluated
        .as_ref()
        .map(|part| {
            part.deferred_rules()
                .into_iter()
                .map(|r| {
                    let message = format!("{} (`{}`)", r.said, r.path);
                    let span = arc_compiler::syntax::Span::new(r.start, r.start);
                    FastFault { fault: CheckError::Taught { message, span }, kind: "fea", hint: String::new() }
                })
                .collect()
        })
        .unwrap_or_default();
    if let Some(part) = &evaluated {
        let broken = part.broken_rules();
        if !broken.is_empty() && broken.iter().all(|r| r.file == file && r.path == part.path) {
            let mut faults = Vec::with_capacity(broken.len());
            for r in broken {
                let message = format!("{} (`{}`)", r.said, r.path);
                let hint = require_hint(&message);
                let span = arc_compiler::syntax::Span::new(r.start, r.start);
                faults.push(FastFault { fault: CheckError::Taught { message, span }, kind: "require", hint });
            }
            return FastCheck { faults, deferred, powergraph: None };
        }
    }
    let needs_worked = evaluated.as_ref().is_none_or(|part| !part.broken_rules().is_empty());
    if needs_worked {
        let found = worked(file, &read);
        if !found.is_empty() {
            let faults = found
                .into_iter()
                .map(|fault| {
                    let hint = require_hint(&fault.to_string());
                    FastFault { fault, kind: "require", hint }
                })
                .collect();
            return FastCheck { faults, deferred, powergraph: None };
        }
    }
    let mut pg_opt = None;
    let mut pg_faults = Vec::new();
    if let Some(part) = &evaluated {
        let pg = PowerGraph::from_evaluated(part);
        if !pg.is_empty() {
            for f in &pg.summary.faults {
                pg_faults.push(FastFault {
                    fault: placed(format!("[{}] {}: {}", f.code, f.node, f.message)),
                    kind: "powergraph",
                    hint: f.hint.clone(),
                });
            }
            pg_opt = Some(pg);
        }
    }
    if !pg_faults.is_empty() || !arc_paper::drawable(source) || (!whole && uses_cad_sheet(source)) {
        return FastCheck { faults: pg_faults, deferred, powergraph: pg_opt };
    }
    let refused = |said: &str| {
        said.lines()
            .map(|line| FastFault {
                fault: placed(line.to_owned()),
                kind: "build",
                hint: String::new(),
            })
            .collect()
    };
    let model = match crate::sheet::load(fs, file) {
        Ok(model) => model,
        Err(DriveError::Paper(PaperError::Machine(MachineError::Empty(_)))) => {
            return FastCheck { faults: Vec::new(), deferred, powergraph: pg_opt };
        }
        Err(DriveError::Paper(err)) => {
            return FastCheck { faults: refused(&err.to_string()), deferred, powergraph: pg_opt };
        }
        Err(err) => {
            return FastCheck { faults: refused(&err.to_string()), deferred, powergraph: pg_opt };
        }
    };
    if let Err(err) = model.pages() {
        return FastCheck { faults: refused(&err.to_string()), deferred, powergraph: pg_opt };
    }
    if whole {
        let faults = judge(&model.draw())
            .into_iter()
            .map(|msg| FastFault {
                fault: placed(msg),
                kind: "build",
                hint: String::new(),
            })
            .collect();
        return FastCheck { faults, deferred, powergraph: pg_opt };
    }
    FastCheck { faults: Vec::new(), deferred, powergraph: pg_opt }
}

pub(crate) fn verdict(fs: &dyn Fs, file: &str, source: &str, inputs: &[String]) -> Verdict {
    let parsed = parse(source);
    if !parsed.errors.is_empty() {
        return Verdict::Unread(parsed.errors);
    }
    let found = faults_of(fs, file);
    if !found.is_empty() {
        return Verdict::Refused(found);
    }
    let pkg = pkg_name_from_path(file);
    let refused = match compile_unit(&pkg, SemVer::new(0, 1, 0), &[(file, source)]) {
        Ok(unit) => return Verdict::Passed { unit: Box::new(unit), siblings: 0 },
        Err(refused) => refused,
    };
    if matches!(refused, CheckError::UnresolvedSymbol { .. })
        && let Some((unit, siblings)) = try_compile_with_siblings(fs, &pkg, file, source, inputs)
    {
        return Verdict::Passed { unit: Box::new(unit), siblings };
    }
    Verdict::Refused(vec![refused])
}
