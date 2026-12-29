use std::collections::BTreeMap;

use arc_syntax::{Expr, ExprKind, File, Member, Part, Refinement, Source};

use super::{LintCode, LintFinding, Severity, collect_members_flat, has_free_path, line_at};
use crate::eval::evaluate;
use crate::library::Library;
use crate::value::Value;

const MAX_CHAIN: usize = 16;

type Chain<'a> = Vec<(&'a Source, &'a Refinement)>;

fn check_value_against_chain(
    source: &Source,
    at: &str,
    param_name: &str,
    type_name: &str,
    expr: &Expr,
    chain: &[(&Source, &Refinement)],
    out: &mut Vec<LintFinding>,
) {
    if has_free_path(expr) {
        return;
    }
    let none = |_: &str| None;
    let Ok(val) = evaluate(expr, source, &none) else {
        return;
    };
    for (def_src, refinement) in chain {
        let Some(pred) = &refinement.pred else {
            continue;
        };
        let lookup = |name: &str| (name == "self").then(|| val.clone());
        if let Ok(Value::Flag(false)) = evaluate(pred, def_src, &lookup) {
            let pred_text = def_src
                .text
                .get(pred.span.start..pred.span.end)
                .unwrap_or("predicate");
            out.push(LintFinding {
                code: LintCode::RefinementViolation,
                severity: Severity::Error,
                file: source.name.clone(),
                line: line_at(&source.text, expr.span.start),
                at: at.to_owned(),
                message: format!(
                    "`{at}.{param_name}` (type `{type_name}`) violates `{pred_text}` for static value {val}"
                ),
                fix: format!("change the value to satisfy `where {pred_text}`"),
            });
            return;
        }
    }
}

fn collect_local_chain<'a>(
    start: &str,
    types: &BTreeMap<&str, &'a Refinement>,
    source: &'a Source,
) -> Chain<'a> {
    let mut chain = Vec::new();
    let mut cur = start;
    for _ in 0..MAX_CHAIN {
        let Some(refinement) = types.get(cur).copied() else {
            break;
        };
        chain.push((source, refinement));
        cur = refinement.base.text.as_str();
    }
    chain
}

fn collect_lib_chain<'a>(library: &'a Library, start_file: usize, start_name: &str) -> Chain<'a> {
    let mut chain = Vec::new();
    let mut cur_file = start_file;
    let mut cur_name = start_name.to_owned();
    let mut seen = Vec::new();
    for _ in 0..MAX_CHAIN {
        let Some((def_file, def_idx)) = library.find_type(cur_file, &cur_name) else {
            break;
        };
        if seen.contains(&(def_file, def_idx)) {
            break;
        }
        seen.push((def_file, def_idx));
        let Some(loaded) = library.files.get(def_file) else {
            break;
        };
        let Some(refinement) = loaded.file.types.get(def_idx) else {
            break;
        };
        chain.push((loaded.source.as_ref(), refinement));
        cur_file = def_file;
        cur_name.clone_from(&refinement.base.text);
    }
    chain
}

fn check_part_defaults<'a>(
    source: &Source,
    part: &Part,
    chain_for: &dyn Fn(&str) -> Chain<'a>,
    out: &mut Vec<LintFinding>,
) {
    let mut flat = Vec::new();
    collect_members_flat(&part.members, &mut flat);
    for member in flat {
        let Member::In(input) = member else {
            continue;
        };
        let (Some(kind), Some(value)) = (&input.kind, &input.value) else {
            continue;
        };
        let chain = chain_for(&kind.text);
        if chain.is_empty() {
            continue;
        }
        let at = format!("{}.{}", part.name.text, input.name.text);
        check_value_against_chain(
            source,
            &at,
            &input.name.text,
            &kind.text,
            value,
            &chain,
            out,
        );
    }
}

fn check_call_overrides<'a>(
    source: &Source,
    part: &Part,
    find_part: &dyn Fn(&str) -> Option<(usize, &'a Part)>,
    chain_for: &dyn Fn(usize, &str) -> Chain<'a>,
    out: &mut Vec<LintFinding>,
) {
    let mut flat = Vec::new();
    collect_members_flat(&part.members, &mut flat);
    for member in flat {
        let (Member::Let(field) | Member::Set(field)) = member else {
            continue;
        };
        let ExprKind::Record {
            of: Some(of),
            fields,
        } = &field.value.kind
        else {
            continue;
        };
        let Some((target_file, target_part)) = find_part(&of.text) else {
            continue;
        };
        let mut target_flat = Vec::new();
        collect_members_flat(&target_part.members, &mut target_flat);
        for arg in fields {
            let Some(Member::In(input)) = target_flat
                .iter()
                .copied()
                .find(|m| matches!(m, Member::In(i) if i.name.text == arg.name.text))
            else {
                continue;
            };
            let Some(kind) = &input.kind else {
                continue;
            };
            let chain = chain_for(target_file, &kind.text);
            if chain.is_empty() {
                continue;
            }
            let at = format!("{}.{}", part.name.text, field.name.text);
            check_value_against_chain(
                source,
                &at,
                &arg.name.text,
                &kind.text,
                &arg.value,
                &chain,
                out,
            );
        }
    }
}

pub fn check_file(source: &Source, file: &File, out: &mut Vec<LintFinding>) {
    let types: BTreeMap<&str, &Refinement> = file
        .types
        .iter()
        .map(|t| (t.name.text.as_str(), t))
        .collect();
    let parts: BTreeMap<&str, &Part> = file
        .parts
        .iter()
        .map(|p| (p.name.text.as_str(), p))
        .collect();
    for part in &file.parts {
        check_part_defaults(
            source,
            part,
            &|name| collect_local_chain(name, &types, source),
            out,
        );
        check_call_overrides(
            source,
            part,
            &|name| parts.get(name).map(|p| (0, *p)),
            &|_, name| collect_local_chain(name, &types, source),
            out,
        );
    }
}

pub fn check_library(library: &Library, root_idx: usize, out: &mut Vec<LintFinding>) {
    let Some(root) = library.files.get(root_idx) else {
        return;
    };
    for part in &root.file.parts {
        check_part_defaults(
            &root.source,
            part,
            &|name| collect_lib_chain(library, root_idx, name),
            out,
        );
        check_call_overrides(
            &root.source,
            part,
            &|name| {
                let target = library.find(root_idx, name)?;
                library.part(target).map(|p| (target.0, p))
            },
            &|file_idx, name| collect_lib_chain(library, file_idx, name),
            out,
        );
    }
}
