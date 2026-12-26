mod agrees;
mod graph;
mod need;
pub mod standards;
mod strict;

use std::cell::{OnceCell, RefCell};
use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;
use std::sync::Arc;

pub use agrees::{Agreement, agrees, agrees_by_name};
use arc_design::{Design, Gap, KINDS, Node, Quantity, Value, evaluate, explain, gap, margin};
use arc_syntax::{Expr, File, Report, Rule, Source, Span, nearest, parse};
use graph::Graph;
pub use need::{
    NeedEntry, NeedStatus, Origin, SpecReport, SpecScope, VerifyMethod, check_needs,
    check_needs_all, check_needs_scoped,
};
use serde::Serialize;
pub use strict::{
    MUST_MATCH_PREFIX, MatchMode, dead_rule_checks, diagnose_idle, enforce_must_match,
    is_must_match,
};

pub const DRAWN: [&str; 6] = ["circle", "slope", "size", "shape", "input", "fault"];

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Verdict {
    pub rule: String,
    pub on: Vec<String>,
    pub pass: bool,
    pub detail: String,
    pub say: Option<String>,
    pub file: String,
    pub line: usize,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub rests: Vec<String>,
    #[serde(skip)]
    pub reads: Vec<String>,
    #[serde(skip)]
    pub margin: Option<f64>,
    #[serde(skip)]
    pub gap: Option<Gap>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub discrepancy: Option<Agreement>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize)]
pub struct Idle {
    pub rule: String,
    pub kinds: Vec<String>,
    pub file: String,
    pub line: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Judgement {
    pub verdicts: Vec<Verdict>,
    pub idle: Vec<Idle>,
    #[serde(skip)]
    pub reached: BTreeSet<String>,
}

#[derive(Clone, Debug)]
pub struct CompiledRules {
    source: Arc<Source>,
    file: File,
    reports: Vec<Report>,
    heavy: bool,
    drawn: bool,
}

impl CompiledRules {
    #[must_use]
    pub fn parse(source: &Arc<Source>) -> Self {
        let (file, reports) = parse(source);
        let heavy = ["mass", "volume", "area"]
            .iter()
            .any(|word| source.text.contains(word));
        let drawn = file
            .rules
            .iter()
            .flat_map(|rule| &rule.binds)
            .any(|(_, kind)| DRAWN.contains(&kind.text.as_str()));
        Self {
            source: Arc::clone(source),
            file,
            reports,
            heavy,
            drawn,
        }
    }

    #[must_use]
    pub fn source(&self) -> &Source {
        &self.source
    }

    #[must_use]
    pub fn file(&self) -> &File {
        &self.file
    }

    #[must_use]
    pub fn reports(&self) -> &[Report] {
        &self.reports
    }

    #[must_use]
    pub const fn is_heavy(&self) -> bool {
        self.heavy
    }

    #[must_use]
    pub const fn has_drawn(&self) -> bool {
        self.drawn
    }

    pub fn kinds(&self) -> impl Iterator<Item = &str> {
        let binds = self.file.rules.iter().flat_map(|rule| &rule.binds);
        let kinds = binds.map(|(_, kind)| kind.text.as_str());
        kinds.filter(|kind| {
            let shapes = KINDS.iter().map(|known| known.name);
            !shapes
                .chain(["part", "solid"])
                .chain(DRAWN)
                .any(|one| one == *kind)
        })
    }
}

type Bound<'a> = Vec<(&'a str, &'a Node)>;

fn rest(node: &Node, kind: &str) -> Option<Value> {
    let known = KINDS.iter().find(|known| known.name == node.of)?;
    let slot = known.slots.iter().find(|slot| slot.name == kind)?;
    Some(if slot.kind == "flag" {
        Value::Flag(false)
    } else {
        Value::Number(Quantity::length(0.0))
    })
}

#[derive(Clone, Default)]
struct Seen {
    rests: RefCell<BTreeSet<String>>,
    reads: Option<RefCell<Vec<String>>>,
    reached: Rc<RefCell<BTreeSet<String>>>,
}

fn node_role(node: &Node) -> Option<&str> {
    node.role
        .as_deref()
        .or_else(|| node.fact("role").and_then(Value::text))
        .filter(|text| !text.is_empty())
}

struct NodeIndex<'a> {
    parts: Vec<&'a Node>,
    solids: Vec<&'a Node>,
    by_of: HashMap<&'a str, Vec<&'a Node>>,
}

