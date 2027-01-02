use std::collections::{BTreeMap, BTreeSet};

use crate::syntax::{Expr, Origin, PartDecl, PartMember, Pattern, TypeExpr};

use crate::eval::env::{Scope, Unknown};
use crate::eval::error::EvalError;
use crate::eval::engine::call::match_pattern;
use crate::eval::engine::expr::Evaluator;
use crate::eval::engine::join::{eval_joins, spread};
use crate::eval::engine::unknown::settle;
use crate::eval::ops::lit::format_origin;
use crate::eval::value::{EvaluatedInvariant, EvaluatedJoin, EvaluatedPart, Value, derive_part_topo_id};
use arc_kernel::units::{Dims, Quantity};

#[derive(Debug)]
struct Port {
    name: String,
    kind: String,
    given: Vec<Expr>,
    start: u32,
}

#[derive(Debug, Default)]
struct Pending {
    invariants: Vec<PendingInvariant>,
    ifs: Vec<PartMember>,
    patterns: Vec<(Pattern, Expr)>,
    typed: Vec<(String, TypeExpr, u32)>,
    ports: Vec<Port>,
}

#[derive(Debug, Clone)]
struct PendingInvariant {
    expr: crate::syntax::Expr,
    origin: Option<Origin>,
    message: Option<String>,
    start: u32,
}

pub(crate) fn eval_part_instance(
    evaluator: &mut Evaluator,
    caller: &Scope,
    home: usize,
    decl: &PartDecl,
    path: String,
    depth: usize,
    args: Vec<Option<Value>>,
) -> Result<EvaluatedPart, EvalError> {
    let all_default = args.iter().all(Option::is_none);
    let (scope, per) = enter_part(evaluator, caller, home, decl, path, depth, args)?;
    let inputs = (!decl.contracts.is_empty()).then(|| scope.clone());
    build_part(evaluator, decl, scope, per, all_default)
        .map_err(|error| inputs.and_then(|scope| evaluator.header_fault(&scope, &decl.contracts)).unwrap_or(error))
}

fn enter_part(
    evaluator: &mut Evaluator,
    caller: &Scope,
    home: usize,
    decl: &PartDecl,
    path: String,
    depth: usize,
    args: Vec<Option<Value>>,
) -> Result<(Scope, BTreeMap<String, String>), EvalError> {
    evaluator.tick()?;
    if depth > evaluator.config.max_depth {
        return Err(EvalError::RecursionLimit {
            part: decl.name.clone(),
            depth,
            max_depth: evaluator.config.max_depth,
        });
    }
    evaluator.meet_needs(caller, home, &decl.name, decl.needs.as_ref())?;
    let mut scope = caller.child_call(home, path, depth);
    let mut per = BTreeMap::new();
    if let Some(origin) = &decl.origin {
        let _ = per.insert(String::new(), format_origin(origin));
    }
    let mut arg_iter = args.into_iter();
    for param in &decl.params {
        let val = if let Some(arg) = arg_iter.next().flatten() {
            arg
        } else if let Some(default_expr) = &param.default {
            if let Some(origin) = param.origin.as_ref().or_else(|| stated(default_expr)) {
                let _ = per.insert(param.name.clone(), format_origin(origin));
            }
            evaluator.eval_expr(&mut scope, default_expr)?
        } else {
            return Err(EvalError::MissingParameter {
                target: decl.name.clone(),
                param: param.name.clone(),
            });
        };
        let _ = scope.locals.insert(param.name.clone(), val);
    }
    Ok((scope, per))
}

