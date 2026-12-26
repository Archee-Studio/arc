use std::collections::BTreeSet;

use arc_design::{Design, Node, Quantity, Value, evaluate, explain};
use arc_syntax::{Need, Report, Source, Span, expression, parse};
use serde::Serialize;

use crate::{Judgement, judge_parsed, line};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpecScope {
    Folder,
    SingleFile,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    Person,
    Source(String),
    Assumed,
    Measured,
}

const SOURCE_PREFIXES: [&str; 5] = ["source:", "file:", "upload:", "drawing:", "document:"];

impl Origin {
    pub fn parse(raw: &str) -> Result<Self, &'static str> {
        let trimmed = raw.trim();
        match trimmed {
            "person" => Ok(Self::Person),
            "assumed" => Ok(Self::Assumed),
            "measured" => Ok(Self::Measured),
            "source" | "file" | "upload" | "drawing" | "document" => {
                Err("needs a reference, e.g. `source: ISO 1101` or `file: input.pdf, page 2`")
            }
            other => {
                for prefix in SOURCE_PREFIXES {
                    if let Some(rest) = other.strip_prefix(prefix) {
                        let reference = rest.trim();
                        if reference.is_empty() {
                            return Err(
                                "source reference is empty, e.g. `source: ISO 1101` or `file: input.pdf, page 2`",
                            );
                        }
                        return Ok(Self::Source(reference.to_owned()));
                    }
                }
                Err(
                    "expected `person`, `assumed`, `measured`, or a reference like `source: ISO 1101` / `file: input.pdf, page 2`",
                )
            }
        }
    }

    #[must_use]
    pub fn label(&self) -> String {
        match self {
            Self::Person => "person".to_owned(),
            Self::Assumed => "assumed".to_owned(),
            Self::Measured => "measured".to_owned(),
            Self::Source(reference) => format!("source: {reference}"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum VerifyMethod {
    Rule,
    Analysis,
    Inspection,
    Test,
}

impl VerifyMethod {
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim() {
            "rule" => Some(Self::Rule),
            "analysis" => Some(Self::Analysis),
            "inspection" => Some(Self::Inspection),
            "test" => Some(Self::Test),
            _ => None,
        }
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Rule => "rule",
            Self::Analysis => "analysis",
            Self::Inspection => "inspection",
            Self::Test => "test",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum NeedStatus {
    Satisfied,
    Failed(String),
    Open(String),
    PendingPhysicalTest,
}

impl NeedStatus {
    #[must_use]
    pub fn label(&self) -> String {
        match self {
            Self::Satisfied => "satisfied".to_owned(),
            Self::Failed(reason) => format!("failed: {reason}"),
            Self::Open(reason) => format!("open: {reason}"),
            Self::PendingPhysicalTest => "pending physical test".to_owned(),
        }
    }

    #[must_use]
    pub const fn is_open(&self) -> bool {
        !matches!(self, Self::Satisfied)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct NeedEntry {
    pub id: String,
    pub must: String,
    pub given_by: Origin,
    pub verified_by: VerifyMethod,
    pub rule: Option<String>,
    pub check: Option<String>,
    pub status: NeedStatus,
    pub file: String,
    pub line: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct SpecReport {
    pub needs: Vec<NeedEntry>,
}

impl SpecReport {
    #[must_use]
    pub fn has_failures(&self) -> bool {
        self.needs
            .iter()
            .any(|need| matches!(need.status, NeedStatus::Failed(_)))
    }

    #[must_use]
    pub fn satisfied_count(&self) -> usize {
        self.needs
            .iter()
            .filter(|need| matches!(need.status, NeedStatus::Satisfied))
            .count()
    }

    #[must_use]
    pub fn failed_count(&self) -> usize {
        self.needs
            .iter()
            .filter(|need| matches!(need.status, NeedStatus::Failed(_)))
            .count()
    }

    #[must_use]
    pub fn open_count(&self) -> usize {
        self.needs
            .iter()
            .filter(|need| matches!(need.status, NeedStatus::Open(_)))
            .count()
    }

    #[must_use]
    pub fn pending_test_count(&self) -> usize {
        self.needs
            .iter()
            .filter(|need| matches!(need.status, NeedStatus::PendingPhysicalTest))
            .count()
    }

    pub fn open_needs(&self) -> impl Iterator<Item = &NeedEntry> {
        self.needs.iter().filter(|need| need.status.is_open())
    }
}

struct EvalCtx<'a> {
    design: &'a Design,
    known_rules: &'a BTreeSet<String>,
    judgement: &'a Judgement,
    scope: SpecScope,
}

fn node_value(node: &Node, name: &str) -> Option<Value> {
    match name {
        "name" => Some(Value::Text(node.name.clone())),
        "path" => Some(Value::Text(node.path.clone())),
        "of" => Some(Value::Text(node.of.clone())),
        "copies" => {
            let count = node.poses.iter().fold(0.0, |count, _| count + 1.0);
            Some(Value::Number(Quantity::plain(count)))
        }
        "assumed" if node.fact(name).is_none() => {
            let count = u32::try_from(node.assumed()).unwrap_or(u32::MAX);
            Some(Value::Number(Quantity::plain(f64::from(count))))
        }
        _ => node
            .facts
            .iter()
            .find(|fact| fact.name == name)
            .map(|fact| fact.value.clone()),
    }
}

fn lookup_root(root: &Node, text: &str) -> Option<Value> {
    let mut parts = text.split('.').filter(|part| !part.is_empty());
    let mut first = parts.next()?;
    let mut node = root;
    let mut value: Option<Value> = None;
    if first == root.name
        && let Some(next) = parts.next()
    {
        first = next;
    }
    if let Some(child) = root.nodes.iter().find(|child| child.name == first) {
        node = child;
    } else {
        value = Some(node_value(root, first)?);
    }
    for name in parts {
        if let Some(found) = &value {
            value = Some(found.field(name)?.clone());
        } else if let Some(child) = node.nodes.iter().find(|child| child.name == name) {
            node = child;
        } else {
            value = Some(node_value(node, name)?);
        }
    }
    value.or_else(|| Some(Value::Text(node.path.clone())))
}

enum RuleCheck {
    Passed,
    Unmatched,
    Failed(String),
}

fn check_rule_ref(
    rule_name: &str,
    known_rules: &BTreeSet<String>,
    judgement: &Judgement,
) -> RuleCheck {
    if !known_rules.contains(rule_name) {
        return RuleCheck::Failed(format!("unknown rule `{rule_name}`"));
    }
    let mut seen = false;
    for verdict in judgement.verdicts.iter().filter(|v| v.rule == rule_name) {
        seen = true;
        if !verdict.pass {
            return RuleCheck::Failed(format!("rule `{rule_name}` failed: {}", verdict.detail));
        }
    }
    if !seen {
        return RuleCheck::Unmatched;
    }
    RuleCheck::Passed
}

fn check_expr(design: &Design, source_name: &str, check_text: &str) -> Result<(), String> {
    let check_source = Source::new(source_name, check_text);
    let (expr, reports) = expression(&check_source);
    let Some(expr) = expr else {
        let message = reports.first().map_or_else(
            || "invalid check expression".to_owned(),
            |r| r.message.clone(),
        );
        return Err(message);
    };
    if let Some(report) = reports.first() {
        return Err(report.message.clone());
    }
    let names = |text: &str| lookup_root(&design.root, text);
    let value = evaluate(&expr, &check_source, &names).map_err(|report| report.message)?;
    match value.flag() {
        Some(true) => Ok(()),
        Some(false) => {
            let eval = |part: &arc_syntax::Expr| evaluate(part, &check_source, &names).ok();
            Err(explain(&check_source, &expr, &eval))
        }
        None => Err(format!("check needs true or false, got {}", value.what())),
    }
}

fn unmatched_status(rule_name: &str, scope: SpecScope) -> NeedStatus {
    match scope {
        SpecScope::SingleFile => NeedStatus::Open(format!(
            "not applicable to this file (rule `{rule_name}` matched nothing here); verify the folder for full spec"
        )),
        SpecScope::Folder => NeedStatus::Failed(format!("rule `{rule_name}` matched nothing")),
    }
}

fn evaluate_status(
    method: VerifyMethod,
    rule_ref: Option<&str>,
    check_ref: Option<&str>,
    ctx: &EvalCtx<'_>,
    source_name: &str,
) -> NeedStatus {
    match method {
        VerifyMethod::Test => NeedStatus::PendingPhysicalTest,
        VerifyMethod::Rule => {
            let Some(rule_name) = rule_ref else {
                return NeedStatus::Failed("missing rule reference".to_owned());
            };
            match check_rule_ref(rule_name, ctx.known_rules, ctx.judgement) {
                RuleCheck::Passed => {}
                RuleCheck::Unmatched => return unmatched_status(rule_name, ctx.scope),
                RuleCheck::Failed(reason) => return NeedStatus::Failed(reason),
            }
            if let Some(check_text) = check_ref
                && let Err(reason) = check_expr(ctx.design, source_name, check_text)
            {
                return NeedStatus::Failed(reason);
            }
            NeedStatus::Satisfied
        }
        VerifyMethod::Analysis | VerifyMethod::Inspection => {
            if rule_ref.is_none() && check_ref.is_none() {
                return NeedStatus::Open("unverified need".to_owned());
            }
            if let Some(rule_name) = rule_ref {
                match check_rule_ref(rule_name, ctx.known_rules, ctx.judgement) {
                    RuleCheck::Passed => {}
                    RuleCheck::Unmatched => return unmatched_status(rule_name, ctx.scope),
                    RuleCheck::Failed(reason) => return NeedStatus::Failed(reason),
                }
            }
            if let Some(check_text) = check_ref
                && let Err(reason) = check_expr(ctx.design, source_name, check_text)
            {
                return NeedStatus::Failed(reason);
            }
            NeedStatus::Satisfied
        }
    }
}

fn required<'a>(
    slot: &'a Option<(String, Span)>,
    field: &str,
    need: &Need,
    source: &Source,
    reports: &mut Vec<Report>,
) -> Option<(&'a str, Span)> {
    match slot {
        Some((text, span)) => Some((text.as_str(), *span)),
        None => {
            reports.push(Report::new(
                source,
                need.name.span,
                format!("need `{}` is missing `{field}`", need.name.text),
                format!("add `{field} = \"...\"` inside `need {}`", need.name.text),
            ));
            None
        }
    }
}

fn compile_need(
    need: &Need,
    source: &Source,
    seen_ids: &mut BTreeSet<String>,
    reports: &mut Vec<Report>,
) -> Option<(Origin, VerifyMethod, String)> {
    if !seen_ids.insert(need.name.text.clone()) {
        reports.push(Report::new(
            source,
            need.name.span,
            format!("duplicate need `{}`", need.name.text),
            "give each need a unique identifier",
        ));
        return None;
    }
    let must = required(&need.must, "must", need, source, reports).map(|(text, _)| text.to_owned());
    let origin =
        required(&need.given_by, "given_by", need, source, reports).and_then(|(raw, span)| {
            match Origin::parse(raw) {
                Ok(origin) => Some(origin),
                Err(fix) => {
                    reports.push(Report::new(
                        source,
                        span,
                        format!(
                            "invalid `given_by` value `{raw}` in need `{}`",
                            need.name.text
                        ),
                        fix,
                    ));
                    None
                }
            }
        });
    let method = required(&need.verified_by, "verified_by", need, source, reports).and_then(
        |(raw, span)| match VerifyMethod::parse(raw) {
            Some(method) => Some(method),
            None => {
                reports.push(Report::new(
                    source,
                    span,
                    format!(
                        "invalid `verified_by` value `{raw}` in need `{}`",
                        need.name.text
                    ),
                    "expected `rule`, `analysis`, `inspection`, or `test`",
                ));
                None
            }
        },
    );
    match (origin, method, must) {
        (Some(origin), Some(method), Some(must)) => Some((origin, method, must)),
        _ => None,
    }
}

pub fn check_needs(design: &Design, source: &Source) -> Result<SpecReport, Vec<Report>> {
    check_needs_all(design, &[source])
}

pub fn check_needs_all(design: &Design, sources: &[&Source]) -> Result<SpecReport, Vec<Report>> {
    check_needs_scoped(design, sources, SpecScope::Folder)
}

pub fn check_needs_scoped(
    design: &Design,
    sources: &[&Source],
    scope: SpecScope,
) -> Result<SpecReport, Vec<Report>> {
    let mut reports = Vec::new();
    let mut known_rules = BTreeSet::new();
    let mut judgement = Judgement::default();
    let mut parsed = Vec::with_capacity(sources.len());

    for source in sources {
        let (file, file_reports) = parse(source);
        reports.extend(file_reports);
        for rule in &file.rules {
            known_rules.insert(rule.name.text.clone());
        }
        parsed.push((*source, file));
    }

    for (source, file) in &parsed {
        match judge_parsed(design, source, file, Vec::new()) {
            Ok(found) => {
                judgement.verdicts.extend(found.verdicts);
                judgement.idle.extend(found.idle);
                judgement.reached.extend(found.reached);
            }
            Err(judge_reports) => reports.extend(judge_reports),
        }
    }

    let mut seen_ids = BTreeSet::new();
    let mut compiled = Vec::new();
    for (source, file) in &parsed {
        for need in &file.needs {
            if let Some((given_by, verified_by, must)) =
                compile_need(need, source, &mut seen_ids, &mut reports)
            {
                compiled.push((*source, need, given_by, verified_by, must));
            }
        }
    }

    if !reports.is_empty() {
        return Err(reports);
    }

    let ctx = EvalCtx {
        design,
        known_rules: &known_rules,
        judgement: &judgement,
        scope,
    };
    let needs = compiled
        .into_iter()
        .map(|(source, need, given_by, verified_by, must)| {
            let rule = need.rule.as_ref().map(|(text, _)| text.clone());
            let check = need.check.as_ref().map(|(text, _)| text.clone());
            let status = evaluate_status(
                verified_by,
                rule.as_deref(),
                check.as_deref(),
                &ctx,
                &source.name,
            );
            NeedEntry {
                id: need.name.text.clone(),
                must,
                given_by,
                verified_by,
                rule,
                check,
                status,
                file: source.name.clone(),
                line: line(source, need.name.span),
            }
        })
        .collect();

    Ok(SpecReport { needs })
}
