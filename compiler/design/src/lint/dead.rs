#[path = "dead/knobs.rs"]
mod knobs;

use std::collections::{BTreeMap, BTreeSet};

use arc_syntax::{Expr, ExprKind, File, Member, Part, Pattern, RecordItem, Source};

use super::{LintCode, LintFinding, Severity, collect_members_flat, has_free_path, line_at};
use crate::eval::evaluate;
use crate::library::{Library, beside};

const SPECIAL_LETS: &[&str] = &["signs", "labels"];

fn collect_refs<'a>(expr: &'a Expr, roots: &mut BTreeSet<&'a str>) {
    match &expr.kind {
        ExprKind::Path(path) | ExprKind::Anchor(path) => {
            if let Some(first) = path.names.first() {
                roots.insert(first.text.as_str());
            }
        }
        ExprKind::List(items) | ExprKind::Call { args: items, .. } => {
            for item in items {
                collect_refs(item, roots);
            }
        }
        ExprKind::Record { of, fields } => {
            if let Some(name) = of {
                roots.insert(name.text.as_str());
            }
            for field in fields {
                collect_refs(&field.value, roots);
            }
        }
        ExprKind::Spread { of, items } => {
            if let Some(name) = of {
                roots.insert(name.text.as_str());
            }
            for item in items {
                match item {
                    RecordItem::Spread(e) => collect_refs(e, roots),
                    RecordItem::Field(f) => collect_refs(&f.value, roots),
                }
            }
        }
        ExprKind::Negate(e)
        | ExprKind::Not(e)
        | ExprKind::Convert { value: e, .. }
        | ExprKind::HolePick { domain: e } => collect_refs(e, roots),
        ExprKind::Binary(_, a, b)
        | ExprKind::Coalesce(a, b)
        | ExprKind::In {
            value: a,
            target: b,
        }
        | ExprKind::With { scope: a, body: b } => {
            collect_refs(a, roots);
            collect_refs(b, roots);
        }
        ExprKind::Tolerance {
            nominal,
            upper,
            lower,
            symmetric,
        } => {
            collect_refs(nominal, roots);
            collect_refs(upper, roots);
            if !symmetric {
                collect_refs(lower, roots);
            }
        }
        ExprKind::Comp { body, clauses } => {
            collect_refs(body, roots);
            for clause in clauses {
                collect_refs(&clause.iter, roots);
                for g in &clause.guards {
                    collect_refs(g, roots);
                }
            }
        }
        ExprKind::Range { start, end, .. } => {
            if let Some(s) = start {
                collect_refs(s, roots);
            }
            if let Some(e) = end {
                collect_refs(e, roots);
            }
        }
        ExprKind::Match { value, arms } => {
            collect_refs(value, roots);
            for arm in arms {
                for p in &arm.patterns {
                    match p {
                        Pattern::Wild => {}
                        Pattern::Value(e) => collect_refs(e, roots),
                        Pattern::Range { start, end, .. } => {
                            if let Some(s) = start {
                                collect_refs(s, roots);
                            }
                            if let Some(e) = end {
                                collect_refs(e, roots);
                            }
                        }
                    }
                }
                collect_refs(&arm.body, roots);
            }
        }
        ExprKind::Approx {
            left, right, tol, ..
        } => {
            collect_refs(left, roots);
            collect_refs(right, roots);
            collect_refs(tol, roots);
        }
        ExprKind::Where { body, bindings } => {
            collect_refs(body, roots);
            for b in bindings {
                collect_refs(&b.value, roots);
            }
        }
        ExprKind::Number { .. }
        | ExprKind::Text(_)
        | ExprKind::Flag(_)
        | ExprKind::None
        | ExprKind::Hole => {}
    }
}

