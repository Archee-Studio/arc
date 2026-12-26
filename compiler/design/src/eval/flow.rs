use arc_syntax::{CompClause, Expr, MatchArm, Op, Pattern, RecordItem, Span};

use super::expr::{Env, Reach, flag, run, run_val};
use super::sugar::{
    Bound, MAX_COMP_ITEMS, Outcome, eval_range, in_range, materialize_range, merge_record_item,
};
use crate::value::{Value, Wrong, combine};

pub(super) fn run_spread<R: Reach>(
    reach: &R,
    env: &Env,
    items: &[RecordItem],
) -> Result<Outcome, R::Stop> {
    let mut fields = Vec::new();
    for item in items {
        match item {
            RecordItem::Spread(sub) => {
                let val = run_val(reach, env, sub)?;
                match val {
                    Value::Record(pairs) => {
                        for (k, v) in pairs {
                            merge_record_item(&mut fields, k, v);
                        }
                    }
                    other => {
                        return Err(reach.wrong(
                            sub.span,
                            Wrong::new(
                                format!("cannot spread {} into a record", other.what()),
                                "spread a record with `..base`",
                            ),
                        ));
                    }
                }
            }
            RecordItem::Field(field) => {
                let val = run_val(reach, env, &field.value)?;
                merge_record_item(&mut fields, field.name.text.clone(), val);
            }
        }
    }
    Ok(Outcome::Val(Value::Record(fields)))
}

pub(super) fn run_comp<R: Reach>(
    reach: &R,
    env: &mut Env,
    clauses: &[CompClause],
    body: &Expr,
    out: &mut Vec<Value>,
) -> Result<(), R::Stop> {
    let Some((clause, rest)) = clauses.split_first() else {
        if out.len() >= MAX_COMP_ITEMS {
            return Err(reach.wrong(
                body.span,
                Wrong::new(
                    format!("list comprehension exceeds safety cap of {MAX_COMP_ITEMS} items"),
                    "use a smaller range or stronger filter",
                ),
            ));
        }
        out.push(run_val(reach, env, body)?);
        return Ok(());
    };
    let iter_out = run(reach, env, &clause.iter)?;
    let items = match iter_out {
        Outcome::Val(Value::List(list)) => list,
        Outcome::Range {
            start,
            end,
            inclusive,
        } => {
            let bound = if inclusive {
                Bound::Inclusive
            } else {
                Bound::Exclusive
            };
            materialize_range(start.as_ref(), end.as_ref(), bound)
        }
        .map_err(|wrong| reach.wrong(clause.iter.span, wrong))?,
        Outcome::Absent => {
            return Err(reach.wrong(
                clause.iter.span,
                Wrong::new("cannot iterate over none", "use a list or range"),
            ));
        }
        Outcome::Val(other) => {
            return Err(reach.wrong(
                clause.iter.span,
                Wrong::new(
                    format!("cannot iterate over {}", other.what()),
                    "use a list or range",
                ),
            ));
        }
    };
    if items.len() > MAX_COMP_ITEMS {
        return Err(reach.wrong(
            clause.iter.span,
            Wrong::new(
                format!("comprehension source exceeds safety cap of {MAX_COMP_ITEMS} items"),
                "use a smaller range or list",
            ),
        ));
    }
    for item in items {
        env.locals
            .push((clause.name.text.clone(), Outcome::Val(item)));
        let mut keep = true;
        for guard in &clause.guards {
            match flag(reach, env, guard) {
                Ok(true) => {}
                Ok(false) => {
                    keep = false;
                    break;
                }
                Err(stop) => {
                    env.locals.pop();
                    return Err(stop);
                }
            }
        }
        if keep && let Err(stop) = run_comp(reach, env, rest, body, out) {
            env.locals.pop();
            return Err(stop);
        }
        env.locals.pop();
    }
    Ok(())
}

fn match_pattern<R: Reach>(
    reach: &R,
    env: &Env,
    scrutinee: &Value,
    pattern: &Pattern,
    span: Span,
) -> Result<bool, R::Stop> {
    match pattern {
        Pattern::Wild => Ok(true),
        Pattern::Value(expr) => {
            let pat = run_val(reach, env, expr)?;
            combine(Op::Equal, scrutinee, &pat)
                .map(|val| val.flag() == Some(true))
                .map_err(|wrong| reach.wrong(span, wrong))
        }
        Pattern::Range {
            start,
            end,
            inclusive,
        } => {
            let s = match start {
                Some(expr) => Some(run_val(reach, env, expr)?),
                None => None,
            };
            let e = match end {
                Some(expr) => Some(run_val(reach, env, expr)?),
                None => None,
            };
            let bound = if *inclusive {
                Bound::Inclusive
            } else {
                Bound::Exclusive
            };
            let Outcome::Range {
                start: sq,
                end: eq,
                inclusive: inc,
            } = eval_range(s.as_ref(), e.as_ref(), bound)
                .map_err(|wrong| reach.wrong(span, wrong))?
            else {
                return Ok(false);
            };
            let inc_bound = if inc {
                Bound::Inclusive
            } else {
                Bound::Exclusive
            };
            in_range(scrutinee, sq.as_ref(), eq.as_ref(), inc_bound)
                .map_err(|wrong| reach.wrong(span, wrong))
        }
    }
}

pub(super) fn run_match<R: Reach>(
    reach: &R,
    env: &Env,
    value: &Expr,
    arms: &[MatchArm],
    span: Span,
) -> Result<Outcome, R::Stop> {
    reach.check_match(arms, span)?;
    let scrutinee = run_val(reach, env, value)?;
    for arm in arms {
        for pattern in &arm.patterns {
            if match_pattern(reach, env, &scrutinee, pattern, arm.span)? {
                return run(reach, env, &arm.body);
            }
        }
    }
    Err(reach.wrong(
        span,
        Wrong::new(
            format!("no match arm covered {scrutinee}"),
            "add a matching arm or a `_ => ...` fallback",
        ),
    ))
}
