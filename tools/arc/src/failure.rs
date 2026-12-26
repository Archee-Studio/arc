use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

use arc_design::{Ask, Gap, Lever, Library, Line, Spot, Study, attempt};
use arc_rules::CompiledRules;
use arc_solid::Body;
use serde::Serialize;

use crate::conflict::{Conflict, proven};
use crate::tune::lever::{Remedy, Search, faults, marks};
use crate::verify::judged;

const BUDGET: Duration = Duration::from_millis(1800);
const MOST: usize = 8;
const PAIRS: usize = 4;
const MAX_BUDGET_MS: u64 = 86_400_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RepairLimits {
    pub(crate) budget: Duration,
    pub(crate) most: usize,
    pub(crate) pairs: usize,
}

impl Default for RepairLimits {
    fn default() -> Self {
        Self {
            budget: BUDGET,
            most: MOST,
            pairs: PAIRS,
        }
    }
}

fn parse_u64(raw: Option<&str>) -> Option<u64> {
    raw?.trim().parse::<u64>().ok()
}

fn parse_usize(raw: Option<&str>) -> Option<usize> {
    raw?.trim().parse::<usize>().ok()
}

impl RepairLimits {
    pub(crate) fn from_lookup<F>(lookup: F) -> Self
    where
        F: Fn(&str) -> Option<String>,
    {
        let defaults = Self::default();
        let budget = parse_u64(lookup("ARC_REPAIR_BUDGET_MS").as_deref())
            .map_or(defaults.budget, |ms| {
                Duration::from_millis(ms.min(MAX_BUDGET_MS))
            });
        let most = parse_usize(lookup("ARC_REPAIR_MOST").as_deref()).unwrap_or(defaults.most);
        let pairs = parse_usize(lookup("ARC_REPAIR_PAIRS").as_deref()).unwrap_or(defaults.pairs);
        Self {
            budget,
            most,
            pairs,
        }
    }

    pub(crate) fn from_env() -> Self {
        Self::from_lookup(|name| std::env::var(name).ok())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Answer {
    WayOut,
    Conflict,
    NotFound,
    Stopped,
    NotSearched,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct Failure {
    pub(crate) file: String,
    pub(crate) line: usize,
    pub(crate) at: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) also: Vec<String>,
    pub(crate) test: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) say: Option<String>,
    pub(crate) detail: String,
    #[serde(flatten, skip_serializing_if = "Option::is_none")]
    pub(crate) gap: Option<Gap>,
    pub(crate) inputs: Vec<Lever>,
    pub(crate) answer: Answer,
    pub(crate) ways: Vec<Remedy>,
    pub(crate) needs_agreement: Vec<Remedy>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) conflict: Option<Conflict>,
    pub(crate) designs_tried: usize,
    #[serde(skip)]
    step: Vec<String>,
    #[serde(skip)]
    index: Vec<usize>,
}

fn failed(design: &arc_design::Design, verdicts: &[arc_rules::Verdict]) -> Vec<Failure> {
    let blank = |index: usize| Failure {
        file: String::new(),
        line: 0,
        at: String::new(),
        also: Vec::new(),
        test: String::new(),
        say: None,
        detail: String::new(),
        gap: None,
        inputs: Vec::new(),
        answer: Answer::NotSearched,
        ways: Vec::new(),
        needs_agreement: Vec::new(),
        conflict: None,
        designs_tried: 0,
        step: Vec::new(),
        index: vec![index],
    };
    let checks = design.checks.iter().enumerate();
    let checks = checks.filter(|(_, check)| !check.pass);
    let checks = checks.map(|(index, check)| Failure {
        file: check.file.clone(),
        line: check.line,
        at: check.path.clone(),
        test: check.test.clone(),
        say: check.say.clone(),
        detail: check.detail.clone(),
        gap: check.tried.as_ref().and_then(|tried| tried.gap.clone()),
        step: check.tried.iter().map(|tried| tried.step.clone()).collect(),
        ..blank(index)
    });
    let tests = verdicts.iter().enumerate();
    let tests = tests.filter(|(_, verdict)| !verdict.pass);
    let tests = tests.map(|(index, verdict)| Failure {
        file: verdict.file.clone(),
        line: verdict.line,
        at: verdict.on.join(" and "),
        test: verdict.rule.clone(),
        say: verdict.say.clone(),
        detail: verdict.detail.clone(),
        gap: verdict.gap.clone(),
        step: verdict.reads.clone(),
        ..blank(design.checks.len() + index)
    });
    checks.chain(tests).collect()
}