fn build_part(
    evaluator: &mut Evaluator,
    decl: &PartDecl,
    mut scope: Scope,
    mut per: BTreeMap<String, String>,
    all_default: bool,
) -> Result<EvaluatedPart, EvalError> {
    let (home, path) = (scope.home, scope.path.clone());
    let mut pending = Pending::default();
    pending.typed.extend(decl.params.iter().map(|param| (param.name.clone(), param.ty.clone(), param.span.start)));
    register_members(&mut scope, &decl.members, &mut pending)?;
    let taken = expand_ifs(evaluator, &mut scope, &mut pending)?;

    let mut children = BTreeMap::new();
    for (pat, expr) in pending.patterns {
        let val = evaluator.eval_expr(&mut scope, &expr)?;
        let mut bindings = Vec::new();
        if !match_pattern(&pat, &val, &mut bindings)? {
            return Err(EvalError::NoMatchingArm);
        }
        for (name, bound) in bindings {
            if scope.lazy.contains_key(&name) || scope.locals.contains_key(&name) {
                return Err(EvalError::DuplicateBinding { name });
            }
            if let Value::PartInstance(ref part) = bound {
                let _ = children.insert(name.clone(), part.as_ref().clone());
            }
            let _ = scope.locals.insert(name, bound);
        }
    }

    let settled = if scope.unknowns.is_empty() {
        BTreeSet::new()
    } else {
        let rules: Vec<&Expr> = pending.invariants.iter().map(|rule| &rule.expr).collect();
        settle(evaluator, &mut scope, &rules)?
    };

    per.append(&mut scope.origins);
    let binding_names: Vec<String> = scope.lazy.keys().cloned().collect();
    let mut fields = BTreeMap::new();

    for (name, val) in &scope.locals {
        let _ = fields.insert(name.clone(), val.clone());
    }

    for name in binding_names {
        let value = evaluator.resolve_name(&mut scope, &name)?;
        if let Value::PartInstance(ref part) = value {
            let _ = children.insert(name.clone(), part.as_ref().clone());
        }
        let _ = fields.insert(name, value);
    }

    let file = evaluator.program.paths.get(home).cloned().unwrap_or_default();
    let mut invariants = Vec::with_capacity(pending.invariants.len());
    let mut faults = Vec::new();
    for (name, ty, start) in pending.typed {
        let Some(value) = fields.get(&name) else {
            continue;
        };
        let wants = evaluator.type_fault(&scope, home, &ty, value)?;
        faults.extend(wants.map(|wants| (format!("`{name}` {wants}"), start)));
    }
    for port in pending.ports {
        let wants = evaluator.port_faults(&mut scope, &port.kind, &port.given)?;
        faults.extend(wants.into_iter().map(|wants| (format!("`{}`: {wants}", port.name), port.start)));
    }
    invariants.extend(faults.into_iter().map(|(said, start)| EvaluatedInvariant {
        path: path.clone(),
        message: Some(said.clone()),
        said,
        origin: None,
        passed: false,
        not_run: None,
        file: file.clone(),
        start,
    }));
    let body_fea = (all_default && fields.contains_key("sim") && !fields.contains_key("fea"))
        .then(|| build_fea_part(evaluator, &decl.name, &path))
        .transpose()?
        .flatten();
    for (at, inv) in pending.invariants.into_iter().enumerate() {
        let uses_fea = fields.contains_key("sim")
            && !fields.contains_key("fea")
            && !scope.locals.contains_key("fea")
            && expr_refs_name(&inv.expr, "fea");
        if uses_fea && body_fea.is_none() {
            let reason = fea_not_run_reason(evaluator, &decl.name, all_default);
            let message = inv.message.map(|text| evaluator.rule_text(&mut scope, &text)).transpose()?;
            invariants.push(EvaluatedInvariant {
                path: path.clone(),
                message,
                said: format!("FEA not run: {reason}"),
                origin: inv.origin.as_ref().map(format_origin),
                passed: false,
                not_run: Some(reason),
                file: file.clone(),
                start: inv.start,
            });
            continue;
        }
        let mut req_scope_owned = if uses_fea {
            body_fea.as_ref().map(|fea_part| {
                let mut cloned = scope.clone();
                let _ = cloned.locals.insert("fea".to_owned(), Value::PartInstance(Box::new(fea_part.clone())));
                cloned
            })
        } else {
            None
        };
        let eval_scope = req_scope_owned.as_mut().unwrap_or(&mut scope);
        let passed = settled.contains(&at) || evaluator.eval_expr(eval_scope, &inv.expr)?.as_bool()?;
        let said = if passed {
            String::new()
        } else {
            evaluator.rule_said(eval_scope, &inv.expr, inv.message.as_deref())?
        };
        let message = inv.message.map(|text| evaluator.rule_text(eval_scope, &text)).transpose()?;
        invariants.push(EvaluatedInvariant {
            path: path.clone(),
            message,
            said,
            origin: inv.origin.as_ref().map(format_origin),
            passed,
            not_run: None,
            file: file.clone(),
            start: inv.start,
        });
    }
    if !evaluator.trying {
        let start = evaluator.broken.len();
        evaluator.broken.extend(
            invariants
                .iter()
                .filter(|rule| !rule.passed && rule.not_run.is_none())
                .cloned(),
        );
        if let Some(rule) = evaluator.broken.get(start).filter(|_| evaluator.config.fail_on_invariant) {
            return Err(EvalError::InvariantFailed {
                path,
                message: rule.said.clone(),
            });
        }
    }

    let mut live = Vec::new();
    let mut absent = Vec::new();
    chosen(&decl.members, &taken, &mut live, &mut absent);
    absent.retain(|name| !fields.contains_key(name));
    let mut left_out = BTreeMap::new();
    for member in &live {
        if let Some((name, cond)) = lacking(evaluator, &mut scope, member)? {
            absent.push(name.clone());
            let _ = left_out.insert(name, cond);
        }
    }
    let joins = spread(eval_joins(evaluator, &mut scope, &decl.members, &live)?, &fields)?;
    for join in &joins {
        let off = join_off(join);
        for host in join.hosts.iter().filter_map(|host| host.split('.').next()) {
            if let Some(cond) = left_out.get(host)
                && !off
                && !join.targets.iter().all(|target| left_out.contains_key(target.split('.').next().unwrap_or(target)))
            {
                return Err(EvalError::Absent {
                    name: host.to_owned(),
                    cond: cond.clone(),
                    fix: format!("join it only `when {cond}`, or give `{host}` an `else`"),
                });
            }
        }
    }
    let heads = |names: &[String]| -> Vec<String> {
        let first = names.iter().filter_map(|name| name.split('.').next());
        first.map(str::to_owned).collect()
    };
    let joined: BTreeSet<String> = joins
        .iter()
        .flat_map(|join| [heads(&join.targets), heads(&join.hosts)].concat())
        .collect();
    let mut lets = Vec::new();
    let mut order = Vec::new();
    for member in &live {
        let (name, held) = match member {
            PartMember::Let { name, .. } => (name.clone(), true),
            _ => match assigned(member) {
                Some(name) => (name, false),
                None => continue,
            },
        };
        if left_out.contains_key(&name) {
            continue;
        }
        let parts = placed(&name, &joined, &mut fields, &mut children);
        if held {
            lets.extend(parts.iter().cloned());
            order.extend(parts);
        } else if parts.is_empty() {
            order.push(name);
        } else {
            order.extend(parts);
        }
    }
    let topo_id = derive_part_topo_id(&path, &decl.name)?;
    if let Some(fea_part) = body_fea {
        let _ = fields.insert("fea".to_owned(), Value::PartInstance(Box::new(fea_part)));
    }

    Ok(EvaluatedPart {
        path,
        part_name: decl.name.clone(),
        topo_id,
        fields,
        children,
        invariants,
        joins,
        inputs: decl.params.iter().map(|param| param.name.clone()).collect(),
        order,
        lets,
        absent,
        per,
    })
}

