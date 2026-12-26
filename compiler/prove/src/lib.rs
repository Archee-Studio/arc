mod bnb;
mod cert;
mod corners;
mod interval;
pub mod lean4;
mod sat;

use std::collections::{BTreeMap, BTreeSet};

use arc_design::{Design, Node, Value};
use arc_syntax::{Expr, ExprKind, Member, Pattern, RecordItem, Source};

pub use bnb::{MAX_BOXES, ProofVerdict, ProveConfig, prove_expr, prove_expr_with_config};
pub use cert::{
    CertificateInput, ClashEntry, M6Summary, MarginEntry, ProofSummary, SCHEMA_VERSION,
    VerificationCertificate, build_certificate, sha256_hex, verify_certificate_hash,
    write_certificate,
};
pub use corners::{
    CornerReport, MAX_CORNER_VARS, StackBounds, StackTerm, eval_corners, eval_corners_with_config,
    fit_interval, tolerance_stack,
};
pub use interval::{Interval, IntervalError};
pub use sat::{BoundConflict, sat_check};

fn collect_node_vars(
    node: &Node,
    prefix: &str,
    constants: &mut BTreeMap<String, f64>,
    tol_bounds: &mut BTreeMap<String, Interval>,
) {
    for fact in &node.facts {
        let full = if prefix.is_empty() {
            fact.name.clone()
        } else {
            format!("{prefix}.{}", fact.name)
        };
        if let Value::Number(qty) = &fact.value {
            if qty.base.is_finite() {
                constants.entry(full.clone()).or_insert(qty.base);
                constants.entry(fact.name.clone()).or_insert(qty.base);
            }
            if let Some(fit) = qty.fit.as_deref()
                && let Ok(iv) = fit_interval(qty.base, fit)
            {
                tol_bounds.insert(full, iv);
                tol_bounds.entry(fact.name.clone()).or_insert(iv);
            }
        }
    }
    for child in &node.nodes {
        let next = if prefix.is_empty() {
            child.name.clone()
        } else {
            format!("{prefix}.{}", child.name)
        };
        collect_node_vars(child, &next, constants, tol_bounds);
    }
}

fn collect_item_vars(item: &RecordItem, out: &mut BTreeSet<String>) {
    match item {
        RecordItem::Spread(expr) => collect_expr_vars(expr, out),
        RecordItem::Field(field) => collect_expr_vars(&field.value, out),
    }
}

fn collect_pattern_vars(pattern: &Pattern, out: &mut BTreeSet<String>) {
    match pattern {
        Pattern::Wild => {}
        Pattern::Value(expr) => collect_expr_vars(expr, out),
        Pattern::Range { start, end, .. } => {
            if let Some(start) = start {
                collect_expr_vars(start, out);
            }
            if let Some(end) = end {
                collect_expr_vars(end, out);
            }
        }
    }
}

fn collect_expr_vars(expr: &Expr, out: &mut BTreeSet<String>) {
    match &expr.kind {
        ExprKind::Path(path) => {
            out.insert(path.text());
        }
        ExprKind::Negate(inner) | ExprKind::Not(inner) => collect_expr_vars(inner, out),
        ExprKind::Binary(_, lhs, rhs) => {
            collect_expr_vars(lhs, out);
            collect_expr_vars(rhs, out);
        }
        ExprKind::Call { args, .. } | ExprKind::List(args) => {
            for arg in args {
                collect_expr_vars(arg, out);
            }
        }
        ExprKind::Record { fields, .. } => {
            for field in fields {
                collect_expr_vars(&field.value, out);
            }
        }
        ExprKind::Spread { items, .. } => {
            for item in items {
                collect_item_vars(item, out);
            }
        }
        ExprKind::Tolerance {
            nominal,
            upper,
            lower,
            symmetric,
        } => {
            collect_expr_vars(nominal, out);
            collect_expr_vars(upper, out);
            if !symmetric {
                collect_expr_vars(lower, out);
            }
        }
        ExprKind::Convert { value, .. } => collect_expr_vars(value, out),
        ExprKind::Comp { body, clauses } => {
            collect_expr_vars(body, out);
            for clause in clauses {
                collect_expr_vars(&clause.iter, out);
                for guard in &clause.guards {
                    collect_expr_vars(guard, out);
                }
            }
        }
        ExprKind::Range { start, end, .. } => {
            if let Some(start) = start {
                collect_expr_vars(start, out);
            }
            if let Some(end) = end {
                collect_expr_vars(end, out);
            }
        }
        ExprKind::In { value, target } => {
            collect_expr_vars(value, out);
            collect_expr_vars(target, out);
        }
        ExprKind::Match { value, arms } => {
            collect_expr_vars(value, out);
            for arm in arms {
                for pattern in &arm.patterns {
                    collect_pattern_vars(pattern, out);
                }
                collect_expr_vars(&arm.body, out);
            }
        }
        ExprKind::Coalesce(left, right) => {
            collect_expr_vars(left, out);
            collect_expr_vars(right, out);
        }
        ExprKind::HolePick { domain } => collect_expr_vars(domain, out),
        ExprKind::Approx {
            left, right, tol, ..
        } => {
            collect_expr_vars(left, out);
            collect_expr_vars(right, out);
            collect_expr_vars(tol, out);
        }
        ExprKind::With { scope, body } => {
            collect_expr_vars(scope, out);
            collect_expr_vars(body, out);
        }
        ExprKind::Anchor(path) => {
            if let Some(first) = path.names.first() {
                out.insert(first.text.clone());
            }
        }
        ExprKind::Where { body, bindings } => {
            collect_expr_vars(body, out);
            for field in bindings {
                collect_expr_vars(&field.value, out);
            }
        }
        ExprKind::Number { .. }
        | ExprKind::Text(_)
        | ExprKind::Flag(_)
        | ExprKind::None
        | ExprKind::Hole => {}
    }
}

