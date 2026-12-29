use std::collections::{BTreeMap, BTreeSet};

use arc_compiler::eval::{EvalConfig, Value, eval_part_source};
use arc_compiler::lint::{LintConfig, lint_named_file, pin_norm_edition};
use arc_compiler::provenance::parse_norm_ref;
use arc_compiler::syntax::{ItemKind, Origin, OriginKind, OriginTarget, PartMember, format_file, parse};

use crate::error::ApiError;
use crate::types::{
    EvalOutput, FmtOutput, LintFindingOutput, LintOutput, MapOutput, NormRefOutput, RewriteOutput,
};

pub(crate) fn run_fmt(source: &str) -> Result<FmtOutput, ApiError> {
    let parsed = parse(source);
    if let Some(first) = parsed.errors.first() {
        return Err(ApiError::Parse {
            file: "<memory>.arcl".to_owned(),
            message: first.message.clone(),
        });
    }
    let formatted = format_file(&parsed.file);
    let changed = formatted != source;
    Ok(FmtOutput { formatted, changed })
}

pub(crate) fn run_lint(name: &str, source: &str, strict_release: bool) -> LintOutput {
    let config = if strict_release {
        LintConfig::strict_release()
    } else {
        LintConfig::new()
    };
    let report = lint_named_file(name, source, &config);
    let findings = report
        .findings
        .into_iter()
        .map(|f| {
            let (line, column) = f
                .diagnostic
                .span
                .as_ref()
                .map_or((0, 0), |span| (span.line, span.col));
            LintFindingOutput {
                rule_code: f.rule.code().to_owned(),
                severity: f.diagnostic.severity.to_string(),
                message: f.diagnostic.message,
                line,
                column,
            }
        })
        .collect();
    LintOutput {
        ok: report.error_count == 0 && report.parse_error_count == 0,
        error_count: report.error_count,
        warning_count: report.warning_count,
        findings,
    }
}

pub(crate) fn run_norm_ref(input: &str) -> Result<NormRefOutput, ApiError> {
    let parsed = parse_norm_ref(input)?;
    let canonical_id = parsed.canonical_id();
    Ok(NormRefOutput {
        body: parsed.body,
        code: parsed.code,
        edition: parsed.edition,
        clause: parsed.clause,
        canonical_id,
    })
}

pub(crate) fn run_rewrite_pin_norm(
    source: &str,
    body: &str,
    code: &str,
    edition: &str,
) -> Result<RewriteOutput, ApiError> {
    let out = pin_norm_edition(source, body, code, edition)?;
    Ok(RewriteOutput {
        rewritten: out.rewritten,
        edit_count: out.edit_count,
        old_green_hash: out.old_green_hash,
        new_green_hash: out.new_green_hash,
    })
}

fn format_eval_value(value: &Value) -> String {
    match value {
        Value::Qty(q) => format!("{} {}", q.base, q.dims),
        Value::Bool(b) => b.to_string(),
        Value::Text(s) => s.clone(),
        Value::Int(i) => i.to_string(),
        Value::Rational { num, den } => format!("{num}/{den}"),
        Value::Interval(iv) => format!("[{}, {}]", iv.lo(), iv.hi()),
        Value::Range {
            lo,
            hi,
            inclusive,
            dims: _,
        } => {
            if *inclusive {
                format!("{lo}..={hi}")
            } else {
                format!("{lo}..{hi}")
            }
        }
        Value::List(items) => {
            let parts: Vec<String> = items.iter().map(format_eval_value).collect();
            format!("[{}]", parts.join(", "))
        }
        Value::PartInstance(p) => format!("part {}", p.part_name),
        Value::Variant(v) => format!(".{v}"),
        Value::Fitted { size, hole, shaft } => {
            let slash = if shaft.is_empty() { "" } else { "/" };
            format!("{} {} @ {hole}{slash}{shaft}", size.base, size.dims)
        }
    }
}

pub(crate) fn run_eval_part(source: &str, part_name: &str) -> Result<EvalOutput, ApiError> {
    let part = eval_part_source(source, part_name, &[], &EvalConfig::default())?;
    let mut fields = BTreeMap::new();
    for (k, v) in &part.fields {
        let _ = fields.insert(k.clone(), format_eval_value(v));
    }
    let invariants_total = part.invariants.len();
    let invariants_passed = part.invariants.iter().filter(|i| i.passed).count();
    Ok(EvalOutput {
        topo_id: part.topo_id.to_hex(),
        part_name: part.part_name,
        fields,
        invariants_passed,
        invariants_total,
    })
}

fn record_origin(
    origin: &Origin,
    label: &str,
    assumptions: &mut Vec<String>,
    norm_refs: &mut BTreeSet<String>,
) {
    match origin.kind {
        OriginKind::Assumed => assumptions.push(label.to_owned()),
        OriginKind::Per => match &origin.target {
            OriginTarget::Text(text) => {
                let canonical = parse_norm_ref(text)
                    .map_or_else(|_err| text.clone(), |nr| nr.canonical_id());
                let _ = norm_refs.insert(canonical);
            }
            OriginTarget::MultiText(items) => {
                for text in items {
                    let canonical = parse_norm_ref(text)
                        .map_or_else(|_err| text.clone(), |nr| nr.canonical_id());
                    let _ = norm_refs.insert(canonical);
                }
            }
            OriginTarget::Expr(_) => {}
        },
        OriginKind::Given | OriginKind::Measured => {}
    }
}

