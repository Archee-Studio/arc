use std::collections::BTreeMap;

use crate::syntax::{Expr, JoinKind, JoinOption, PartMember};

use crate::eval::engine::expr::Evaluator;
use crate::eval::env::Scope;
use crate::eval::error::EvalError;
use crate::eval::kinematics::lower::expr_label;
use crate::eval::value::{EvaluatedJoin, Value};

pub const PLACE_OPTIONS: [&str; 2] = ["from", "overlap"];
const SHARED_LISTS: [&str; 8] = ["from", "overlap", "grid", "step", "axis", "range", "centre", "travel"];

pub(crate) fn spread(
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

pub(crate) fn eval_joins(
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