fn fea_not_run_reason(evaluator: &Evaluator, part_name: &str, all_default: bool) -> String {
    let key = part_name.to_ascii_lowercase();
    match evaluator.fea.get(&key).or_else(|| evaluator.fea.get(part_name)) {
        Some(Err(why)) => format!("{part_name}: {why}"),
        Some(Ok(_)) if !all_default => format!("{part_name}: pass no inputs to read its `--fea` result"),
        Some(Ok(_)) => format!("{part_name}: FEA result unavailable"),
        None if evaluator.fea.is_empty() => "pass --fea to read FEA results".to_owned(),
        None => format!("no FEA result for `{part_name}`"),
    }
}

fn build_fea_part(
    evaluator: &Evaluator,
    part_name: &str,
    path: &str,
) -> Result<Option<EvaluatedPart>, EvalError> {
    let key = part_name.to_ascii_lowercase();
    let Some(Ok(ans)) = evaluator.fea.get(&key).or_else(|| evaluator.fea.get(part_name)) else {
        return Ok(None);
    };
    let mut fea_fields = BTreeMap::new();
    let _ = fea_fields.insert("stress".to_owned(), Value::Qty(Quantity::new(ans.stress_mpa * 1e6, Dims::PRESSURE, false)?));
    let _ = fea_fields.insert("moved".to_owned(), Value::Qty(Quantity::new(ans.moved_mm * 1e-3, Dims::LENGTH, false)?));
    let _ = fea_fields.insert("limit".to_owned(), Value::Qty(Quantity::new(ans.limit_mpa * 1e6, Dims::PRESSURE, false)?));
    let _ = fea_fields.insert("reserve".to_owned(), Value::Qty(Quantity::dimensionless(ans.reserve)?));
    let fea_path = format!("{path}.fea");
    let fea_id = derive_part_topo_id(&fea_path, "FeaResult")?;
    Ok(Some(EvaluatedPart {
        path: fea_path,
        part_name: "FeaResult".to_owned(),
        topo_id: fea_id,
        fields: fea_fields,
        children: BTreeMap::new(),
        invariants: Vec::new(),
        joins: Vec::new(),
        inputs: Vec::new(),
        order: Vec::new(),
        absent: Vec::new(),
        lets: Vec::new(),
        per: BTreeMap::new(),
    }))
}