fn collect_part_refs<'a>(part: &'a Part, roots: &mut BTreeSet<&'a str>) {
    let mut flat = Vec::new();
    collect_members_flat(&part.members, &mut flat);
    for member in flat {
        match member {
            Member::In(input) => {
                if let Some(value) = &input.value {
                    collect_refs(value, roots);
                }
            }
            Member::Let(field) | Member::Seal(field) | Member::Set(field) => {
                collect_refs(&field.value, roots)
            }
            Member::Join(join) => {
                for path in &join.chain {
                    if let Some(first) = path.names.first() {
                        roots.insert(first.text.as_str());
                    }
                }
                if let Some((_, host)) = &join.host
                    && let Some(first) = host.names.first()
                {
                    roots.insert(first.text.as_str());
                }
                for path in &join.also {
                    if let Some(first) = path.names.first() {
                        roots.insert(first.text.as_str());
                    }
                }
                for field in &join.fields {
                    collect_refs(&field.value, roots);
                }
                if let Some(cond) = &join.when {
                    collect_refs(cond, roots);
                }
            }
            Member::Check { test, .. } => collect_refs(test, roots),
            Member::When { cond, .. } => collect_refs(cond, roots),
        }
    }
    for field in &part.defaults {
        collect_refs(&field.value, roots);
    }
    for (_, path) in &part.exports {
        if let Some(first) = path.names.first() {
            roots.insert(first.text.as_str());
        }
    }
    for test in &part.tests {
        for (expr, _) in &test.checks {
            collect_refs(expr, roots);
        }
    }
}

fn check_expr_shadows(
    source: &Source,
    at: &str,
    expr: &Expr,
    inputs: &BTreeSet<&str>,
    out: &mut Vec<LintFinding>,
) {
    match &expr.kind {
        ExprKind::Where { body, bindings } => {
            for b in bindings {
                if inputs.contains(b.name.text.as_str()) {
                    out.push(LintFinding {
                        code: LintCode::ShadowedBinding,
                        severity: Severity::Warning,
                        file: source.name.clone(),
                        line: line_at(&source.text, b.name.span.start),
                        at: at.to_owned(),
                        message: format!(
                            "`where` binding `{}` shadows parameter `in {}` in `{at}`",
                            b.name.text, b.name.text
                        ),
                        fix: "rename the local binding so the parameter remains clear".to_owned(),
                    });
                }
                check_expr_shadows(source, at, &b.value, inputs, out);
            }
            check_expr_shadows(source, at, body, inputs, out);
        }
        ExprKind::Comp { body, clauses } => {
            for c in clauses {
                if inputs.contains(c.name.text.as_str()) {
                    out.push(LintFinding {
                        code: LintCode::ShadowedBinding,
                        severity: Severity::Warning,
                        file: source.name.clone(),
                        line: line_at(&source.text, c.name.span.start),
                        at: at.to_owned(),
                        message: format!(
                            "comprehension variable `{}` shadows parameter `in {}` in `{at}`",
                            c.name.text, c.name.text
                        ),
                        fix: "rename the loop variable so the parameter remains clear".to_owned(),
                    });
                }
                check_expr_shadows(source, at, &c.iter, inputs, out);
                for g in &c.guards {
                    check_expr_shadows(source, at, g, inputs, out);
                }
            }
            check_expr_shadows(source, at, body, inputs, out);
        }
        ExprKind::List(items) | ExprKind::Call { args: items, .. } => {
            for item in items {
                check_expr_shadows(source, at, item, inputs, out);
            }
        }
        ExprKind::Record { fields, .. } => {
            for f in fields {
                check_expr_shadows(source, at, &f.value, inputs, out);
            }
        }
        ExprKind::Spread { items, .. } => {
            for item in items {
                match item {
                    RecordItem::Spread(e) => check_expr_shadows(source, at, e, inputs, out),
                    RecordItem::Field(f) => check_expr_shadows(source, at, &f.value, inputs, out),
                }
            }
        }
        ExprKind::Negate(e)
        | ExprKind::Not(e)
        | ExprKind::Convert { value: e, .. }
        | ExprKind::HolePick { domain: e } => check_expr_shadows(source, at, e, inputs, out),
        ExprKind::Binary(_, a, b)
        | ExprKind::Coalesce(a, b)
        | ExprKind::In {
            value: a,
            target: b,
        }
        | ExprKind::With { scope: a, body: b } => {
            check_expr_shadows(source, at, a, inputs, out);
            check_expr_shadows(source, at, b, inputs, out);
        }
        ExprKind::Tolerance {
            nominal,
            upper,
            lower,
            symmetric,
        } => {
            check_expr_shadows(source, at, nominal, inputs, out);
            check_expr_shadows(source, at, upper, inputs, out);
            if !symmetric {
                check_expr_shadows(source, at, lower, inputs, out);
            }
        }
        ExprKind::Range { start, end, .. } => {
            if let Some(s) = start {
                check_expr_shadows(source, at, s, inputs, out);
            }
            if let Some(e) = end {
                check_expr_shadows(source, at, e, inputs, out);
            }
        }
        ExprKind::Match { value, arms } => {
            check_expr_shadows(source, at, value, inputs, out);
            for arm in arms {
                check_expr_shadows(source, at, &arm.body, inputs, out);
            }
        }
        ExprKind::Approx {
            left, right, tol, ..
        } => {
            check_expr_shadows(source, at, left, inputs, out);
            check_expr_shadows(source, at, right, inputs, out);
            check_expr_shadows(source, at, tol, inputs, out);
        }
        ExprKind::Number { .. }
        | ExprKind::Text(_)
        | ExprKind::Flag(_)
        | ExprKind::None
        | ExprKind::Path(_)
        | ExprKind::Anchor(_)
        | ExprKind::Hole => {}
    }
}