fn summarize_verdict(
    path: String,
    check: String,
    method: &str,
    verdict: &ProofVerdict,
) -> ProofSummary {
    match verdict {
        ProofVerdict::Proved {
            boxes_checked,
            min_margin,
        } => ProofSummary {
            path,
            check,
            method: method.to_owned(),
            status: "proved".to_owned(),
            boxes_checked: *boxes_checked,
            min_margin: Some(*min_margin),
            detail: format!("proved over {boxes_checked} box(es), min margin {min_margin:.4}"),
        },
        ProofVerdict::Counterexample {
            witness,
            observed,
            bound,
        } => ProofSummary {
            path,
            check,
            method: method.to_owned(),
            status: "counterexample".to_owned(),
            boxes_checked: 1,
            min_margin: None,
            detail: format!(
                "counterexample observed={observed:.4} bound={bound:.4} at {witness:?}"
            ),
        },
        ProofVerdict::Undecided {
            remaining_boxes,
            worst_bound,
        } => ProofSummary {
            path,
            check,
            method: method.to_owned(),
            status: "undecided".to_owned(),
            boxes_checked: 0,
            min_margin: None,
            detail: format!(
                "undecided ({remaining_boxes} boxes left, worst bound {worst_bound:.4})"
            ),
        },
        ProofVerdict::Unsupported { reason } => ProofSummary {
            path,
            check,
            method: method.to_owned(),
            status: "unsupported".to_owned(),
            boxes_checked: 0,
            min_margin: None,
            detail: reason.clone(),
        },
    }
}

#[must_use]
pub fn prove_design(file: &str, design: &Design) -> Vec<ProofSummary> {
    prove_design_with_config(file, design, ProveConfig::default())
}

#[must_use]
pub fn prove_design_with_config(
    file: &str,
    design: &Design,
    config: ProveConfig,
) -> Vec<ProofSummary> {
    let Ok(text) = std::fs::read_to_string(file) else {
        return Vec::new();
    };
    prove_design_source_with_config(file, &text, design, config)
}

#[must_use]
pub fn prove_design_source(file: &str, text: &str, design: &Design) -> Vec<ProofSummary> {
    prove_design_source_with_config(file, text, design, ProveConfig::default())
}

