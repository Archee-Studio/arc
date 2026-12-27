mod audit;
mod brief;
mod carry;
mod cascade;
pub(crate) mod clash_fix;
mod code;
pub(crate) mod contract;
mod cut;
mod decision;
mod diagnostics;
pub(crate) mod domain;
pub(crate) mod domain_cache;
mod dupe;
mod fast;
mod gdt;
mod headroom;
mod junction;
mod lint;
pub(crate) mod m6_patch;
mod migrate;
mod miss;
mod only;
mod policy;
mod upgrade;
pub(crate) use junction::{same_axis, turned_span};
pub(crate) use policy::Policy;
pub(crate) mod single;
mod slim;
mod teeth;
mod through;
mod topo;
mod witness;

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use arc_design::{Assumption, Design, Library, Node, moved};
use arc_rules::{CompiledRules, Judgement, Verdict, judge_compiled};
use arc_solid::Body;
use arc_syntax::Lines as _;
use arc_syntax::{Report as Wrong, Source};
use serde::Serialize;

use crate::Problem;
use crate::ask::{assume, next, note::Note};
use crate::body::clash::{Clash, Seen, look_in};
use crate::engine::{self, Run, Shown};
use crate::failure::{Failure, failures};
use crate::folder::{
    cache::laid,
    find::{self, Broken},
    outline,
    project::{FsStore, LoadedProject},
    record,
};
use crate::gap::{
    absent::absent,
    pull,
    stale::stale,
    stray,
    unchecked::{self, Unchecked},
};
use crate::show::owed::{self, Sheet};
use crate::show::steps::{self, Order, Yard};
use crate::show::weigh::fill;
use crate::strength;
use crate::train;
use arc_prove::{M6Summary, ProofSummary, VerificationCertificate};
use only::{Parts, Slice, tally};
use slim::{DesignView, Folder, folder_json};

type Ending = Result<(String, bool), Broken>;

pub(crate) fn place(design: &Design, path: &str) -> String {
    design
        .line(path)
        .map_or_else(String::new, |(file, line)| format!("{file}:{line} "))
}

pub(crate) use audit::{
    Format as AuditFormat, Gate as AuditGate, run_with_policy as audit_with_policy,
};
pub(crate) use carry::carry;
pub(crate) use cascade::{Errors as CascadeErrors, filter_reports, shown_reports};
pub(crate) use diagnostics::render_broken as diagnostics_broken;
pub(crate) use fast::{HeadroomMode, Mode as FastMode, View as FastView, fast};
pub(crate) use migrate::tidy;
pub(crate) use miss::{eaten, misses};
pub(crate) use only::{Detail, Only, Show};
pub(crate) use upgrade::{Migration, migrate};

pub(crate) fn under(path: &str, root: &str) -> bool {
    path.strip_prefix(root)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(['.', '#']))
}

pub(crate) fn compile_rules(sources: &[Arc<Source>]) -> Vec<CompiledRules> {
    sources.iter().map(CompiledRules::parse).collect()
}

pub(crate) fn judged(
    design: &Design,
    bodies: &[Body],
    rules: &[CompiledRules],
) -> Result<Judgement, Vec<Wrong>> {
    let mut weighed: Option<Design> = None;
    let mut told: Option<Vec<Node>> = None;
    let mut all = Judgement::default();
    for compiled in rules {
        if compiled.is_heavy() && weighed.is_none() {
            let mut full = design.clone();
            fill(&mut full, bodies);
            weighed = Some(full);
        }
        let current = weighed.as_ref().unwrap_or(design);
        let combined = if compiled.has_drawn() && !bodies.is_empty() {
            let nodes = told.get_or_insert_with(|| {
                let sheet = laid::compose(current, bodies);
                sheet
                    .0
                    .told
                    .iter()
                    .cloned()
                    .map(|one| Node::told(one.kind, one.name, one.facts))
                    .collect()
            });
            let mut full = current.clone();
            full.root.nodes.extend(nodes.iter().cloned());
            Some(full)
        } else {
            None
        };
        let found = judge_compiled(compiled, combined.as_ref().unwrap_or(current))?;
        all.verdicts.extend(found.verdicts);
        all.idle.extend(found.idle);
        all.reached.extend(found.reached);
    }
    Ok(all)
}