fn check_part(source: &Source, part: &Part, out: &mut Vec<LintFinding>) {
    let mut flat = Vec::new();
    collect_members_flat(&part.members, &mut flat);
    let inputs: BTreeSet<&str> = flat
        .iter()
        .filter_map(|m| match m {
            Member::In(i) => Some(i.name.text.as_str()),
            _ => None,
        })
        .collect();
    let mut refs = BTreeSet::new();
    collect_part_refs(part, &mut refs);
    let none = |_: &str| None;
    for member in flat {
        match member {
            Member::Let(field) => {
                let name = field.name.text.as_str();
                if inputs.contains(name) {
                    out.push(LintFinding {
                        code: LintCode::ShadowedBinding,
                        severity: Severity::Warning,
                        file: source.name.clone(),
                        line: line_at(&source.text, field.name.span.start),
                        at: part.name.text.clone(),
                        message: format!(
                            "`let {name}` shadows parameter `in {name}` in `{}`",
                            part.name.text
                        ),
                        fix: "rename the `let` binding or remove the shadowed parameter".to_owned(),
                    });
                }
                if !name.starts_with('_') && !SPECIAL_LETS.contains(&name) && !refs.contains(name) {
                    out.push(LintFinding {
                        code: LintCode::UnusedLet,
                        severity: Severity::Warning,
                        file: source.name.clone(),
                        line: line_at(&source.text, field.name.span.start),
                        at: part.name.text.clone(),
                        message: format!(
                            "unused `let {name}` binding in part `{}`",
                            part.name.text
                        ),
                        fix: format!("reference `{name}` or prefix it with `_{name}` / remove it"),
                    });
                }
                check_expr_shadows(source, &part.name.text, &field.value, &inputs, out);
            }
            Member::Set(field) | Member::Seal(field) => {
                check_expr_shadows(source, &part.name.text, &field.value, &inputs, out);
            }
            Member::When { cond, span, .. } => {
                if !has_free_path(cond)
                    && evaluate(cond, source, &none).ok().and_then(|v| v.flag()) == Some(false)
                {
                    let cond_text = source
                        .text
                        .get(cond.span.start..cond.span.end)
                        .map_or("false", str::trim);
                    out.push(LintFinding {
                        code: LintCode::DeadWhen,
                        severity: Severity::Warning,
                        file: source.name.clone(),
                        line: line_at(&source.text, span.start),
                        at: part.name.text.clone(),
                        message: format!(
                            "unreachable `when {cond_text}` block in part `{}`",
                            part.name.text
                        ),
                        fix:
                            "remove the dead `when` block or replace its condition with a variable"
                                .to_owned(),
                    });
                }
            }
            Member::In(input) => {
                if let Some(value) = &input.value {
                    check_expr_shadows(source, &part.name.text, value, &inputs, out);
                }
            }
            Member::Join(join) => {
                for field in &join.fields {
                    check_expr_shadows(source, &part.name.text, &field.value, &inputs, out);
                }
            }
            Member::Check { test, .. } => {
                check_expr_shadows(source, &part.name.text, test, &inputs, out);
            }
        }
    }
}