#[must_use]
pub fn prove_design_source_with_config(
    file: &str,
    text: &str,
    design: &Design,
    config: ProveConfig,
) -> Vec<ProofSummary> {
    let source = Source::new(file, text.to_owned());
    let (parsed, reports) = arc_syntax::parse(&source);
    if !reports.is_empty() {
        return Vec::new();
    }
    let mut constants = BTreeMap::new();
    let mut tol_bounds = BTreeMap::new();
    collect_node_vars(&design.root, "", &mut constants, &mut tol_bounds);

    let mut summaries = Vec::new();
    let mut all_check_exprs: Vec<&Expr> = Vec::new();

    for part in &parsed.parts {
        if part.name.text != design.root.of && part.name.text != design.root.name {
            continue;
        }
        let mut part_checks: Vec<&Expr> = Vec::new();
        for member in &part.members {
            if let Member::Check { test, .. } = member {
                part_checks.push(test);
                all_check_exprs.push(test);
            }
        }
        for conflict in sat_check(&part_checks, &constants) {
            summaries.push(ProofSummary {
                path: format!("{}.{}", part.name.text, conflict.variable),
                check: format!(
                    "{} {} {} and {} {} {}",
                    conflict.variable,
                    if conflict.lower_strict { ">" } else { ">=" },
                    conflict.lower,
                    conflict.variable,
                    if conflict.upper_strict { "<" } else { "<=" },
                    conflict.upper
                ),
                method: "sat_check".to_owned(),
                status: "counterexample".to_owned(),
                boxes_checked: 1,
                min_margin: None,
                detail: format!(
                    "unsatisfiable bounds on `{}`: lower {} > upper {}",
                    conflict.variable, conflict.lower, conflict.upper
                ),
            });
        }
    }

    for expr in all_check_exprs {
        let mut vars = BTreeSet::new();
        collect_expr_vars(expr, &mut vars);
        let mut has_tolerance = false;
        let mut bounds: Vec<(String, Interval)> = Vec::new();
        let mut missing = false;
        for var in &vars {
            if let Some(iv) = tol_bounds.get(var) {
                has_tolerance = true;
                bounds.push((var.clone(), *iv));
            } else if let Some(&val) = constants.get(var)
                && let Ok(pt) = Interval::point(val)
            {
                bounds.push((var.clone(), pt));
            } else {
                missing = true;
                break;
            }
        }
        if missing {
            continue;
        }
        let check_text = text
            .get(expr.span.start..expr.span.end)
            .unwrap_or("check")
            .trim()
            .to_owned();
        if has_tolerance {
            let corner_report = eval_corners_with_config(expr, &bounds, config);
            let verdict = prove_expr_with_config(expr, &bounds, config);
            summaries.push(summarize_verdict(
                design.root.path.clone(),
                check_text.clone(),
                "interval_bnb",
                &verdict,
            ));
            if corner_report.method == "exhaustive_corners" {
                summaries.push(summarize_verdict(
                    design.root.path.clone(),
                    check_text,
                    corner_report.method,
                    &corner_report.verdict,
                ));
            }
        } else {
            let verdict = prove_expr_with_config(expr, &bounds, config);
            if !matches!(verdict, ProofVerdict::Unsupported { .. }) {
                summaries.push(summarize_verdict(
                    design.root.path.clone(),
                    check_text,
                    "interval_point",
                    &verdict,
                ));
            }
        }
    }

    summaries
}

#[must_use]
pub fn model_hash_for(file: &str, design: &Design) -> String {
    if let Ok(bytes) = std::fs::read(file) {
        return sha256_hex(&bytes);
    }
    let summary = format!("{}|{}|{}", design.arc, design.file, design.root.path);
    sha256_hex(summary.as_bytes())
}

#[derive(Debug)]
pub struct ProveOutput {
    pub proofs: Vec<ProofSummary>,
    pub m6_audit: Option<M6Summary>,
}

pub fn show_summary(output: &ProveOutput, out: &mut String) {
    use arc_syntax::Lines as _;
    let proved = output
        .proofs
        .iter()
        .filter(|p| p.status == "proved")
        .count();
    let refuted = output
        .proofs
        .iter()
        .filter(|p| p.status == "counterexample")
        .count();
    out.line(format_args!(
        "prove: {proved} of {} obligations proved, {refuted} refuted",
        output.proofs.len()
    ));
    if let Some(m6) = &output.m6_audit {
        out.line(format_args!(
            "m6: {} ({} findings: {} balloon, {} text, {} frame, {} duplicate)",
            if m6.clean { "clean" } else { "issues" },
            m6.total,
            m6.balloon_overlaps,
            m6.text_overlaps,
            m6.frame_touches,
            m6.duplicate_overprints
        ));
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VerifyOutcome {
    Pass,
    Fail,
}

pub fn build_from_verify(
    file: &str,
    design: &Design,
    outcome: VerifyOutcome,
    clashes: Vec<ClashEntry>,
    headroom_top: Vec<MarginEntry>,
    output: &ProveOutput,
) -> VerificationCertificate {
    let passed = matches!(outcome, VerifyOutcome::Pass);
    let checks_total = design.checks.len();
    let checks_passed = design.checks.iter().filter(|c| c.pass).count();
    build_certificate(CertificateInput {
        model_sha256: model_hash_for(file, design),
        passed,
        checks_total,
        checks_passed,
        clashes,
        interval_proofs: output.proofs.clone(),
        m6_audit: output.m6_audit.clone(),
        headroom_top,
    })
}

#[cfg(test)]
#[path = "prove.test.rs"]
mod tests;
