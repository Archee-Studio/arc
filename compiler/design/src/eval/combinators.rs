use arc_syntax::{Expr, ExprKind, Source, Span, expression};

use super::expr::{Env, Reach, run, run_val};
use super::mirror::{Axis, mirror_axis, negate_coord, translate_xy};
use super::sugar::{MAX_COMP_ITEMS, Outcome, eval_at};
use crate::call::call;
use crate::value::{Quantity, Value, Wrong, alike, is_poly_zero};

fn is_combinator(name: &str) -> bool {
    matches!(
        name,
        "mirror_x"
            | "mirror_y"
            | "translate_xy"
            | "offset_xy"
            | "map"
            | "filter"
            | "flat_map"
            | "sum"
            | "zip"
            | "len"
            | "reverse"
            | "range"
    )
}

pub(super) fn eval_call<R: Reach>(
    reach: &R,
    env: &Env,
    name: &str,
    args: &[Expr],
    span: Span,
) -> Result<Outcome, R::Stop> {
    if let ("if", [test, yes, no]) = (name, args)
        && let Value::Flag(flag) = run_val(reach, env, test)?
    {
        return run(reach, env, if flag { yes } else { no });
    }
    if let ("at", [list_expr, idx_expr]) = (name, args) {
        let list = run_val(reach, env, list_expr)?;
        let idx = run_val(reach, env, idx_expr)?;
        return eval_at(&list, &idx)
            .map(Outcome::Val)
            .map_err(|wrong| reach.wrong(span, wrong));
    }
    if is_combinator(name) {
        return eval_combinator(reach, env, name, args, span);
    }
    let vals = args
        .iter()
        .map(|arg| run_val(reach, env, arg))
        .collect::<Result<Vec<_>, _>>()?;
    if matches!(name, "table" | "table_source") {
        return super::expr::call_table(reach, name, &vals)
            .map(Outcome::Val)
            .map_err(|wrong| reach.wrong(span, wrong));
    }
    call(name, &vals)
        .map(Outcome::Val)
        .map_err(|wrong| reach.wrong(span, wrong))
}

fn eval_combinator<R: Reach>(
    reach: &R,
    env: &Env,
    name: &str,
    args: &[Expr],
    span: Span,
) -> Result<Outcome, R::Stop> {
    match (name, args) {
        ("map", [list_expr, fn_expr]) => eval_map(reach, env, list_expr, fn_expr, span),
        ("filter", [list_expr, pred_expr]) => eval_filter(reach, env, list_expr, pred_expr, span),
        ("flat_map", [list_expr, fn_expr]) => eval_flat_map(reach, env, list_expr, fn_expr, span),
        _ => {
            let vals = args
                .iter()
                .map(|arg| run_val(reach, env, arg))
                .collect::<Result<Vec<_>, _>>()?;
            run_value_combinator(name, &vals)
                .map(Outcome::Val)
                .map_err(|wrong| reach.wrong(span, wrong))
        }
    }
}

fn run_value_combinator(name: &str, args: &[Value]) -> Result<Value, Wrong> {
    match (name, args) {
        ("mirror_x", [pts]) => mirror_axis(pts, Axis::X),
        ("mirror_y", [pts]) => mirror_axis(pts, Axis::Y),
        ("translate_xy" | "offset_xy", [pts, dx, dy]) => translate_xy(pts, dx, dy),
        ("sum", [Value::List(items)]) => {
            if items.is_empty() {
                Ok(Value::Number(Quantity {
                    base: 0.0,
                    dims: [0; 5],
                    unit: None,
                    fit: None,
                    worked: false,
                }))
            } else {
                call("sum", args)
            }
        }
        ("zip", [Value::List(a), Value::List(b)]) => {
            let pairs = a
                .iter()
                .zip(b.iter())
                .map(|(x, y)| Value::List(vec![x.clone(), y.clone()]))
                .collect();
            Ok(Value::List(pairs))
        }
        ("len", [Value::List(items)]) => {
            Ok(Value::Number(Quantity::plain(count_iter(items.iter()))))
        }
        ("len", [Value::Text(text)]) => {
            Ok(Value::Number(Quantity::plain(count_iter(text.chars()))))
        }
        ("reverse", [Value::List(items)]) => {
            let mut out = items.clone();
            out.reverse();
            Ok(Value::List(out))
        }
        ("reverse", [Value::Text(text)]) => Ok(Value::Text(text.chars().rev().collect())),
        ("range", [end]) => eval_range_list(None, end, None),
        ("range", [start, end]) => eval_range_list(Some(start), end, None),
        ("range", [start, end, step]) => eval_range_list(Some(start), end, Some(step)),
        _ => Err(Wrong::new(
            format!("`{name}` got invalid arguments"),
            combinator_hint(name),
        )),
    }
}