fn expr_refs_name(expr: &Expr, target: &str) -> bool {
    match expr {
        Expr::Ident { name, .. } => name == target,
        Expr::Paren { inner, .. }
        | Expr::Origin { expr: inner, .. }
        | Expr::Unary { expr: inner, .. }
        | Expr::Field { target: inner, .. }
        | Expr::Anchor { target: inner, .. }
        | Expr::FactoredUnit { expr: inner, .. }
        | Expr::Placed { value: inner, .. }
        | Expr::Fit { value: inner, .. } => expr_refs_name(inner, target),
        Expr::Binary { lhs, rhs, .. } | Expr::Pipe { lhs, rhs, .. } => {
            expr_refs_name(lhs, target) || expr_refs_name(rhs, target)
        }
        Expr::Range { start, end, .. } => expr_refs_name(start, target) || expr_refs_name(end, target),
        Expr::Tolerance { value, tol, .. } => {
            expr_refs_name(value, target) || expr_refs_name(&tol.delta, target)
        }
        Expr::AsymTolerance { base, upper, lower, .. } => {
            expr_refs_name(base, target) || expr_refs_name(upper, target) || expr_refs_name(lower, target)
        }
        Expr::Index { target: inner, index, .. } => {
            expr_refs_name(inner, target) || expr_refs_name(index, target)
        }
        Expr::Call { callee, args, .. } => {
            expr_refs_name(callee, target) || args.iter().any(|a| expr_refs_name(a, target))
        }
        Expr::List { items, .. } | Expr::Tuple { items, .. } => {
            items.iter().any(|a| expr_refs_name(a, target))
        }
        Expr::If { cond, then_branch, else_branch, .. } => {
            expr_refs_name(cond, target)
                || expr_refs_name(then_branch, target)
                || else_branch.as_deref().is_some_and(|e| expr_refs_name(e, target))
        }
        Expr::Block { stmts, tail, .. } => {
            stmts.iter().any(|s| match s {
                crate::syntax::Stmt::Let { value, .. } => expr_refs_name(value, target),
                crate::syntax::Stmt::Expr { expr, .. }
                | crate::syntax::Stmt::Require { expr, .. } => expr_refs_name(expr, target),
            }) || tail.as_deref().is_some_and(|e| expr_refs_name(e, target))
        }
        Expr::StructLit { fields, spread, .. } => {
            fields.iter().any(|f| f.value.as_ref().is_some_and(|v| expr_refs_name(v, target)))
                || spread.as_deref().is_some_and(|e| expr_refs_name(e, target))
        }
        Expr::Match { scrutinee, arms, .. } => {
            expr_refs_name(scrutinee, target)
                || arms.iter().any(|a| {
                    a.guard.as_ref().is_some_and(|g| expr_refs_name(g, target))
                        || expr_refs_name(&a.body, target)
                })
        }
        Expr::For { iter, filter, body, .. } => {
            expr_refs_name(iter, target)
                || filter.as_deref().is_some_and(|f| expr_refs_name(f, target))
                || expr_refs_name(body, target)
        }
        Expr::Provide { body, .. } | Expr::Lambda { body, .. } => expr_refs_name(body, target),
        _ => false,
    }
}

