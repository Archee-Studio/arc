pub(super) mod echo;
mod index;

use std::sync::Arc;

use arc_design::{Design, evaluate};
use arc_syntax::{Expr, ExprKind, File, Member, Op, Part, Path, Pattern, RecordItem, Source};

use self::index::{FastMap, FastSet, LineBitSet, LineIndex};
use crate::ask::note::Note;

fn item_has_path(item: &RecordItem) -> bool {
    match item {
        RecordItem::Spread(expr) => has_path(expr),
        RecordItem::Field(field) => has_path(&field.value),
    }
}

fn pattern_has_path(pattern: &Pattern) -> bool {
    match pattern {
        Pattern::Wild => false,
        Pattern::Value(expr) => has_path(expr),
        Pattern::Range { start, end, .. } => {
            start.as_ref().is_some_and(has_path) || end.as_ref().is_some_and(has_path)
        }
    }
}

fn has_path(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Path(_) | ExprKind::Anchor(_) | ExprKind::Hole => true,
        ExprKind::List(items) => items.iter().any(has_path),
        ExprKind::Record { fields, .. } => fields.iter().any(|field| has_path(&field.value)),
        ExprKind::Spread { items, .. } => items.iter().any(item_has_path),
        ExprKind::Call { args, .. } => args.iter().any(has_path),
        ExprKind::Negate(inner) | ExprKind::Not(inner) => has_path(inner),
        ExprKind::Binary(_, left, right) => has_path(left) || has_path(right),
        ExprKind::Tolerance {
            nominal,
            upper,
            lower,
            symmetric,
        } => has_path(nominal) || has_path(upper) || (!symmetric && has_path(lower)),
        ExprKind::Convert { value, .. } => has_path(value),
        ExprKind::Comp { body, clauses } => {
            has_path(body)
                || clauses
                    .iter()
                    .any(|clause| has_path(&clause.iter) || clause.guards.iter().any(has_path))
        }
        ExprKind::Range { start, end, .. } => {
            start.as_deref().is_some_and(has_path) || end.as_deref().is_some_and(has_path)
        }
        ExprKind::In { value, target } => has_path(value) || has_path(target),
        ExprKind::Match { value, arms } => {
            has_path(value)
                || arms
                    .iter()
                    .any(|arm| arm.patterns.iter().any(pattern_has_path) || has_path(&arm.body))
        }
        ExprKind::Coalesce(left, right) => has_path(left) || has_path(right),
        ExprKind::HolePick { domain } => has_path(domain),
        ExprKind::Approx {
            left, right, tol, ..
        } => has_path(left) || has_path(right) || has_path(tol),
        ExprKind::With { scope, body } => has_path(scope) || has_path(body),
        ExprKind::Where { body, bindings } => {
            has_path(body) || bindings.iter().any(|field| has_path(&field.value))
        }
        ExprKind::Number { .. } | ExprKind::Text(_) | ExprKind::Flag(_) | ExprKind::None => false,
    }
}

fn same_expr_path<'a>(left: &'a Expr, right: &Expr) -> Option<&'a Path> {
    match (&left.kind, &right.kind) {
        (ExprKind::Path(a), ExprKind::Path(b))
            if a.names.len() == b.names.len()
                && a.names.iter().zip(&b.names).all(|(x, y)| x.text == y.text) =>
        {
            Some(a)
        }
        _ => None,
    }
}

fn is_zero_literal(expr: &Expr) -> bool {
    matches!(
        expr.kind,
        ExprKind::Number {
            value,
            unit: None,
            ..
        } if value.abs() <= 1e-12
    )
}

struct RefSink<'a, 'b> {
    roots: Option<&'b mut FastSet<&'a str>>,
    tails: Option<&'b mut FastSet<&'a str>>,
}

fn record_path<'a>(path: &'a Path, sink: &mut RefSink<'a, '_>) {
    if let Some(roots) = sink.roots.as_deref_mut()
        && let Some(first) = path.names.first()
    {
        roots.insert(first.text.as_str());
    }
    if let Some(tails) = sink.tails.as_deref_mut() {
        for seg in path.names.iter().skip(1) {
            tails.insert(seg.text.as_str());
        }
    }
}

fn collect_item_refs<'a>(item: &'a RecordItem, sink: &mut RefSink<'a, '_>) {
    match item {
        RecordItem::Spread(expr) => collect_refs(expr, sink),
        RecordItem::Field(field) => collect_refs(&field.value, sink),
    }
}