fn combinator_hint(name: &str) -> &'static str {
    match name {
        "mirror_x" => "write mirror_x([[x, y], ...])",
        "mirror_y" => "write mirror_y([[x, y], ...])",
        "translate_xy" | "offset_xy" => "write translate_xy(pts, dx, dy)",
        "sum" => "write sum([10 mm, 20 mm])",
        "zip" => "write zip([1, 2], [3, 4])",
        "len" => "write len(list_or_text)",
        "reverse" => "write reverse(list_or_text)",
        "range" => "write range(end), range(start, end), or range(start, end, step)",
        "map" => "write map(list, \"x * 2\") or map(list, abs)",
        "filter" => "write filter(list, \"x > 0 mm\") or filter(list, mask)",
        "flat_map" => "write flat_map(list, \"[x, x * 2]\") or flat_map(list, \"x\")",
        _ => "check the function arguments",
    }
}

fn count_iter<I: Iterator>(iter: I) -> f64 {
    iter.fold(0.0_f64, |acc, _| acc + 1.0)
}

fn eval_range_list(
    start: Option<&Value>,
    end: &Value,
    step: Option<&Value>,
) -> Result<Value, Wrong> {
    let Value::Number(end_q) = end else {
        return Err(Wrong::new(
            "`range` end must be a number",
            combinator_hint("range"),
        ));
    };
    let start_q = match start {
        Some(Value::Number(q)) => q.clone(),
        Some(other) => {
            return Err(Wrong::new(
                format!("`range` start must be a number, got {}", other.what()),
                combinator_hint("range"),
            ));
        }
        None => Quantity {
            base: 0.0,
            dims: end_q.dims,
            unit: end_q.unit.clone(),
            fit: None,
            worked: false,
        },
    };
    if !alike(start_q.dims, end_q.dims) && !is_poly_zero(&start_q) && !is_poly_zero(end_q) {
        return Err(Wrong::new(
            "`range` start and end have different units",
            "give start and end the same kind of unit",
        ));
    }
    let ref_q = if is_poly_zero(&start_q) {
        end_q
    } else {
        &start_q
    };
    let unit_name = ref_q.unit.clone();
    let dims = ref_q.dims;
    let factor = unit_name
        .as_deref()
        .and_then(arc_syntax::unit)
        .map_or(1.0, |u| u.factor);
    let step_q = match step {
        Some(Value::Number(q)) => {
            if !alike(q.dims, dims) && !is_poly_zero(q) {
                return Err(Wrong::new(
                    "`range` step has a different unit than start/end",
                    "give step the same kind of unit",
                ));
            }
            q.base
        }
        Some(other) => {
            return Err(Wrong::new(
                format!("`range` step must be a number, got {}", other.what()),
                combinator_hint("range"),
            ));
        }
        None => factor,
    };
    if !start_q.base.is_finite()
        || !end_q.base.is_finite()
        || !step_q.is_finite()
        || step_q.abs() < 1e-12
    {
        return Err(Wrong::new(
            "`range` requires finite bounds and a non-zero step",
            combinator_hint("range"),
        ));
    }
    let mut out = Vec::new();
    let mut cur = start_q.base;
    let slack = 1e-9 * step_q.abs().max(end_q.base.abs()).max(1.0);
    while (step_q > 0.0 && cur < end_q.base - slack) || (step_q < 0.0 && cur > end_q.base + slack) {
        if out.len() >= MAX_COMP_ITEMS {
            return Err(Wrong::new(
                format!("`range` exceeds safety cap of {MAX_COMP_ITEMS} items"),
                "use a smaller range or larger step",
            ));
        }
        out.push(Value::Number(Quantity {
            base: cur,
            dims,
            unit: unit_name.clone(),
            fit: None,
            worked: false,
        }));
        cur += step_q;
    }
    Ok(Value::List(out))
}