impl<'a> NodeIndex<'a> {
    fn build(nodes: &[&'a Node]) -> Self {
        let mut parts = Vec::new();
        let mut solids = Vec::new();
        let mut by_of: HashMap<&'a str, Vec<&'a Node>> = HashMap::new();
        for &node in nodes {
            if node.solid {
                solids.push(node);
            } else {
                parts.push(node);
            }
            by_of.entry(node.of.as_str()).or_default().push(node);
        }
        Self {
            parts,
            solids,
            by_of,
        }
    }

    fn of(&self, kind: &str) -> &[&'a Node] {
        match kind {
            "part" => &self.parts,
            "solid" => &self.solids,
            _ => self.by_of.get(kind).map_or(&[], Vec::as_slice),
        }
    }
}

fn look(
    bound: &Bound<'_>,
    text: &str,
    seen: &Seen,
    design: &Design,
    graph: &OnceCell<Graph>,
) -> Option<Value> {
    let (first, tail) = text.split_once('.').unwrap_or((text, ""));
    let mut node = bound
        .iter()
        .find(|(name, _)| *name == first)
        .map(|(_, node)| *node)?;
    let mut value: Option<Value> = None;
    for name in tail.split('.').filter(|name| !name.is_empty()) {
        if let Some(found) = &value {
            value = Some(found.field(name)?.clone());
        } else if let Some(child) = node.nodes.iter().find(|child| child.name == name) {
            node = child;
        } else {
            value = Some(match name {
                "name" => Value::Text(node.name.clone()),
                "path" => Value::Text(node.path.clone()),
                "of" => Value::Text(node.of.clone()),
                "role" => Value::Text(node_role(node).unwrap_or_default().to_owned()),
                "has_role" => Value::Flag(node_role(node).is_some()),
                "touches" => Value::List(
                    graph
                        .get_or_init(|| Graph::build(design))
                        .touches(&node.path)
                        .iter()
                        .cloned()
                        .map(Value::Text)
                        .collect(),
                ),
                "joined_to" => Value::List(
                    graph
                        .get_or_init(|| Graph::build(design))
                        .joined_to(&node.path)
                        .iter()
                        .cloned()
                        .map(Value::Text)
                        .collect(),
                ),
                "copies" => {
                    let count = node.poses.iter().fold(0.0, |count, _| count + 1.0);
                    Value::Number(Quantity::plain(count))
                }
                "assumed" if node.fact(name).is_none() => {
                    let count = u32::try_from(node.assumed()).unwrap_or(u32::MAX);
                    Value::Number(Quantity::plain(f64::from(count)))
                }
                _ => match node.facts.iter().find(|fact| fact.name == name) {
                    Some(fact) => {
                        seen.reached.borrow_mut().insert(node.path.clone());
                        seen.rests.borrow_mut().extend(node.grounds(fact));
                        if let Some(reads) = &seen.reads {
                            let path = format!("{}.{}", node.path, fact.name);
                            reads.borrow_mut().push(path);
                        }
                        fact.value.clone()
                    }
                    None => rest(node, name)?,
                },
            });
        }
    }
    value.or_else(|| Some(Value::Text(node.path.clone())))
}

fn every<'a>(rule: &'a Rule, index: &NodeIndex<'a>) -> Vec<Bound<'a>> {
    let mut out: Vec<Bound<'a>> = vec![Vec::new()];
    for (name, kind) in &rule.binds {
        let candidates = index.of(&kind.text);
        if candidates.is_empty() {
            return Vec::new();
        }
        let mut next = Vec::with_capacity(out.len().saturating_mul(candidates.len()));
        for bound in &out {
            for &node in candidates {
                if bound.iter().any(|(_, taken)| std::ptr::eq(*taken, node)) {
                    continue;
                }
                let mut bound = bound.clone();
                bound.push((name.text.as_str(), node));
                next.push(bound);
            }
        }
        out = next;
    }
    out
}

struct Judge<'s, 'd> {
    source: &'s Source,
    design: &'d Design,
    graph: OnceCell<Graph>,
    breaks: Vec<usize>,
    reports: Vec<Report>,
    reached: Rc<RefCell<BTreeSet<String>>>,
}

impl Judge<'_, '_> {
    fn line_of(&self, span: Span) -> usize {
        self.breaks.partition_point(|at| *at < span.start) + 1
    }

    fn flag(&mut self, expr: &Expr, bound: &Bound<'_>, seen: &Seen) -> Option<bool> {
        let names = |text: &str| look(bound, text, seen, self.design, &self.graph);
        let value = match evaluate(expr, self.source, &names) {
            Ok(value) => value,
            Err(report) => {
                if !self.reports.contains(&report) {
                    self.reports.push(report);
                }
                return None;
            }
        };
        if value.flag().is_none() {
            self.reports.push(Report::new(
                self.source,
                expr.span,
                format!("a rule needs true or false, got {}", value.what()),
                "write a test such as p.d > 5 mm",
            ));
        }
        value.flag()
    }

