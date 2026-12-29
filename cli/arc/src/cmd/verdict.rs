use arc_compiler::air::SemVer;
use arc_compiler::check::{
    CheckError, CompiledUnit, compile_unit, faults, layer_gaps, place_of, stands_alone, worked,
};
use arc_compiler::syntax::{ParseError, parse};
use arc_machine::MachineError;
use arc_paper::PaperError;
use arc_sys::fs::Fs;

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

pub(crate) fn built(fs: &dyn Fs, file: &str, source: &str, whole: bool) -> Vec<CheckError> {
    if !arc_paper::drawable(source) || !stands_alone(file, source) {
        return Vec::new();
    }
    let placed = |message: String| {
        let span = place_of(file, source, &message);
        CheckError::Taught { message, span }
    };
    let read = |path: &str| {
        read_source_with_embedded(fs, path).or_else(|| arc_std::norms::text(path).map(str::to_owned))
    };
    let refused = |said: &str| {
        let found = worked(file, &read);
        if found.is_empty() { said.lines().map(|line| placed(line.to_owned())).collect() } else { found }
    };
    let model = match crate::sheet::load(fs, file) {
        Ok(model) => model,
        Err(DriveError::Paper(PaperError::Machine(MachineError::Empty(_)))) => return Vec::new(),
        Err(DriveError::Paper(err)) => return refused(&err.to_string()),
        Err(err) => return refused(&err.to_string()),
    };
    if let Err(err) = model.pages() {
        return refused(&err.to_string());
    }
    if whole {
        return judge(&model.draw()).into_iter().map(placed).collect();
    }
    Vec::new()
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