fn collect_pattern_refs<'a>(pattern: &'a Pattern, sink: &mut RefSink<'a, '_>) {
    match pattern {
        Pattern::Wild => {}
        Pattern::Value(expr) => collect_refs(expr, sink),
        Pattern::Range { start, end, .. } => {
            if let Some(start) = start {
                collect_refs(start, sink);
            }
            if let Some(end) = end {
                collect_refs(end, sink);
            }
        }
    }
}

fn collect_refs<'a>(expr: &'a Expr, sink: &mut RefSink<'a, '_>) {
    match &expr.kind {
        ExprKind::Path(path) | ExprKind::Anchor(path) => record_path(path, sink),
        ExprKind::List(items) => {
            for item in items {
                collect_refs(item, sink);
            }
        }
        ExprKind::Record { fields, .. } => {
            for field in fields {
                collect_refs(&field.value, sink);
            }
        }
        ExprKind::Spread { items, .. } => {
            for item in items {
                collect_item_refs(item, sink);
            }
        }
        ExprKind::Call { args, .. } => {
            for arg in args {
                collect_refs(arg, sink);
            }
        }
        ExprKind::Negate(inner) | ExprKind::Not(inner) => collect_refs(inner, sink),
        ExprKind::Binary(_, left, right) | ExprKind::Coalesce(left, right) => {
            collect_refs(left, sink);
            collect_refs(right, sink);
        }
        ExprKind::Tolerance {
            nominal,
            upper,
            lower,
            symmetric,
        } => {
            collect_refs(nominal, sink);
            collect_refs(upper, sink);
            if !symmetric {
                collect_refs(lower, sink);
            }
        }
        ExprKind::Convert { value, .. } => collect_refs(value, sink),
        ExprKind::Comp { body, clauses } => {
            collect_refs(body, sink);
            for clause in clauses {
                collect_refs(&clause.iter, sink);
                for guard in &clause.guards {
                    collect_refs(guard, sink);
                }
            }
        }
        ExprKind::Range { start, end, .. } => {
            if let Some(start) = start {
                collect_refs(start, sink);
            }
            if let Some(end) = end {
                collect_refs(end, sink);
            }
        }
        ExprKind::In { value, target } => {
            collect_refs(value, sink);
            collect_refs(target, sink);
        }
        ExprKind::Match { value, arms } => {
            collect_refs(value, sink);
            for arm in arms {
                for pattern in &arm.patterns {
                    collect_pattern_refs(pattern, sink);
                }
                collect_refs(&arm.body, sink);
            }
        }
        ExprKind::HolePick { domain } => collect_refs(domain, sink),
        ExprKind::Approx {
            left, right, tol, ..
        } => {
            collect_refs(left, sink);
            collect_refs(right, sink);
            collect_refs(tol, sink);
        }
        ExprKind::With { scope, body } => {
            collect_refs(scope, sink);
            collect_refs(body, sink);
        }
        ExprKind::Where { body, bindings } => {
            collect_refs(body, sink);
            for field in bindings {
                collect_refs(&field.value, sink);
            }
        }
        ExprKind::Number { .. }
        | ExprKind::Text(_)
        | ExprKind::Flag(_)
        | ExprKind::None
        | ExprKind::Hole => {}
    }
}

fn collect_part_refs<'a>(part: &'a Part, sink: &mut RefSink<'a, '_>) {
    for member in &part.members {
        match member {
            Member::In(input) => {
                if let Some(value) = &input.value {
                    collect_refs(value, sink);
                }
            }
            Member::Let(field) | Member::Seal(field) | Member::Set(field) => {
                collect_refs(&field.value, sink);
            }
            Member::Join(join) => {
                for path in &join.chain {
                    record_path(path, sink);
                }
                if let Some((_, host)) = &join.host {
                    record_path(host, sink);
                }
                for path in &join.also {
                    record_path(path, sink);
                }
                for field in &join.fields {
                    collect_refs(&field.value, sink);
                }
            }
            Member::Check { test, .. } => collect_refs(test, sink),
            Member::When { cond, .. } => collect_refs(cond, sink),
        }
    }
}

fn expr_text<'a>(source: &'a Source, expr: &Expr) -> &'a str {
    source
        .text
        .get(expr.span.start..expr.span.end)
        .map_or("check", str::trim)
}