fn join_off(join: &EvaluatedJoin) -> bool {
    matches!(join.options.get("when"), Some(Value::Bool(false)))
}

pub(crate) fn omitted(expr: &Expr) -> Option<&Expr> {
    match expr {
        Expr::If {
            cond,
            else_branch: None,
            ..
        } => Some(cond),
        Expr::Paren { inner, .. } => omitted(inner),
        Expr::Call { callee, args, .. }
            if matches!(callee.as_ref(), Expr::Ident { name, .. } if name == "cut") =>
        {
            args.first().and_then(omitted)
        }
        _ => None,
    }
}

fn lacking(
    evaluator: &mut Evaluator,
    scope: &mut Scope,
    member: &PartMember,
) -> Result<Option<(String, String)>, EvalError> {
    let (name, value) = match member {
        PartMember::Assign { name, value, .. }
        | PartMember::Let {
            name,
            value,
            pattern: None,
            ..
        } => (name, value),
        _ => return Ok(None),
    };
    let Some(cond) = omitted(value) else {
        return Ok(None);
    };
    if evaluator.eval_expr(scope, cond)?.as_bool()? {
        return Ok(None);
    }
    Ok(Some((name.clone(), crate::syntax::format_expr(cond))))
}

fn placed(
    name: &str,
    joined: &BTreeSet<String>,
    fields: &mut BTreeMap<String, Value>,
    children: &mut BTreeMap<String, EvaluatedPart>,
) -> Vec<String> {
    if children.contains_key(name) {
        return joined.contains(name).then(|| name.to_owned()).into_iter().collect();
    }
    let Some(Value::List(items)) = fields.get(name).cloned() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let one = |index: usize| format!("{name}[{index}]");
    if !(0..items.len()).any(|index| joined.contains(&one(index))) {
        return out;
    }
    for (index, item) in items.into_iter().enumerate() {
        let one = one(index);
        if let Value::PartInstance(part) = &item {
            let _ = children.insert(one.clone(), part.as_ref().clone());
            let _ = fields.insert(one.clone(), item);
            out.push(one);
        }
    }
    out
}

fn bind(
    scope: &mut Scope,
    name: &str,
    value: &Expr,
    origin: Option<&Origin>,
) -> Result<(), EvalError> {
    if let Some(origin) = origin.or_else(|| stated(value)) {
        let _ = scope.origins.insert(name.to_owned(), format_origin(origin));
    }
    scope.insert_lazy(name.to_owned(), value.clone())
}

fn stated(expr: &Expr) -> Option<&Origin> {
    match expr {
        Expr::Origin { origin, .. } => Some(origin),
        Expr::Paren { inner, .. } => stated(inner),
        _ => None,
    }
}