fn collect_members(
    owner: &str,
    members: &[PartMember],
    ports: &mut Vec<String>,
    assumptions: &mut Vec<String>,
    norm_refs: &mut BTreeSet<String>,
) {
    for member in members {
        match member {
            PartMember::Attributed { member: inner, .. } => {
                collect_members(owner, std::slice::from_ref(inner), ports, assumptions, norm_refs);
            }
            PartMember::Port { name, .. } => ports.push(format!("{owner}.{name}")),
            PartMember::Let { name, origin, .. }
            | PartMember::Assign { name, origin, .. } => {
                if let Some(org) = origin {
                    record_origin(org, &format!("{owner}.{name}"), assumptions, norm_refs);
                }
            }
            PartMember::Invariant { origin, .. } => {
                if let Some(org) = origin {
                    record_origin(org, &format!("{owner}.invariant"), assumptions, norm_refs);
                }
            }
            PartMember::Case { members: inner, .. }
            | PartMember::Sweep { members: inner, .. } => {
                collect_members(owner, inner, ports, assumptions, norm_refs);
            }
            PartMember::If {
                then_members,
                else_members,
                ..
            } => {
                collect_members(owner, then_members, ports, assumptions, norm_refs);
                collect_members(owner, else_members, ports, assumptions, norm_refs);
            }
            PartMember::Solve { .. }
            | PartMember::Eq { .. }
            | PartMember::Rel { .. }
            | PartMember::Minimize { .. }
            | PartMember::Maximize { .. }
            | PartMember::Connect { .. }
            | PartMember::Join { .. }
            | PartMember::Expr { .. } => {}
        }
    }
}

pub(crate) fn run_map(name: &str, source: &str) -> Result<MapOutput, ApiError> {
    let parsed = parse(source);
    if let Some(first) = parsed.errors.first() {
        return Err(ApiError::Parse {
            file: name.to_owned(),
            message: first.message.clone(),
        });
    }
    let mut parts = Vec::new();
    let mut ports = Vec::new();
    let mut assumptions = Vec::new();
    let mut norm_refs = BTreeSet::new();

    for item in &parsed.file.items {
        match &item.kind {
            ItemKind::Part(p) => {
                parts.push(p.name.clone());
                for prm in &p.params {
                    if let Some(org) = &prm.origin {
                        record_origin(
                            org,
                            &format!("{}.{}", p.name, prm.name),
                            &mut assumptions,
                            &mut norm_refs,
                        );
                    }
                }
                for contract in &p.contracts {
                    if let Some(org) = &contract.origin {
                        record_origin(
                            org,
                            &format!("{}.contract", p.name),
                            &mut assumptions,
                            &mut norm_refs,
                        );
                    }
                }
                collect_members(&p.name, &p.members, &mut ports, &mut assumptions, &mut norm_refs);
            }
            ItemKind::Port(pd) => ports.push(pd.name.clone()),
            ItemKind::Fn(f) => {
                for prm in &f.params {
                    if let Some(org) = &prm.origin {
                        record_origin(
                            org,
                            &format!("{}.{}", f.name, prm.name),
                            &mut assumptions,
                            &mut norm_refs,
                        );
                    }
                }
                for contract in &f.contracts {
                    if let Some(org) = &contract.origin {
                        record_origin(
                            org,
                            &format!("{}.contract", f.name),
                            &mut assumptions,
                            &mut norm_refs,
                        );
                    }
                }
            }
            ItemKind::Invariant(inv) => {
                if let Some(org) = &inv.origin {
                    record_origin(
                        org,
                        &format!("invariant {}", inv.name),
                        &mut assumptions,
                        &mut norm_refs,
                    );
                }
            }
            ItemKind::Prop(prop) => {
                if let Some(org) = &prop.origin {
                    record_origin(
                        org,
                        &format!("prop {}", prop.name),
                        &mut assumptions,
                        &mut norm_refs,
                    );
                }
            }
            ItemKind::Spec(spec) => {
                if let Some(org) = &spec.header_origin {
                    record_origin(
                        org,
                        &format!("spec {}", spec.name),
                        &mut assumptions,
                        &mut norm_refs,
                    );
                }
                if let Some(org) = &spec.origin {
                    record_origin(
                        org,
                        &format!("spec {}", spec.name),
                        &mut assumptions,
                        &mut norm_refs,
                    );
                }
                for inv in &spec.invariants {
                    if let Some(org) = &inv.origin {
                        record_origin(
                            org,
                            &format!("{}.invariant", spec.name),
                            &mut assumptions,
                            &mut norm_refs,
                        );
                    }
                }
            }
            ItemKind::Use(_)
            | ItemKind::Package(_)
            | ItemKind::Workspace(_)
            | ItemKind::Unit(_)
            | ItemKind::Type(_)
            | ItemKind::Enum(_)
            | ItemKind::Trait(_)
            | ItemKind::Layer(_)
            | ItemKind::Test(_) => {}
        }
    }

    Ok(MapOutput {
        module_docs: parsed.file.module_docs,
        parts,
        ports,
        assumptions,
        norm_refs: norm_refs.into_iter().collect(),
    })
}