fn part_tautologies(part: &Part, source: &Source, lines: &LineIndex, out: &mut Vec<Note>) {
    let none = |_: &str| None;
    for member in &part.members {
        let Member::Check { test, .. } = member else {
            continue;
        };
        let line = lines.line_at(&source.text, test.span.start);
        let text = expr_text(source, test);
        if matches!(test.kind, ExprKind::Flag(true)) {
            out.push(Note {
                file: source.name.clone(),
                line,
                at: part.name.text.clone(),
                message: format!("dead check `{text}` is always true"),
                fix: "compare a design variable or computed value against a limit",
            });
            continue;
        }
        if let ExprKind::Binary(op, left, right) = &test.kind {
            if matches!(op, Op::Equal | Op::AtLeast | Op::AtMost)
                && let Some(path) = same_expr_path(left, right)
            {
                let shown = path.text();
                out.push(Note {
                    file: source.name.clone(),
                    line,
                    at: part.name.text.clone(),
                    message: format!("dead check `{text}` compares `{shown}` with itself"),
                    fix: "compare two distinct values or a value against a limit",
                });
                continue;
            }
            if !has_path(left)
                && !has_path(right)
                && evaluate(test, source, &none).ok().and_then(|v| v.flag()) == Some(true)
            {
                let identical = evaluate(left, source, &none)
                    .ok()
                    .zip(evaluate(right, source, &none).ok())
                    .is_some_and(|(a, b)| a == b);
                if !identical {
                    out.push(Note {
                        file: source.name.clone(),
                        line,
                        at: part.name.text.clone(),
                        message: format!("tautological check `{text}` is always true"),
                        fix: "compare a design variable or computed value instead of constants",
                    });
                }
            }
        }
    }
}

fn has_checked_input(part: &Part) -> bool {
    part.members
        .iter()
        .any(|member| matches!(member, Member::In(input) if !input.name.text.starts_with('_')))
}

fn unused_inputs(parsed: &File, source: &Source, lines: &LineIndex, out: &mut Vec<Note>) {
    let mut all_tails: FastSet<&str> = FastSet::default();
    let mut called_parts: FastSet<&str> = FastSet::default();
    let mut part_owner: FastMap<&str, usize> = FastMap::default();
    let mut has_dup = false;
    let mut any_input = false;
    for (idx, part) in parsed.parts.iter().enumerate() {
        if part_owner.insert(part.name.text.as_str(), idx).is_some() {
            has_dup = true;
        }
        if has_checked_input(part) {
            any_input = true;
        }
        let mut sink = RefSink {
            roots: None,
            tails: Some(&mut all_tails),
        };
        collect_part_refs(part, &mut sink);
        for member in &part.members {
            if let Member::Let(field) | Member::Set(field) = member
                && let ExprKind::Record { of: Some(of), .. } = &field.value.kind
            {
                called_parts.insert(of.text.as_str());
            }
        }
    }
    if !any_input {
        return;
    }
    let mut roots: FastSet<&str> = FastSet::default();
    for part in &parsed.parts {
        if !has_checked_input(part) {
            continue;
        }
        let owner = if has_dup {
            part_owner
                .get(part.name.text.as_str())
                .and_then(|&idx| parsed.parts.get(idx))
                .unwrap_or(part)
        } else {
            part
        };
        roots.clear();
        let mut sink = RefSink {
            roots: Some(&mut roots),
            tails: None,
        };
        collect_part_refs(owner, &mut sink);
        let is_reused = called_parts.contains(part.name.text.as_str());
        for member in &part.members {
            let Member::In(input) = member else {
                continue;
            };
            let name = input.name.text.as_str();
            if name.starts_with('_') {
                continue;
            }
            let used_locally = roots.contains(name);
            let used_externally = is_reused && all_tails.contains(name);
            if !used_locally && !used_externally {
                out.push(Note {
                    file: source.name.clone(),
                    line: lines.line_at(&source.text, input.name.span.start),
                    at: format!("{}.{name}", part.name.text),
                    message: format!(
                        "unused parameter `in {name}` in part `{}` is never referenced",
                        part.name.text
                    ),
                    fix: "reference it in a body, join, or check, or remove the unused parameter",
                });
            }
        }
    }
}

fn check_unevaluated_part(
    part: &Part,
    source: &Source,
    lines: &LineIndex,
    evaluated_lines: &LineBitSet,
    out: &mut Vec<Note>,
) {
    let mut check_count = 0usize;
    let mut any_evaluated = false;
    for member in &part.members {
        if let Member::Check { test, .. } = member {
            check_count += 1;
            if !any_evaluated
                && evaluated_lines.contains(lines.line_at(&source.text, test.span.start))
            {
                any_evaluated = true;
            }
        }
    }
    if check_count > 0 && !any_evaluated {
        out.push(Note {
            file: source.name.clone(),
            line: lines.line_at(&source.text, part.name.span.start),
            at: part.name.text.clone(),
            message: format!(
                "part `{}` defines {check_count} check(s) in source, but 0 were evaluated",
                part.name.text
            ),
            fix: "verify the part is instantiated with count > 0 so its checks run",
        });
    }
}