fn folder(path: &str, rules: &[String], show: Show<'_>) -> Ending {
    let dir = Path::new(path);
    let project = LoadedProject::load(dir, rules, &FsStore)?;
    if project.files.is_empty() && project.rules.is_empty() {
        return Err(outline::bare(path).into());
    }
    let record = project.record();
    let rule_sources = project.rule_sources();
    let mut found = project.judge(&rule_sources);
    found.problems.extend(project.lock_problems());
    let (spec_problems, spec_unchecked) = project.check_specs(&found.designs);
    found.problems.extend(spec_problems);
    found
        .problems
        .extend(contract::check_all(&project.root, &found.designs));
    if !spec_unchecked.is_empty()
        && let Some(first) = found.unchecked.values_mut().next()
    {
        first.extend(spec_unchecked);
    }
    let bare = show.json && project.rules.is_empty();
    if let Some(first) = found.designs.values().next().filter(|_| bare) {
        found.notes.push(unchecked::bare(first));
    }
    for (name, design) in &found.designs {
        let count = found.unchecked.get(name).map_or(0, Vec::len);
        let ran = found.rules.get(name).map_or(0, Vec::len);
        show.policy.enforce(design, count, ran, &mut found.problems);
        found.notes.extend(migrate::deprecations(design));
    }
    show.policy
        .enforce_folder_rules(path, &found.unchecked, &mut found.problems);
    found
        .notes
        .extend(outline::misplaced(&project, &found.designs));
    let pass = found.pass()
        && !record.files.is_empty()
        && (!show.policy.strict || !found.designs.is_empty());
    let cascade_mode = show.policy.errors();
    let filtered = cascade::filter_with(&found.problems, show.detail, cascade_mode);
    diagnostics::strip_i18n(show.policy, &mut found.notes);
    let outcome = if pass {
        diagnostics::Outcome::Pass
    } else {
        diagnostics::Outcome::Fail
    };
    if let Some(d) = diagnostics::render_if(show.policy, outcome, &found.problems, &found.notes)? {
        return Ok((d, pass));
    }
    if show.policy.brief {
        let fmt = if show.json {
            brief::Format::Json
        } else {
            brief::Format::Text
        };
        let input = brief::FolderBrief {
            path,
            pass,
            found: &found,
            suppressed: filtered.suppressed,
        };
        return Ok((brief::render_folder(input, fmt)?, pass));
    }
    let skipped = unchecked::merged(&found.unchecked);
    if show.json && !show.all() {
        let parts = Parts {
            pass,
            problems: &found.problems,
            sheets: &[],
            notes: &found.notes,
            unchecked: &skipped,
            assumptions: found.assumptions.values().flatten().collect(),
        };
        return Ok((Slice::of(show, parts).json()?, pass));
    }
    if show.json {
        return Ok((
            folder_json(
                Folder {
                    pass,
                    found: &found,
                },
                show.detail,
                cascade_mode,
            )?,
            pass,
        ));
    }
    let mut out = String::new();
    if show.has(Only::Fail) {
        for problem in &filtered.shown {
            problem.show(&mut out, "fix: ");
        }
        if let Some(footer) = filtered.footer() {
            out.line(format_args!("{footer}"));
        }
    }
    for note in found.notes.iter().filter(|_| show.has(Only::Notes)) {
        note.show(&mut out);
    }
    let tests = found.rules.values().flatten();
    out.line(format_args!(
        "{}: {} files, {} designs, {} problems, {}",
        if pass { "pass" } else { "fail" },
        record.files.len(),
        found.designs.len(),
        found.problems.len(),
        tally(
            tests.clone().filter(|one| one.pass).count(),
            tests.count(),
            "rule test"
        )
    ));
    let shown = found
        .assumptions
        .iter()
        .filter(|_| show.has(Only::Assumptions));
    for (name, assumptions) in shown {
        if let Some(design) = found.designs.get(name) {
            assume::show(design, &[], assumptions, &mut out);
        }
    }
    if show.has(Only::Unchecked) {
        strength::show(&skipped, &mut out);
        unchecked::show(&skipped, show.detail, &mut out);
    }
    Ok((out, pass))
}

#[derive(Serialize)]
struct Report<'d> {
    pass: bool,
    design: DesignView<'d>,
    clashes: &'d [Clash],
    crossed: &'d [Problem],
    misses: &'d [String],
    strays: &'d [Problem],
    notes: Cow<'d, [Note]>,
    rules: &'d [Verdict],
    unchecked: &'d [Unchecked],
    #[serde(skip_serializing_if = "<[Failure]>::is_empty")]
    failures: &'d [Failure],
    #[serde(skip_serializing_if = "<[Assumption]>::is_empty")]
    assumptions: &'d [Assumption],
    #[serde(skip_serializing_if = "<[String]>::is_empty")]
    next: &'d [String],
    #[serde(skip_serializing_if = "<[Sheet]>::is_empty")]
    sheets: &'d [Sheet],
    assembly: &'d Order,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    stuck_witnesses: Vec<witness::PartWitness>,
    #[serde(skip_serializing_if = "cascade::is_zero")]
    suppressed_cascades: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    headroom: Option<Vec<headroom::RankedMargin>>,
    #[serde(skip_serializing_if = "<[ProofSummary]>::is_empty")]
    proofs: &'d [ProofSummary],
    #[serde(skip_serializing_if = "Option::is_none")]
    m6_audit: Option<&'d M6Summary>,
    #[serde(flatten)]
    engines: BTreeMap<&'static str, Option<Shown<'d>>>,
}

