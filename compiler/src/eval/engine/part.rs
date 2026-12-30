use std::collections::{BTreeMap, BTreeSet};

use crate::syntax::{Expr, JoinKind, JoinOption, Origin, PartDecl, PartMember, Pattern};

use crate::eval::env::{Scope, Unknown};
use crate::eval::error::EvalError;
use crate::eval::engine::call::match_pattern;
use crate::eval::engine::expr::Evaluator;
use crate::eval::engine::unknown::settle;
use crate::eval::kinematics::lower::expr_label;
use crate::eval::ops::lit::format_origin;
use crate::eval::value::{EvaluatedInvariant, EvaluatedJoin, EvaluatedPart, Value, derive_part_topo_id};

pub const PLACE_OPTIONS: [&str; 2] = ["from", "overlap"];
const SHARED_LISTS: [&str; 8] = ["from", "overlap", "grid", "step", "axis", "range", "centre", "travel"];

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
    evaluator.tick()?;
    if depth > evaluator.config.max_depth {
        return Err(EvalError::RecursionLimit {
            part: decl.name.clone(),
            depth,
            max_depth: evaluator.config.max_depth,
        });
    }
    evaluator.meet_needs(caller, home, &decl.name, decl.needs.as_ref())?;
    let mut scope = caller.child_call(home, path.clone(), depth);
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

    let mut pending_invariants = Vec::new();
    let mut pending_ifs = Vec::new();
    let mut pending_patterns = Vec::new();
    register_members(
        &mut scope,
        &decl.members,
        &mut pending_invariants,
        &mut pending_ifs,
        &mut pending_patterns,
    )?;
    let taken = expand_ifs(
        evaluator,
        &mut scope,
        pending_ifs,
        &mut pending_invariants,
        &mut pending_patterns,
    )?;

    let mut children = BTreeMap::new();
    for (pat, expr) in pending_patterns {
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
        let rules: Vec<&Expr> = pending_invariants.iter().map(|rule| &rule.expr).collect();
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

    let mut invariants = Vec::with_capacity(pending_invariants.len());
    for (at, inv) in pending_invariants.into_iter().enumerate() {
        let passed = settled.contains(&at) || evaluator.eval_expr(&mut scope, &inv.expr)?.as_bool()?;
        let message = inv.message.map(|text| evaluator.rule_text(&mut scope, &text)).transpose()?;
        invariants.push(EvaluatedInvariant {
            message: message.clone(),
            origin: inv.origin.as_ref().map(format_origin),
            passed,
            file: evaluator.program.paths.get(home).cloned().unwrap_or_default(),
            start: inv.start,
        });
        if evaluator.config.fail_on_invariant && !passed {
            return Err(EvalError::InvariantFailed {
                path,
                message: message.unwrap_or_else(|| "invariant violated".to_owned()),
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

fn spread(
    joins: Vec<EvaluatedJoin>,
    fields: &BTreeMap<String, Value>,
) -> Result<Vec<EvaluatedJoin>, EvalError> {
    let parts = |target: &str| {
        let list = target.split('.').next().unwrap_or(target);
        match fields.get(list) {
            Some(Value::List(items)) => Some((list.to_owned(), items.len())),
            _ => None,
        }
    };
    let mut out = Vec::new();
    for join in joins {
        if !join.targets.iter().any(|target| parts(target).is_some()) {
            out.push(join);
            continue;
        }
        let mut chain = Vec::new();
        for target in &join.targets {
            let Some((list, count)) = parts(target) else {
                chain.push((target.clone(), join.options.clone()));
                continue;
            };
            let rest = target.strip_prefix(list.as_str()).unwrap_or_default();
            for index in 0..count {
                let options = own_options(&join.options, &list, (index, count))?;
                chain.push((format!("{list}[{index}]{rest}"), options));
            }
        }
        if join.kind == JoinKind::Chain {
            let targets = chain.into_iter().map(|(target, _)| target).collect();
            out.push(EvaluatedJoin { targets, ..join });
            continue;
        }
        out.extend(chain.into_iter().map(|(target, options)| EvaluatedJoin {
            targets: vec![target],
            kind: join.kind,
            hosts: join.hosts.clone(),
            options,
        }));
    }
    Ok(out)
}

fn own_options(
    options: &BTreeMap<String, Value>,
    list: &str,
    (index, count): (usize, usize),
) -> Result<BTreeMap<String, Value>, EvalError> {
    let mut out = BTreeMap::new();
    for (name, value) in options {
        let own = match value {
            Value::List(places) if !SHARED_LISTS.contains(&name.as_str()) => places
                .get(index)
                .filter(|_| places.len() == count)
                .ok_or_else(|| EvalError::PlacesMissing {
                    option: name.clone(),
                    places: places.len(),
                    list: list.to_owned(),
                    parts: count,
                })?,
            whole => whole,
        };
        let _ = out.insert(name.clone(), own.clone());
    }
    Ok(out)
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

fn place_name(expr: &Expr) -> Result<String, EvalError> {
    let name = expr_label(expr);
    if name.is_empty() {
        return Err(EvalError::Unsupported {
            what: "a join of something without a name",
        });
    }
    Ok(name)
}

fn eval_join_options(
    evaluator: &mut Evaluator,
    scope: &mut Scope,
    options: &[JoinOption],
) -> Result<BTreeMap<String, Value>, EvalError> {
    let mut out = BTreeMap::new();
    for option in options {
        let value = if PLACE_OPTIONS.contains(&option.name.as_str()) {
            match &option.value {
                Expr::List { items, .. } => {
                    let names: Result<Vec<String>, _> = items.iter().map(place_name).collect();
                    Value::List(names?.into_iter().map(Value::Text).collect())
                }
                one => match place_name(one) {
                    Ok(name) => Value::Text(name),
                    Err(_) => evaluator.eval_expr(scope, one)?,
                },
            }
        } else {
            evaluator.eval_expr(scope, &option.value)?
        };
        let _ = out.insert(option.name.clone(), value);
    }
    Ok(out)
}

fn declares_port(members: &[PartMember], wanted: &str) -> bool {
    members.iter().any(|member| match member {
        PartMember::Attributed { member, .. } => {
            declares_port(core::slice::from_ref(member.as_ref()), wanted)
        }
        PartMember::Port { name, .. } => name == wanted,
        PartMember::If {
            then_members,
            else_members,
            ..
        } => declares_port(then_members, wanted) || declares_port(else_members, wanted),
        _ => false,
    })
}

fn is_port(
    evaluator: &mut Evaluator,
    scope: &mut Scope,
    own: &[PartMember],
    target: &Expr,
) -> bool {
    match target {
        Expr::Ident { name, .. } => declares_port(own, name),
        Expr::Anchor { target, .. } | Expr::Index { target, .. } => {
            is_port(evaluator, scope, own, target)
        }
        Expr::Field { target, name, .. } => {
            if matches!(target.as_ref(), Expr::SelfRef { .. }) {
                return declares_port(own, name);
            }
            let Ok(Value::PartInstance(child)) = evaluator.eval_expr(scope, target) else {
                return false;
            };
            evaluator
                .find_part(scope.home, &child.part_name)
                .is_some_and(|(_, decl)| declares_port(&decl.members, name))
        }
        _ => false,
    }
}

fn eval_joins(
    evaluator: &mut Evaluator,
    scope: &mut Scope,
    own: &[PartMember],
    members: &[&PartMember],
) -> Result<Vec<EvaluatedJoin>, EvalError> {
    let mut out = Vec::new();
    for member in members {
        match member {
            PartMember::Join {
                kind: JoinKind::Chain,
                targets,
                ..
            } if targets.iter().any(|one| is_port(evaluator, scope, own, one)) => {}
            PartMember::Join {
                targets,
                kind,
                hosts,
                options,
                entries,
                ..
            } => {
                let hosts: Result<Vec<String>, _> = hosts.iter().map(place_name).collect();
                let hosts = hosts?;
                let shared = eval_join_options(evaluator, scope, options)?;
                if entries.is_empty() {
                    let targets: Result<Vec<String>, _> = targets.iter().map(place_name).collect();
                    out.push(EvaluatedJoin {
                        targets: targets?,
                        kind: *kind,
                        hosts,
                        options: shared,
                    });
                    continue;
                }
                for entry in entries {
                    let mut options = shared.clone();
                    options.extend(eval_join_options(evaluator, scope, &entry.options)?);
                    out.push(EvaluatedJoin {
                        targets: vec![place_name(&entry.target)?],
                        kind: *kind,
                        hosts: hosts.clone(),
                        options,
                    });
                }
            }
            _ => {}
        }
    }
    Ok(out)
}

fn register_members(
    scope: &mut Scope,
    members: &[PartMember],
    pending_invariants: &mut Vec<PendingInvariant>,
    pending_ifs: &mut Vec<PartMember>,
    pending_patterns: &mut Vec<(Pattern, Expr)>,
) -> Result<(), EvalError> {
    for member in members {
        register_member(scope, member, pending_invariants, pending_ifs, pending_patterns)?;
    }
    Ok(())
}

fn register_member(
    scope: &mut Scope,
    member: &PartMember,
    pending_invariants: &mut Vec<PendingInvariant>,
    pending_ifs: &mut Vec<PartMember>,
    pending_patterns: &mut Vec<(Pattern, Expr)>,
) -> Result<(), EvalError> {
    match member {
        PartMember::Attributed { member: inner, .. } => {
            register_member(scope, inner, pending_invariants, pending_ifs, pending_patterns)?;
        }
        PartMember::Let {
            name,
            pattern,
            value,
            origin,
            ..
        } => {
            if let Some(pat) = pattern {
                pending_patterns.push((pat.clone(), value.clone()));
            } else {
                bind(scope, name, value, origin.as_ref())?;
            }
        }
        PartMember::Assign {
            name, value, origin, ..
        } => {
            bind(scope, name, value, origin.as_ref())?;
        }
        PartMember::Require {
            expr,
            origin,
            message,
            span,
            ..
        } => {
            pending_invariants.push(PendingInvariant {
                expr: expr.clone(),
                origin: origin.clone(),
                message: message.clone(),
                start: span.start,
            });
        }
        PartMember::If { .. } => {
            pending_ifs.push(member.clone());
        }
        PartMember::Unknown {
            name, ty, domain, ..
        } => {
            if scope.locals.contains_key(name) || scope.lazy.contains_key(name) {
                return Err(EvalError::DuplicateBinding { name: name.clone() });
            }
            let unknown = Unknown {
                ty: ty.clone(),
                domain: domain.clone(),
            };
            let _ = scope.unknowns.insert(name.clone(), unknown);
        }
        PartMember::Port { .. }
        | PartMember::Join { .. }
        | PartMember::Expr { .. } => {}
    }
    Ok(())
}

fn expand_ifs(
    evaluator: &mut Evaluator,
    scope: &mut Scope,
    initial_ifs: Vec<PartMember>,
    pending_invariants: &mut Vec<PendingInvariant>,
    pending_patterns: &mut Vec<(Pattern, Expr)>,
) -> Result<BTreeMap<u32, bool>, EvalError> {
    let mut decided = BTreeMap::new();
    let mut queue = initial_ifs;
    while !queue.is_empty() {
        let current = core::mem::take(&mut queue);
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
                register_members(scope, branch, pending_invariants, &mut queue, pending_patterns)?;
            }
        }
    }
    Ok(decided)
}