enum Mapper {
    Builtin(String),
    Expr(Expr),
}

fn resolve_mapper<R: Reach>(
    reach: &R,
    env: &Env,
    name: &str,
    fn_expr: &Expr,
) -> Result<Mapper, R::Stop> {
    if let ExprKind::Path(path) = &fn_expr.kind
        && let [only] = path.names.as_slice()
        && is_unary_builtin(&only.text)
    {
        return Ok(Mapper::Builtin(only.text.clone()));
    }
    let val = run_val(reach, env, fn_expr)?;
    let Value::Text(spec) = val else {
        return Err(reach.wrong(
            fn_expr.span,
            Wrong::new(
                format!("`{name}` needs a function name or expression text"),
                combinator_hint(name),
            ),
        ));
    };
    let trimmed = spec.trim();
    if is_unary_builtin(trimmed) {
        return Ok(Mapper::Builtin(trimmed.to_owned()));
    }
    let src = Source::new(name, trimmed);
    let (parsed, reports) = expression(&src);
    if let Some(expr) = parsed
        && reports.is_empty()
    {
        return Ok(Mapper::Expr(expr));
    }
    let msg = reports.first().map_or_else(
        || format!("invalid `{name}` expression `{trimmed}`"),
        |r| r.message.clone(),
    );
    Err(reach.wrong(fn_expr.span, Wrong::new(msg, combinator_hint(name))))
}

fn is_unary_builtin(name: &str) -> bool {
    matches!(
        name,
        "abs"
            | "sqrt"
            | "sin"
            | "cos"
            | "tan"
            | "asin"
            | "acos"
            | "atan"
            | "count"
            | "sum"
            | "min"
            | "max"
            | "len"
            | "reverse"
            | "neg"
            | "mirror_x"
            | "mirror_y"
            | "hex"
            | "thread"
    )
}

fn apply_mapper<R: Reach>(
    reach: &R,
    env: &Env,
    mapper: &Mapper,
    item: Value,
    span: Span,
) -> Result<Value, R::Stop> {
    match mapper {
        Mapper::Builtin(fn_name) => {
            let res = match fn_name.as_str() {
                "neg" => negate_coord(&item),
                "len" | "reverse" | "mirror_x" | "mirror_y" => {
                    run_value_combinator(fn_name, &[item])
                }
                "sum" => run_value_combinator("sum", &[item]),
                other => call(other, &[item]),
            };
            res.map_err(|wrong| reach.wrong(span, wrong))
        }
        Mapper::Expr(expr) => {
            let mut sub_env = env.with_local("x", Outcome::Val(item));
            let val = run_val(reach, &sub_env, expr);
            sub_env.locals.pop();
            val
        }
    }
}

fn eval_map<R: Reach>(
    reach: &R,
    env: &Env,
    list_expr: &Expr,
    fn_expr: &Expr,
    span: Span,
) -> Result<Outcome, R::Stop> {
    let Value::List(items) = run_val(reach, env, list_expr)? else {
        return Err(reach.wrong(
            list_expr.span,
            Wrong::new("`map` needs a list first", combinator_hint("map")),
        ));
    };
    let mapper = resolve_mapper(reach, env, "map", fn_expr)?;
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        out.push(apply_mapper(reach, env, &mapper, item, span)?);
    }
    Ok(Outcome::Val(Value::List(out)))
}