struct Field<'s> {
    study: &'s Study,
    search: &'s Search<'s>,
    lines: Vec<(usize, &'s [Line])>,
    steps: BTreeMap<usize, Vec<String>>,
    pairs_cap: usize,
}

impl Field<'_> {
    fn under(&self, index: usize) -> Vec<&Lever> {
        let steps = self.steps.get(&index).map_or(&[][..], Vec::as_slice);
        let found = self.study.under(steps).into_iter();
        found.filter_map(|at| self.study.levers.get(at)).collect()
    }

    fn pairs(&self, levers: &[&Lever], single: &[Remedy], target: &[usize]) -> Vec<Remedy> {
        if self.pairs_cap == 0 {
            return Vec::new();
        }
        let spot = |way: &Remedy| way.moves.last().map(|one| one.spot);
        let mut out: Vec<Remedy> = Vec::new();
        for way in single.iter().filter(|way| !way.broken.is_empty()) {
            let Some(lever) = levers.iter().find(|lever| spot(way) == Some(lever.spot)) else {
                continue;
            };
            let Some(first) = self.search.edge(lever, way) else {
                continue;
            };
            let others = levers.iter().filter(|other| other.spot != lever.spot);
            for other in others {
                if out.len() >= self.pairs_cap {
                    return out;
                }
                let found = self.search.way(std::slice::from_ref(&first), other, target);
                let known = |way: &Remedy| out.iter().any(|one| one.same(way));
                let found = found.filter(|way| way.clean() && !known(way));
                out.extend(found);
            }
        }
        out
    }

    fn conflict(&self, target: usize, single: &[Remedy], asks: &[Remedy]) -> Option<Conflict> {
        let fixed = self.study.levers.iter().filter(|lever| !lever.free());
        let fixed: BTreeMap<Spot, f64> = fixed
            .filter_map(|lever| Some((lever.spot, lever.value.number()?.base)))
            .collect();
        let smallest = || asks.iter().filter(|way| way.clean()).cloned().collect();
        if let Some(found) = proven(target, &self.lines, &fixed) {
            return Some(Conflict {
                checks: self.search.texts(&found),
                proven: true,
                smallest_changes: smallest(),
            });
        }
        let met: BTreeSet<usize> = single
            .iter()
            .flat_map(|way| way.broken.iter().copied())
            .collect();
        if met.is_empty() {
            return None;
        }
        let found: Vec<usize> = std::iter::once(target).chain(met).collect();
        Some(Conflict {
            checks: self.search.texts(&found),
            proven: false,
            smallest_changes: smallest(),
        })
    }

    fn settle(&self, failure: &mut Failure) {
        let target = failure.index.as_slice();
        let Some(first) = target.first().copied() else {
            return;
        };
        let levers = self.under(first);
        let tried = self.search.tried.get();
        let (free, held): (Vec<&Lever>, Vec<&Lever>) =
            levers.into_iter().partition(|lever| lever.free());
        let search = |levers: &[&Lever]| -> Vec<Remedy> {
            let ways = levers.iter();
            let mut ways: Vec<Remedy> = ways
                .filter_map(|lever| self.search.way(&[], lever, target))
                .collect();
            ways.iter_mut().for_each(|way| self.search.shape(way));
            ways.sort_by(|a, b| {
                (!a.clean())
                    .cmp(&!b.clean())
                    .then(a.change.total_cmp(&b.change))
            });
            ways
        };
        failure.ways = search(&free);
        failure.needs_agreement = search(&held);
        if !failure.ways.iter().any(Remedy::clean) {
            let mut pairs = self.pairs(&free, &failure.ways, target);
            pairs.iter_mut().for_each(|way| self.search.shape(way));
            pairs.retain(Remedy::clean);
            pairs.append(&mut failure.ways);
            failure.ways = pairs;
        }
        failure.designs_tried = self.search.tried.get() - tried;
        failure.answer = if failure.ways.iter().any(Remedy::clean) {
            Answer::WayOut
        } else {
            failure.conflict = self.conflict(first, &failure.ways, &failure.needs_agreement);
            match &failure.conflict {
                Some(conflict) if conflict.proven => Answer::Conflict,
                _ if self.search.stopped.get() => Answer::Stopped,
                Some(_) => Answer::Conflict,
                None => Answer::NotFound,
            }
        };
    }
}