struct Findings<'d> {
    file: &'d str,
    design: &'d Design,
    bodies: &'d [Body],
    seen: &'d Seen,
    misses: &'d [String],
    strays: &'d [Problem],
    judged: &'d Judgement,
    runs: &'d [Run],
    broken: &'d [Problem],
    failures: &'d [Failure],
    unchecked: &'d [Unchecked],
    assumptions: &'d [Assumption],
    next: &'d [String],
    sheets: &'d [Sheet],
    order: &'d Order,
    prove: Option<&'d arc_prove::ProveOutput>,
}

impl Findings<'_> {
    fn pass(&self) -> bool {
        decision::Evidence {
            clashes: self.seen.clashes.len(),
            crossed: self.seen.crossed.len(),
            misses: self.misses.len(),
            strays: self.strays.len(),
            broken: self.broken.len(),
            locked: self.order.stuck.iter().map(|one| one.bodies.len()).sum(),
            unproven: self
                .unchecked
                .iter()
                .filter(|one| one.kind == unchecked::Skip::Strength)
                .count(),
            checks: self.design.checks.iter().all(|check| check.pass),
            rules: self.judged.verdicts.iter().all(|verdict| verdict.pass),
        }
        .pass()
    }

    fn gates_with(&self, stuck: &[witness::PartWitness]) -> Vec<Problem> {
        policy::gates(self.file, self.design, self.order, self.unchecked, stuck)
    }

    fn problems_with(&self, stuck: &[witness::PartWitness]) -> Vec<Problem> {
        let mut out = record::failed(
            self.file,
            self.design,
            self.seen,
            (self.misses, self.bodies),
        );
        out.extend(self.broken.iter().cloned());
        out.extend(self.strays.iter().cloned());
        out.extend(record::broken(self.design, self.judged));
        out.extend(self.gates_with(stuck));
        out
    }

    fn problems(&self) -> Vec<Problem> {
        let stuck = witness::stuck_witnesses(self.bodies, self.order);
        self.problems_with(&stuck)
    }

    fn json(&self, show: Show<'_>) -> Result<String, String> {
        let stuck = witness::stuck_witnesses(self.bodies, self.order);
        let all_problems = self.problems_with(&stuck);
        let dead = headroom::dead_checks(self.file, self.design);
        let notes = if dead.is_empty() {
            Cow::Borrowed(self.seen.notes.as_slice())
        } else {
            let mut merged = self.seen.notes.clone();
            merged.extend(dead);
            Cow::Owned(merged)
        };
        if !show.all() {
            let parts = Parts {
                pass: self.pass(),
                problems: &all_problems,
                sheets: self.sheets,
                notes: &notes,
                unchecked: self.unchecked,
                assumptions: self.assumptions.iter().collect(),
            };
            return Slice::of(show, parts).json();
        }
        let filtered = cascade::filter_with(&all_problems, show.detail, show.policy.errors());
        let suppress = filtered.suppressed > 0;
        let report = Report {
            pass: self.pass(),
            design: DesignView::of(self.design, show.detail),
            clashes: if suppress { &[] } else { &self.seen.clashes },
            crossed: if suppress { &[] } else { &self.seen.crossed },
            misses: if suppress { &[] } else { self.misses },
            strays: self.strays,
            notes,
            rules: if suppress { &[] } else { &self.judged.verdicts },
            unchecked: self.unchecked,
            failures: if suppress { &[] } else { self.failures },
            assumptions: self.assumptions,
            next: self.next,
            sheets: if suppress { &[] } else { self.sheets },
            assembly: self.order,
            stuck_witnesses: stuck,
            suppressed_cascades: filtered.suppressed,
            headroom: show
                .policy
                .headroom
                .then(|| headroom::rank(self.design, &self.judged.verdicts, 10)),
            proofs: self.prove.map_or(&[], |p| p.proofs.as_slice()),
            m6_audit: self.prove.and_then(|p| p.m6_audit.as_ref()),
            engines: engine::keys(self.runs),
        };
        let text = serde_json::to_string(&report).map_err(|err| format!("{err}\n"))?;
        Ok(format!("{text}\n"))
    }

    fn text(&self, show: Show<'_>) -> String {
        let (mut out, mut aside) = (String::new(), String::new());
        let strength = if show.has(Only::Unchecked) {
            &mut out
        } else {
            &mut aside
        };
        let open = if strength::show(self.unchecked, strength) {
            ", strength not proven"
        } else {
            ""
        };
        let fail = show.has(Only::Fail);
        let stuck = witness::stuck_witnesses(self.bodies, self.order);
        let all_problems = self.problems_with(&stuck);
        let filtered = cascade::filter_with(&all_problems, show.detail, show.policy.errors());
        let view = witness::FindingText {
            file: self.file,
            design: self.design,
            bodies: self.bodies,
            clashes: &self.seen.clashes,
            crossed: &self.seen.crossed,
            broken: self.broken,
            misses: self.misses,
            strays: self.strays,
            notes: &self.seen.notes,
            runs: self.runs,
            failures: self.failures,
            sheets: self.sheets,
            order: self.order,
            stuck: &stuck,
            filtered: &filtered,
        };
        witness::show_findings(&view, show, &mut out);
        let checks = &self.design.checks;
        let verdicts = &self.judged.verdicts;
        let held = checks.iter().filter(|check| check.pass).count();
        let kept = verdicts.iter().filter(|verdict| verdict.pass).count();
        let idle = match self.judged.idle.len() {
            0 => String::new(),
            1 => ", 1 rule tested nothing".to_owned(),
            many => format!(", {many} rules tested nothing"),
        };
        let order = if self.bodies.len() > 1 && self.seen.clashes.is_empty() {
            steps::told(self.order)
        } else {
            String::new()
        };
        let allowed = match self.seen.allowed {
            0 => String::new(),
            many => format!(" and {many} more that `overlap` hides"),
        };
        let adrift = match self.seen.adrift {
            0 => String::new(),
            many => format!(", {many} float free"),
        };
        if show.has(Only::Notes) {
            for note in headroom::dead_checks(self.file, self.design) {
                note.show(&mut out);
            }
        }
        out.line(format_args!(
            "{}: {} bodies placed{adrift}{order}, {} clashes{allowed}, {}{open}, {}{idle}",
            if self.pass() { "pass" } else { "fail" },
            self.bodies.len(),
            self.seen.clashes.len(),
            tally(held, checks.len(), "check"),
            tally(kept, verdicts.len(), "rule test"),
        ));
        train::quote(self.design, &mut out);
        if show.policy.headroom {
            headroom::show_ranked(self.design, verdicts, &mut out);
        } else if self.pass() {
            headroom::show(self.design, &mut out);
        }
        if let Some(output) = self.prove {
            arc_prove::show_summary(output, &mut out);
        }
        if show.has(Only::Assumptions) {
            assume::show(self.design, verdicts, self.assumptions, &mut out);
        }
        if show.has(Only::Unchecked) {
            unchecked::show(self.unchecked, show.detail, &mut out);
        }
        if fail {
            next::tell(self.next, &mut out);
        }
        out
    }
}