fn chosen<'a>(
    members: &'a [PartMember],
    taken: &BTreeMap<u32, bool>,
    live: &mut Vec<&'a PartMember>,
    absent: &mut Vec<String>,
) {
    for member in members {
        let mut inner = member;
        while let PartMember::Attributed { member, .. } = inner {
            inner = member;
        }
        let PartMember::If {
            then_members,
            else_members,
            span,
            ..
        } = inner
        else {
            live.push(inner);
            continue;
        };
        let (kept, left) = match taken.get(&span.start) {
            Some(true) => (Some(then_members), vec![else_members]),
            Some(false) => (Some(else_members), vec![then_members]),
            None => (None, vec![then_members, else_members]),
        };
        if let Some(kept) = kept {
            chosen(kept, taken, live, absent);
        }
        let mut unused = Vec::new();
        for branch in left {
            chosen(branch, &BTreeMap::new(), &mut unused, absent);
        }
        absent.extend(unused.into_iter().filter_map(assigned));
    }
}

fn assigned(member: &PartMember) -> Option<String> {
    match member {
        PartMember::Attributed { member, .. } => assigned(member),
        PartMember::Assign { name, .. } => Some(name.clone()),
        _ => None,
    }
}

fn register_members(
    scope: &mut Scope,
    members: &[PartMember],
    pending: &mut Pending,
) -> Result<(), EvalError> {
    for member in members {
        register_member(scope, member, pending)?;
    }
    Ok(())
}

fn register_member(
    scope: &mut Scope,
    member: &PartMember,
    pending: &mut Pending,
) -> Result<(), EvalError> {
    match member {
        PartMember::Attributed { member: inner, .. } => {
            register_member(scope, inner, pending)?;
        }
        PartMember::Let {
            name,
            pattern,
            ty,
            value,
            origin,
            span,
        } => {
            if let Some(pat) = pattern {
                pending.patterns.push((pat.clone(), value.clone()));
            } else {
                bind(scope, name, value, origin.as_ref())?;
                pending.typed.extend(ty.iter().map(|ty| (name.clone(), ty.clone(), span.start)));
            }
        }
        PartMember::Assign {
            name, ty, value, origin, span,
        } => {
            bind(scope, name, value, origin.as_ref())?;
            pending.typed.extend(ty.iter().map(|ty| (name.clone(), ty.clone(), span.start)));
        }
        PartMember::Require {
            expr,
            origin,
            message,
            span,
            ..
        } => {
            pending.invariants.push(PendingInvariant {
                expr: expr.clone(),
                origin: origin.clone(),
                message: message.clone(),
                start: span.start,
            });
        }
        PartMember::If { .. } => {
            pending.ifs.push(member.clone());
        }
        PartMember::Unknown {
            name, ty, domain, span, ..
        } => {
            pending.typed.push((name.clone(), ty.clone(), span.start));
            if scope.locals.contains_key(name) || scope.lazy.contains_key(name) {
                return Err(EvalError::DuplicateBinding { name: name.clone() });
            }
            let unknown = Unknown {
                ty: ty.clone(),
                domain: domain.clone(),
            };
            let _ = scope.unknowns.insert(name.clone(), unknown);
        }
        PartMember::Port { name, path, args, span } => {
            pending.ports.extend(path.segments.last().map(|kind| Port {
                name: name.clone(),
                kind: kind.clone(),
                given: args.clone(),
                start: span.start,
            }));
        }
        PartMember::Join { .. }
        | PartMember::Expr { .. } => {}
    }
    Ok(())
}

fn expand_ifs(
    evaluator: &mut Evaluator,
    scope: &mut Scope,
    pending: &mut Pending,
) -> Result<BTreeMap<u32, bool>, EvalError> {
    let mut decided = BTreeMap::new();
    while !pending.ifs.is_empty() {
        let current = core::mem::take(&mut pending.ifs);
        for member in current {
            if let PartMember::If {
                cond,
                then_members,
                else_members,
                span,
                ..
            } = member
            {
                let taken = evaluator.eval_expr(scope, &cond)?.as_bool()?;
                let _ = decided.insert(span.start, taken);
                let branch = if taken { &then_members } else { &else_members };
                register_members(scope, branch, pending)?;
            }
        }
    }
    Ok(decided)
}