    fn rule(&mut self, rule: &Rule, index: &NodeIndex<'_>, out: &mut Judgement) {
        let mut seen = false;
        for bound in every(rule, index) {
            let chosen = Seen {
                reached: Rc::clone(&self.reached),
                ..Seen::default()
            };
            let keep = rule
                .filters
                .iter()
                .map(|test| self.flag(test, &bound, &chosen))
                .collect::<Option<Vec<bool>>>();
            if !keep.is_some_and(|keep| keep.into_iter().all(|keep| keep)) {
                continue;
            }
            seen = true;
            for test in &rule.checks {
                let read = Seen {
                    rests: chosen.rests.clone(),
                    reads: Some(RefCell::default()),
                    reached: Rc::clone(&self.reached),
                };
                let agrees_names = |text: &str| look(&bound, text, &read, self.design, &self.graph);
                if let Some(checked) = agrees::eval_call(test, self.source, &agrees_names) {
                    match checked {
                        Ok(agreement) => {
                            let pass = agreement.pass;
                            let reads = if pass {
                                Vec::new()
                            } else {
                                read.reads
                                    .map(|cells| cells.into_inner())
                                    .unwrap_or_default()
                            };
                            let rel_margin = agreement.tol_pct - agreement.rel_diff_pct;
                            out.verdicts.push(Verdict {
                                rule: rule.name.text.clone(),
                                on: bound.iter().map(|(_, node)| node.path.clone()).collect(),
                                pass,
                                detail: agreement.detail.clone(),
                                say: rule.say.clone(),
                                file: self.source.name.clone(),
                                line: self.line_of(test.span),
                                rests: read.rests.into_inner().into_iter().collect(),
                                reads,
                                margin: Some(rel_margin),
                                gap: None,
                                discrepancy: Some(agreement),
                            });
                        }
                        Err(report) => {
                            if !self.reports.contains(&report) {
                                self.reports.push(report);
                            }
                        }
                    }
                    continue;
                }
                let Some(pass) = self.flag(test, &bound, &read) else {
                    continue;
                };
                let cache: RefCell<HashMap<(usize, usize), Option<Value>>> = RefCell::default();
                let eval = |expr: &Expr| {
                    let key = (expr.span.start, expr.span.end);
                    if let Some(hit) = cache.borrow().get(&key) {
                        return hit.clone();
                    }
                    let names = |text: &str| look(&bound, text, &chosen, self.design, &self.graph);
                    let value = evaluate(expr, self.source, &names).ok();
                    cache.borrow_mut().insert(key, value.clone());
                    value
                };
                let (reads, gap) = if pass {
                    (Vec::new(), None)
                } else {
                    let reads = read
                        .reads
                        .map(|cells| cells.into_inner())
                        .unwrap_or_default();
                    let gap = gap(test, &eval);
                    (reads, gap)
                };
                out.verdicts.push(Verdict {
                    rule: rule.name.text.clone(),
                    on: bound.iter().map(|(_, node)| node.path.clone()).collect(),
                    pass,
                    detail: explain(self.source, test, &eval),
                    say: rule.say.clone(),
                    file: self.source.name.clone(),
                    line: self.line_of(test.span),
                    rests: read.rests.into_inner().into_iter().collect(),
                    reads,
                    margin: margin(test, &eval),
                    gap,
                    discrepancy: None,
                });
            }
        }
        if !seen {
            let kinds = rule.binds.iter().map(|(_, kind)| kind.text.clone());
            out.idle.push(Idle {
                rule: rule.name.text.clone(),
                kinds: kinds.collect(),
                file: self.source.name.clone(),
                line: self.line_of(rule.name.span),
            });
        }
    }
}

pub(crate) fn line(source: &Source, span: Span) -> usize {
    let before = source.text.get(..span.start).unwrap_or("");
    before.matches('\n').count() + 1
}

pub(crate) fn judge_parsed(
    design: &Design,
    source: &Source,
    file: &File,
    reports: Vec<Report>,
) -> Result<Judgement, Vec<Report>> {
    let breaks: Vec<usize> = source.text.match_indices('\n').map(|(at, _)| at).collect();
    let mut judge = Judge {
        source,
        design,
        graph: OnceCell::new(),
        breaks,
        reports,
        reached: Rc::default(),
    };
    let nodes: Vec<&Node> = design.root.walk().collect();
    let index = NodeIndex::build(&nodes);
    let mut out = Judgement::default();
    for rule in &file.rules {
        for (_, kind) in &rule.binds {
            let solids = KINDS.iter().map(|known| known.name);
            let known = solids.chain(["part", "solid"]).chain(DRAWN);
            let exists = known.clone().any(|name| name == kind.text)
                || index.by_of.contains_key(kind.text.as_str());
            if exists {
                continue;
            }
            if let Some(near) = nearest(&kind.text, known) {
                judge.reports.push(Report::new(
                    source,
                    kind.span,
                    format!("nothing is called `{}`", kind.text),
                    format!("did you mean `{near}`?"),
                ));
            }
        }
        judge.rule(rule, &index, &mut out);
    }
    if judge.reports.is_empty() {
        out.reached = judge.reached.take();
        Ok(out)
    } else {
        Err(judge.reports)
    }
}

pub fn judge_compiled(compiled: &CompiledRules, design: &Design) -> Result<Judgement, Vec<Report>> {
    judge_parsed(
        design,
        &compiled.source,
        &compiled.file,
        compiled.reports.clone(),
    )
}

pub fn judge(design: &Design, source: &Source) -> Result<Judgement, Vec<Report>> {
    let (file, reports): (File, Vec<Report>) = parse(source);
    judge_parsed(design, source, &file, reports)
}

#[cfg(test)]
#[path = "rules.test.rs"]
mod tests;