fn eval_filter<R: Reach>(
    reach: &R,
    env: &Env,
    list_expr: &Expr,
    pred_expr: &Expr,
    span: Span,
) -> Result<Outcome, R::Stop> {
    let Value::List(items) = run_val(reach, env, list_expr)? else {
        return Err(reach.wrong(
            list_expr.span,
            Wrong::new("`filter` needs a list first", combinator_hint("filter")),
        ));
    };
    if let ExprKind::Path(path) = &pred_expr.kind
        && let [only] = path.names.as_slice()
        && is_unary_builtin(&only.text)
    {
        let mapper = Mapper::Builtin(only.text.clone());
        return filter_with_mapper(reach, env, items, &mapper, span);
    }
    let pred_val = run_val(reach, env, pred_expr)?;
    match pred_val {
        Value::List(flags) => {
            if flags.len() != items.len() {
                return Err(reach.wrong(
                    pred_expr.span,
                    Wrong::new(
                        format!(
                            "`filter` mask length {} does not match list length {}",
                            flags.len(),
                            items.len()
                        ),
                        "give one true/false flag per list item",
                    ),
                ));
            }
            let mut out = Vec::new();
            for (item, flag) in items.into_iter().zip(flags) {
                match flag {
                    Value::Flag(true) => out.push(item),
                    Value::Flag(false) => {}
                    other => {
                        return Err(reach.wrong(
                            pred_expr.span,
                            Wrong::new(
                                format!("`filter` mask must hold true/false, got {}", other.what()),
                                combinator_hint("filter"),
                            ),
                        ));
                    }
                }
            }
            Ok(Outcome::Val(Value::List(out)))
        }
        Value::Text(spec) => {
            let trimmed = spec.trim();
            let src = Source::new("filter", trimmed);
            let (parsed, reports) = expression(&src);
            let Some(expr) = parsed.filter(|_| reports.is_empty()) else {
                let msg = reports.first().map_or_else(
                    || format!("invalid `filter` expression `{trimmed}`"),
                    |r| r.message.clone(),
                );
                return Err(reach.wrong(pred_expr.span, Wrong::new(msg, combinator_hint("filter"))));
            };
            let mapper = Mapper::Expr(expr);
            filter_with_mapper(reach, env, items, &mapper, span)
        }
        _ => Err(reach.wrong(
            pred_expr.span,
            Wrong::new(
                "`filter` needs a boolean mask or predicate expression text",
                combinator_hint("filter"),
            ),
        )),
    }
}

fn filter_with_mapper<R: Reach>(
    reach: &R,
    env: &Env,
    items: Vec<Value>,
    mapper: &Mapper,
    span: Span,
) -> Result<Outcome, R::Stop> {
    let mut out = Vec::new();
    for item in items {
        let keep = apply_mapper(reach, env, mapper, item.clone(), span)?;
        match keep {
            Value::Flag(true) => out.push(item),
            Value::Flag(false) => {}
            other => {
                return Err(reach.wrong(
                    span,
                    Wrong::new(
                        format!(
                            "`filter` predicate must return true or false, got {}",
                            other.what()
                        ),
                        combinator_hint("filter"),
                    ),
                ));
            }
        }
    }
    Ok(Outcome::Val(Value::List(out)))
}

fn eval_flat_map<R: Reach>(
    reach: &R,
    env: &Env,
    list_expr: &Expr,
    fn_expr: &Expr,
    span: Span,
) -> Result<Outcome, R::Stop> {
    let Value::List(items) = run_val(reach, env, list_expr)? else {
        return Err(reach.wrong(
            list_expr.span,
            Wrong::new("`flat_map` needs a list first", combinator_hint("flat_map")),
        ));
    };
    let mapper = resolve_mapper(reach, env, "flat_map", fn_expr)?;
    let mut out = Vec::new();
    for item in items {
        let mapped = apply_mapper(reach, env, &mapper, item, span)?;
        match mapped {
            Value::List(sub) => {
                if out.len() + sub.len() > MAX_COMP_ITEMS {
                    return Err(reach.wrong(
                        span,
                        Wrong::new(
                            format!("`flat_map` exceeds safety cap of {MAX_COMP_ITEMS} items"),
                            "use a smaller input list",
                        ),
                    ));
                }
                out.extend(sub);
            }
            other => {
                if out.len() >= MAX_COMP_ITEMS {
                    return Err(reach.wrong(
                        span,
                        Wrong::new(
                            format!("`flat_map` exceeds safety cap of {MAX_COMP_ITEMS} items"),
                            "use a smaller input list",
                        ),
                    ));
                }
                out.push(other);
            }
        }
    }
    Ok(Outcome::Val(Value::List(out)))
}

#[cfg(test)]
#[path = "combinators.test.rs"]
mod tests;