pub(super) fn check_file(source: &Source, file: &File, out: &mut Vec<LintFinding>) {
    for part in &file.parts {
        check_part(source, part, out);
    }
    let pair = [(source, file)];
    knobs::check_unused_knobs(&pair, &pair, out);
}

pub(super) fn check_library(library: &Library, root_idx: usize, out: &mut Vec<LintFinding>) {
    let Some(root) = library.files.get(root_idx) else {
        return;
    };
    for part in &root.file.parts {
        check_part(&root.source, part, out);
    }
    let all_files: Vec<(&Source, &File)> = library
        .files
        .iter()
        .map(|f| (f.source.as_ref(), f.file.as_ref()))
        .collect();
    let local_files: Vec<(&Source, &File)> = library
        .files
        .iter()
        .filter(|f| !f.source.name.starts_with("std/"))
        .map(|f| (f.source.as_ref(), f.file.as_ref()))
        .collect();
    knobs::check_unused_knobs(&all_files, &local_files, out);
    let mut all_refs: BTreeSet<&str> = BTreeSet::new();
    for part in &root.file.parts {
        collect_part_refs(part, &mut all_refs);
        let mut flat = Vec::new();
        collect_members_flat(&part.members, &mut flat);
        for member in flat {
            if let Member::In(input) = member
                && let Some(kind) = &input.kind
            {
                all_refs.insert(kind.text.as_str());
            }
        }
    }
    for test in &root.file.tests {
        if let Some(target) = &test.part {
            all_refs.insert(target.text.as_str());
        }
        for (expr, _) in &test.checks {
            collect_refs(expr, &mut all_refs);
        }
    }
    let mut local_parts: BTreeMap<&str, &Part> = BTreeMap::new();
    for p in &root.file.parts {
        local_parts.entry(p.name.text.as_str()).or_insert(p);
    }
    let file_index: BTreeMap<&str, usize> = library
        .files
        .iter()
        .enumerate()
        .map(|(i, f)| (f.source.name.as_str(), i))
        .collect();
    for import in &root.file.uses {
        let target_path = beside(&root.source.name, &import.text);
        let Some(&imp_idx) = file_index.get(target_path.as_str()) else {
            continue;
        };
        let Some(imported) = library.files.get(imp_idx) else {
            continue;
        };
        for part in &imported.file.parts {
            if let Some(local) = local_parts.get(part.name.text.as_str()) {
                out.push(LintFinding {
                    code: LintCode::ShadowedImport,
                    severity: Severity::Warning,
                    file: root.source.name.clone(),
                    line: line_at(&root.source.text, local.name.span.start),
                    at: local.name.text.clone(),
                    message: format!(
                        "local part `{}` shadows imported part from `{}`",
                        local.name.text, import.text
                    ),
                    fix: "rename the local part or remove the conflicting `use` import".to_owned(),
                });
            }
        }
        let used_part = imported
            .file
            .parts
            .iter()
            .any(|p| all_refs.contains(p.name.text.as_str()));
        let used_type = imported
            .file
            .types
            .iter()
            .any(|t| all_refs.contains(t.name.text.as_str()));
        let used_const = imported
            .file
            .consts
            .iter()
            .any(|c| all_refs.contains(c.field.name.text.as_str()));
        if !used_part && !used_type && !used_const {
            out.push(LintFinding {
                code: LintCode::UnusedImport,
                severity: Severity::Warning,
                file: root.source.name.clone(),
                line: line_at(&root.source.text, import.span.start),
                at: import.text.clone(),
                message: format!("unused import `use {}`", import.text),
                fix: "remove the unused `use` line".to_owned(),
            });
        }
    }
}