pub(crate) fn failures(
    library: &Library,
    part: Option<&str>,
    (rules, bodies): (&[CompiledRules], &[Body]),
) -> Vec<Failure> {
    failures_with_limits(library, part, (rules, bodies), RepairLimits::from_env())
}

pub(crate) fn failures_with_limits(
    library: &Library,
    part: Option<&str>,
    (rules, bodies): (&[CompiledRules], &[Body]),
    limits: RepairLimits,
) -> Vec<Failure> {
    let start = Instant::now();
    let ask = Ask {
        study: true,
        ..crate::engine::ask()
    };
    let Ok((design, _)) = attempt(library, part, &ask) else {
        return Vec::new();
    };
    let Ok(judged) = judged(&design, bodies, rules) else {
        return Vec::new();
    };
    let out = failed(&design, &judged.verdicts);
    let Some(study) = design.study.as_deref() else {
        return out;
    };
    let mut groups: Vec<Failure> = Vec::new();
    for mut one in out {
        one.inputs = study
            .under(&one.step)
            .iter()
            .filter_map(|at| study.levers.get(*at))
            .cloned()
            .collect();
        let same = |known: &&mut Failure| {
            (&known.file, known.line, &known.detail, &known.inputs)
                == (&one.file, one.line, &one.detail, &one.inputs)
        };
        match groups.iter_mut().find(same) {
            Some(known) => {
                known.also.push(one.at);
                known.index.extend(one.index);
            }
            None => groups.push(one),
        }
    }
    let mut out = groups;
    let end = start.checked_add(limits.budget).unwrap_or(start + BUDGET);
    let search = Search::new(
        (library, part, rules),
        (marks(&design, &judged.verdicts), faults(&design, bodies)),
        end,
    );
    let checks = design.checks.iter().enumerate();
    let mut steps: BTreeMap<usize, Vec<String>> = checks
        .clone()
        .filter_map(|(index, check)| Some((index, vec![check.tried.as_ref()?.step.clone()])))
        .collect();
    for one in &out {
        steps.extend(one.index.iter().map(|index| (*index, one.step.clone())));
    }
    let field = Field {
        study,
        search: &search,
        lines: checks
            .filter_map(|(index, check)| Some((index, check.tried.as_ref()?.lines.as_deref()?)))
            .collect(),
        steps,
        pairs_cap: limits.pairs,
    };
    let cap = out.len().min(limits.most);
    let mut left = u32::try_from(cap).unwrap_or(1);
    for failure in out.iter_mut().take(cap) {
        let now = Instant::now();
        let share = end.saturating_duration_since(now) / left.max(1);
        search.end.set(now + share);
        search.stopped.set(false);
        field.settle(failure);
        left = left.saturating_sub(1);
    }
    out
}

#[cfg(test)]
#[path = "failure.test.rs"]
mod tests;
