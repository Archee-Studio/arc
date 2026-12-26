use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use arc_design::{Assumption, Design, Library, PartMemo, design, design_with_memo, moved};
use arc_rules::{Idle, Judgement, Verdict};
use arc_syntax::{Lines as _, Report, Source, parse};
use serde::Serialize;

use crate::ask::note::Note;
use crate::body::clash::{Seen, look};
use crate::engine;
use crate::gap::absent::absent;
use crate::gap::pull;
use crate::gap::stale::stale;
use crate::gap::stray;
use crate::gap::unchecked::{self, Unchecked};
use crate::show::render::{self, Drawn, Form};
use crate::verify::{compile_rules, eaten, judged, misses};

mod seen;
use seen::sample_text_hash;
pub(crate) use seen::{SeenIndex, hash_problem, hash_unchecked};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Cause {
    Text,
    Check,
    Rule,
    Clash,
    Miss,
    Engine,
    Assembly,
    Strength,
}

impl Cause {
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::Text => "ARC_TEXT",
            Self::Check => "ARC_CHECK",
            Self::Rule => "ARC_RULE",
            Self::Clash => "ARC_CLASH",
            Self::Miss => "ARC_MISS",
            Self::Engine => "ARC_ENGINE",
            Self::Assembly => "ARC_ASSEMBLY",
            Self::Strength => "ARC_STRENGTH",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Problem {
    pub cause: Cause,
    pub file: String,
    pub line: usize,
    pub at: String,
    pub message: String,
    pub fix: String,
}

impl Problem {
    pub(crate) fn show(&self, out: &mut String, lead: &str) {
        out.line(format_args!(
            "{}:{} {}: {}",
            self.file, self.line, self.at, self.message
        ));
        out.line(format_args!("    {lead}{}", self.fix));
    }
}

impl From<Report> for Problem {
    fn from(report: Report) -> Self {
        Self {
            cause: Cause::Text,
            file: report.file,
            line: report.line,
            at: report.text.trim().to_owned(),
            message: report.message,
            fix: report.fix,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Checked {
    pub designs: BTreeMap<String, Design>,
    pub problems: Vec<Problem>,
    pub notes: Vec<Note>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub assumptions: BTreeMap<String, Vec<Assumption>>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub unchecked: BTreeMap<String, Vec<Unchecked>>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub rules: BTreeMap<String, Vec<Verdict>>,
}

impl Checked {
    #[must_use]
    pub const fn pass(&self) -> bool {
        self.problems.is_empty()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Record {
    pub files: BTreeMap<String, String>,
    pub rules: BTreeMap<String, String>,
}

fn gather(root: &Path, folder: &Path, out: &mut Record) -> std::io::Result<()> {
    let mut paths: Vec<PathBuf> = Vec::new();
    for entry in std::fs::read_dir(folder)? {
        paths.push(entry?.path());
    }
    for path in paths {
        if path.is_dir() {
            gather(root, &path, out)?;
            continue;
        }
        let files = match path.extension().and_then(|kind| kind.to_str()) {
            Some("arcl") => &mut out.files,
            Some("arql") => &mut out.rules,
            _ => continue,
        };
        let name = path.strip_prefix(root).unwrap_or(&path);
        let name = name.to_string_lossy().replace('\\', "/");
        files.insert(name, std::fs::read_to_string(&path)?);
    }
    Ok(())
}

pub(crate) fn broken(design: &Design, judgement: &Judgement) -> Vec<Problem> {
    let failed = judgement.verdicts.iter().filter(|one| !one.pass);
    let problems = failed.map(|one| Problem {
        cause: Cause::Rule,
        file: one.file.clone(),
        line: one.line,
        at: one.on.join(" and "),
        message: one.say.clone().map_or_else(
            || format!("{} needs {}", one.rule, one.detail),
            |say| format!("{say}; needs {}", one.detail),
        ),
        fix: format!(
            "`arc verify {} {}` shows which inputs can move and how far; or change the rule if it is wrong",
            design.file, one.file
        ),
    });
    problems.collect()
}

impl Record {
    #[must_use]
    pub const fn new(files: BTreeMap<String, String>) -> Self {
        let rules = BTreeMap::new();
        Self { files, rules }
    }

    pub fn read(folder: &Path) -> std::io::Result<Self> {
        let mut out = Self::default();
        gather(folder, folder, &mut out)?;
        Ok(out)
    }

    fn own(&self, given: &[Arc<Source>]) -> (Vec<Arc<Source>>, Vec<Report>) {
        let (mut sources, mut reports) = (given.to_vec(), Vec::new());
        let index = (given.len() > 16).then(|| {
            let mut buckets: HashMap<u64, Vec<&str>> = HashMap::with_capacity(given.len());
            for known in given {
                buckets
                    .entry(sample_text_hash(&known.text))
                    .or_default()
                    .push(known.text.as_str());
            }
            buckets
        });
        for (name, text) in &self.rules {
            let known = match &index {
                Some(buckets) => buckets
                    .get(&sample_text_hash(text))
                    .is_some_and(|list| list.contains(&text.as_str())),
                None => given.iter().any(|item| item.text == *text),
            };
            if known {
                continue;
            }
            let source = Source::new(name.as_str(), text.as_str());
            let (file, found) = parse(&source);
            if !found.is_empty() {
                reports.extend(found);
            } else if !file.rules.is_empty() {
                sources.push(source);
            }
        }
        (sources, reports)
    }

    fn library(&self, file: &str) -> Result<Library, Vec<Report>> {
        Library::load(file, &|name| self.files.get(name).cloned())
    }

    pub fn design(&self, file: &str, part: Option<&str>) -> Result<Design, Vec<Report>> {
        design(&self.library(file)?, part).map(|(design, _)| design)
    }

    pub fn draw(&self, file: &str, part: Option<&str>, to: Form) -> Result<Drawn, String> {
        let shown = |reports: Vec<Report>| reports.iter().map(Report::show).collect::<String>();
        let library = self.library(file).map_err(shown)?;
        let (design, bodies) = design(&library, part).map_err(shown)?;
        render::draw((&design, &bodies), to, None, &|| moved(&library, &design))
    }

    #[must_use]
    pub fn check(&self) -> Checked {
        self.judge(&[])
    }

    #[must_use]
    pub fn judge(&self, given: &[Arc<Source>]) -> Checked {
        self.judge_with(
            given,
            &|name| self.files.get(name).cloned(),
            &BTreeSet::new(),
        )
    }

    pub(crate) fn judge_with(
        &self,
        given: &[Arc<Source>],
        reader: &dyn Fn(&str) -> Option<String>,
        active_packs: &BTreeSet<String>,
    ) -> Checked {
        let mut review = self.review_with(given, reader, active_packs);
        let mut memo = PartMemo::new();
        while review
            .next_with(|library| design_with_memo(library, None, &mut memo))
            .is_some()
        {}
        review.finish()
    }

    pub(crate) fn review(&self, given: &[Arc<Source>]) -> Review {
        self.review_with(
            given,
            &|name| self.files.get(name).cloned(),
            &BTreeSet::new(),
        )
    }

    pub(crate) fn review_with(
        &self,
        given: &[Arc<Source>],
        reader: &dyn Fn(&str) -> Option<String>,
        active_packs: &BTreeSet<String>,
    ) -> Review {
        let (sources, mut reports) = self.own(given);
        let compiled = compile_rules(&sources);
        let mut libraries = BTreeMap::new();
        let mut used: BTreeSet<String> = BTreeSet::new();
        for name in self.files.keys() {
            match Library::load(name, reader).map_err(|found| {
                crate::folder::pack::enrich_missing_pack_reports(found, active_packs)
            }) {
                Ok(library) => {
                    let others = library.files.iter().map(|file| file.source.name.clone());
                    used.extend(others.filter(|other| other != name));
                    libraries.insert(name.clone(), library);
                }
                Err(found) => reports.extend(found),
            }
        }
        libraries.retain(|name, _| !used.contains(name));
        Review {
            compiled,
            reports,
            libraries: libraries.into_iter(),
            out: Checked::default(),
            idle: None,
        }
    }
}

pub(crate) struct Review {
    compiled: Vec<arc_rules::CompiledRules>,
    reports: Vec<Report>,
    libraries: std::collections::btree_map::IntoIter<String, Library>,
    out: Checked,
    idle: Option<Vec<Idle>>,
}

pub(crate) struct Solved<'a> {
    pub(crate) library: Library,
    pub(crate) design: &'a Design,
    pub(crate) bodies: Vec<arc_solid::Body>,
}

fn intersect(idle: &mut Option<Vec<Idle>>, current: Vec<Idle>) {
    let Some(kept) = idle else {
        *idle = Some(current);
        return;
    };
    if kept.is_empty() || *kept == current {
        return;
    }
    if current.is_empty() {
        kept.clear();
        return;
    }
    if kept.len().min(current.len()) <= 12 {
        kept.retain(|rule| current.contains(rule));
        return;
    }
    let present: std::collections::HashSet<_> = current.iter().collect();
    kept.retain(|rule| present.contains(rule));
}

impl Review {
    pub(crate) fn next(&mut self) -> Option<Solved<'_>> {
        self.next_with(|library| design(library, None))
    }

    fn next_with(
        &mut self,
        mut solve: impl FnMut(&Library) -> Result<(Design, Vec<arc_solid::Body>), Vec<Report>>,
    ) -> Option<Solved<'_>> {
        let Self {
            compiled,
            reports,
            libraries,
            out,
            idle,
        } = self;
        for (name, library) in libraries {
            match solve(&library) {
                Ok((design, bodies)) => {
                    let mut seen = look(&design, &bodies);
                    out.notes.append(&mut seen.notes);
                    let inputs = || moved(&library, &design);
                    let lost = absent(&design, &bodies, &inputs, &|| {
                        Arc::new(arc_cad::compose(&design, &bodies, &inputs))
                    });
                    out.notes.extend(lost);
                    out.notes.extend(stale(&design, &library));
                    let strays = stray::words(&design);
                    let runs = engine::run(&design);
                    let mut skipped = unchecked::list(&design, &runs);
                    skipped.append(&mut seen.open);
                    let found = faults((&name, &runs, &strays), &design, &bodies, &seen);
                    out.problems.extend(found);
                    out.problems.extend(strays);
                    out.problems.extend(pull::lost(&design));
                    match judged(&design, &bodies, compiled) {
                        Ok(found) => {
                            skipped.extend(unchecked::records(&design, compiled, &found.reached));
                            let told = broken(&design, &found);
                            out.problems.extend(told);
                            intersect(idle, found.idle);
                            out.rules.insert(name.clone(), found.verdicts);
                        }
                        Err(found) => reports.extend(found),
                    }
                    out.unchecked.insert(name.clone(), skipped);
                    let assumptions = design.assumptions(&[]);
                    if !assumptions.is_empty() {
                        out.assumptions.insert(name.clone(), assumptions);
                    }
                    let design = out.designs.entry(name).or_insert(design);
                    return Some(Solved {
                        library,
                        design,
                        bodies,
                    });
                }
                Err(found) => reports.extend(found),
            }
        }
        None
    }

    pub(crate) fn finish(self) -> Checked {
        let Self {
            mut out,
            idle,
            reports,
            ..
        } = self;
        out.rules.retain(|_, tests| !tests.is_empty());
        let everywhere = idle.unwrap_or_default();
        if let Some(first) = out.unchecked.values_mut().next() {
            first.extend(unchecked::rules(&everywhere));
        }
        let mut seen = SeenIndex::from_items(&out.problems, hash_problem);
        out.problems.reserve(reports.len());
        for problem in crate::suggest::enrich_reports(&reports)
            .into_iter()
            .map(Problem::from)
        {
            seen.push_unique(&mut out.problems, problem, hash_problem);
        }
        out
    }
}

pub(crate) fn faults(
    (name, runs, strays): (&str, &[engine::Run], &[Problem]),
    design: &Design,
    bodies: &[arc_solid::Body],
    seen: &Seen,
) -> Vec<Problem> {
    let mut out = failed(name, design, seen, (&misses(bodies), bodies));
    out.extend(engine::problems(design, runs, strays));
    out.extend(stray::names(design));
    out
}

pub(crate) fn failed(
    name: &str,
    design: &Design,
    seen: &Seen,
    (misses, bodies): (&[String], &[arc_solid::Body]),
) -> Vec<Problem> {
    let failed = design.checks.iter().filter(|check| !check.pass);
    let checks = failed.map(|check| Problem {
        cause: Cause::Check,
        file: check.file.clone(),
        line: check.line,
        at: check.path.clone(),
        message: check.say.clone().map_or_else(
            || format!("needs {}", check.detail),
            |say| format!("{say}; needs {}", check.detail),
        ),
        fix: format!(
            "`arc verify {name}` shows which inputs can move and how far; or change the check if it is wrong"
        ),
    });
    let spot = |path: &str| {
        design.line(path).map_or_else(
            || (name.to_owned(), 1),
            |(file, line)| (file.to_owned(), line),
        )
    };
    let clashes = seen.clashes.iter().map(|clash| {
        let (file, line) = spot(&clash.a);
        let [x, y, z] = clash.at;
        Problem {
            cause: Cause::Clash,
            file,
            line,
            message: format!(
                "{} and {} are in the same place near [{x:.1}, {y:.1}, {z:.1}] mm",
                clash.a, clash.b
            ),
            fix: clash.fix().to_owned(),
            at: clash.a.clone(),
        }
    });
    let misses = misses.iter().map(|path| {
        if let Some(eaten) = eaten(bodies, path) {
            let (file, line) = spot(&eaten.at);
            return Problem {
                cause: Cause::Miss,
                file,
                line,
                message: eaten.message,
                at: eaten.at,
                fix: eaten.fix,
            };
        }
        let (file, line) = spot(path);
        Problem {
            cause: Cause::Miss,
            file,
            line,
            message: format!("{path} removes nothing: it does not reach the material"),
            at: path.clone(),
            fix: "`join it in FACE` sinks it into a face".to_owned(),
        }
    });
    let crossed = seen.crossed.iter().cloned();
    checks.chain(clashes).chain(crossed).chain(misses).collect()
}

#[cfg(test)]
#[path = "record.test.rs"]
mod tests;