pub(crate) struct Verified {
    pub(crate) text: String,
    pub(crate) pass: bool,
    pub(crate) failed: Vec<Problem>,
    pub(crate) built: Option<(Design, Vec<Body>)>,
    pub(crate) library: Option<Library>,
    pub(crate) unchecked: usize,
    pub(crate) certificate: Option<VerificationCertificate>,
    pub(crate) sheets: Vec<owed::Sheet>,
    pub(crate) laid: Option<Arc<laid::Laid>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Keep {
    Drop,
    Built,
    Sample,
}

pub(crate) fn verify_with(
    file: &str,
    rules: &[String],
    part: Option<&str>,
    show: Show<'_>,
    params: Option<&str>,
    keep: Keep,
) -> Result<Verified, Broken> {
    if Path::new(file).is_dir() {
        if params.is_some() {
            return Err(Broken::Plain(
                "--params needs one .arcl file, not a folder\n".to_owned(),
            ));
        }
        let (text, pass) = folder(file, rules, show)?;
        return Ok(Verified {
            text,
            pass,
            failed: Vec::new(),
            built: None,
            library: None,
            unchecked: 0,
            certificate: None,
            sheets: Vec::new(),
            laid: None,
        });
    }
    let project = LoadedProject::load(Path::new(file), rules, &FsStore)?;
    let library = project.library(file)?;
    let swaps = match params {
        Some(source) => crate::tune::params::load(&library, part, source).map_err(Broken::Plain)?,
        None => Vec::new(),
    };
    let mut result = single::check(file, &project, &library, part, &swaps, show, keep)?;
    result.library = (keep == Keep::Built).then_some(library);
    Ok(result)
}

pub(crate) fn m6(sheet: &arc_cad::Sheet) -> M6Summary {
    let report = arc_cad::audit_m6(sheet);
    let (balloon_overlaps, text_overlaps, frame_touches, duplicate_overprints) = report.counts();
    M6Summary {
        clean: report.is_clean(),
        total: report.total(),
        balloon_overlaps,
        text_overlaps,
        frame_touches,
        duplicate_overprints,
    }
}