fn zero_count_children(parsed: &File, source: &Source, lines: &LineIndex, out: &mut Vec<Note>) {
    let part_checks: FastMap<&str, usize> = parsed
        .parts
        .iter()
        .filter_map(|part| {
            let count = part
                .members
                .iter()
                .filter(|m| matches!(m, Member::Check { .. }))
                .count();
            (count > 0).then_some((part.name.text.as_str(), count))
        })
        .collect();
    if part_checks.is_empty() {
        return;
    }
    let mut child_types: FastMap<&str, &str> = FastMap::default();
    for part in &parsed.parts {
        let has_zero_join = part.members.iter().any(|member| {
            matches!(
                member,
                Member::Join(join)
                    if join
                        .fields
                        .iter()
                        .any(|f| f.name.text == "count" && is_zero_literal(&f.value))
            )
        });
        if !has_zero_join {
            continue;
        }
        child_types.clear();
        for member in &part.members {
            if let Member::Let(field) | Member::Set(field) = member
                && let ExprKind::Record { of: Some(of), .. } = &field.value.kind
            {
                child_types.insert(field.name.text.as_str(), of.text.as_str());
            }
        }
        for member in &part.members {
            let Member::Join(join) = member else {
                continue;
            };
            let has_zero_count = join
                .fields
                .iter()
                .any(|f| f.name.text == "count" && is_zero_literal(&f.value));
            if !has_zero_count {
                continue;
            }
            for target in &join.chain {
                let Some(child_name) = target.names.last().map(|n| n.text.as_str()) else {
                    continue;
                };
                let check_count = child_types
                    .get(child_name)
                    .and_then(|ty| part_checks.get(ty))
                    .copied()
                    .unwrap_or(0);
                if check_count > 0 {
                    out.push(Note {
                        file: source.name.clone(),
                        line: lines.line_at(&source.text, join.span.start),
                        at: format!("{}.{child_name}", part.name.text),
                        message: format!(
                            "checks in `{child_name}` ({check_count}) are silently skipped because `count = 0`"
                        ),
                        fix: "set `count >= 1` or remove the unused child join",
                    });
                }
            }
        }
    }
}

pub(super) fn source_lint(
    source: &Arc<Source>,
    parsed: &File,
    design: &Design,
    same_file: &dyn Fn(&str, &str) -> bool,
) -> Vec<Note> {
    let mut out = Vec::new();
    let lines = LineIndex::new(&source.text);
    let mut evaluated_lines = LineBitSet::with_max_line(lines.line_count());
    for check in &design.checks {
        if same_file(&check.file, &source.name) {
            evaluated_lines.insert(check.line);
        }
    }
    for part in &parsed.parts {
        part_tautologies(part, source, &lines, &mut out);
        check_unevaluated_part(part, source, &lines, &evaluated_lines, &mut out);
    }
    zero_count_children(parsed, source, &lines, &mut out);
    unused_inputs(parsed, source, &lines, &mut out);
    for finding in crate::folder::project::lint(source, parsed) {
        use arc_design::LintCode as C;
        let fix = match finding.code {
            C::UndefinedName => "define the identifier or fix its spelling",
            C::InvalidEnum => "use one of the allowed enum values",
            C::UnknownMaterial => "use a standard material name from std/material.arcl",
            C::NonExhaustiveMatch => "cover all variants or add a `_ => ...` wildcard arm",
            C::RefinementViolation => "change the literal to satisfy its refinement predicate",
            C::ShadowedBinding => "rename the shadowing local binding",
            C::ShadowedImport => "rename the local part or remove the conflicting import",
            C::UnusedImport => "remove the unused `use` import",
            C::UnusedLet => "reference, prefix with `_`, or remove the binding",
            C::UnusedKnob => "turn fixed defaulted parameters into `let`/`seal`, or override them",
            C::DeadWhen => "remove the unreachable `when` block",
            C::DeprecatedSyntax => "run `arc fmt --fix` to migrate deprecated syntax",
            C::UnknownHintKey => "fix the key name to match the hint dict schema",
            C::ReservedShadow => "rename the binding so it does not shadow part metadata",
            C::UnknownStandard => "use a cataloged standard reference such as ISO 286-1:2010",
            C::StandardDomainMismatch => "cite a standard belonging to the expected domain",
            C::SupersededStandard => "replace the superseded standard with its active edition",
        };
        out.push(Note {
            file: finding.file,
            line: finding.line,
            at: finding.at,
            message: format!("{} ({})", finding.message, finding.fix),
            fix,
        });
    }
    out
}

#[cfg(test)]
#[path = "lint.test.rs"]
mod tests;
