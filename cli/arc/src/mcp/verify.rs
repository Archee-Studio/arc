use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use arc_compiler::check::{resolve_files, resolve_type_expr};
use arc_compiler::eval::seat_lower::lower_and_solve_seats;
use arc_compiler::eval::{EvalConfig, EvaluatedPart, Evaluator, Scope, Value, eval_part};
use arc_compiler::syntax::{Expr, File, ItemKind, PartDecl, parse};
use arc_kernel::units::{Quantity, parse_unit};

use crate::mcp::analysis::{reject_unknown, resolve_input};
use crate::mcp::error::RpcError;
use crate::mcp::json::JsonVal;
use crate::mcp::protocol::ToolOutput;
use crate::mcp::sig_fmt::extract_unit_hint;

pub(crate) fn tool_arc_verify(
    root: &Path,
    args: &BTreeMap<String, JsonVal>,
) -> Result<ToolOutput, RpcError> {
    reject_unknown(args, &["source", "path", "params"])?;
    let (file_label, source) = resolve_input(root, args)?;
    let overrides = parse_params_map(args)?;
    let parsed = parse(&source);
    if let Some(first_err) = parsed.errors.first() {
        let (line, col) = first_err.span.line_col(&source);
        return verify_err_output(
            "",
            &format!("{file_label}:{line}:{col}"),
            "parse_error",
            first_err.message.clone(),
        );
    }
    let Some(root_part) = find_root_part(&parsed.file) else {
        return verify_err_output(
            "",
            &file_label,
            "no_part",
            "no part declaration found in source".to_owned(),
        );
    };
    let declared_names: BTreeSet<&str> =
        root_part.params.iter().map(|p| p.name.as_str()).collect();
    for key in overrides.keys() {
        if !declared_names.contains(key.as_str()) {
            return Err(RpcError::invalid_params(format!(
                "unknown parameter '{key}' on part '{}'",
                root_part.name
            )));
        }
    }

    let config = EvalConfig::default();
    let mut evaluator = Evaluator::new(&parsed.file, config);
    let mut scope = Scope::root(root_part.name.to_ascii_lowercase());
    let mut eval_args = Vec::with_capacity(root_part.params.len());
    for param in &root_part.params {
        let val = if let Some(raw_val) = overrides.get(&param.name) {
            override_to_value(&file_label, &parsed.file, param, raw_val)?
        } else if let Some(ref default_expr) = param.default {
            match evaluator.eval_expr(&mut scope, default_expr) {
                Ok(v) => v,
                Err(err) => {
                    return verify_err_output(
                        &root_part.name,
                        &format!("{}.{}", root_part.name, param.name),
                        "eval_error",
                        err.to_string(),
                    );
                }
            }
        } else {
            return verify_err_output(
                &root_part.name,
                &format!("{}.{}", root_part.name, param.name),
                "missing_param",
                format!("missing required parameter '{}'", param.name),
            );
        };
        scope.locals.insert(param.name.clone(), val.clone());
        eval_args.push(val);
    }

    let evaluated = match eval_part(&parsed.file, &root_part.name, &eval_args, &config) {
        Ok(part) => part,
        Err(err) => {
            return verify_err_output(
                &root_part.name,
                &root_part.name,
                "eval_error",
                err.to_string(),
            );
        }
    };
    let mut checked_count = 0usize;
    let mut problems = Vec::new();
    collect_problems(&evaluated, &mut checked_count, &mut problems);
    if has_seat_records(&evaluated) {
        match lower_and_solve_seats(&evaluated) {
            Ok(sol) => {
                checked_count = checked_count.saturating_add(sol.solved_offsets_m.len());
                for conflict in sol.conflicts {
                    checked_count = checked_count.saturating_add(1);
                    problems.push(JsonVal::obj_from([
                        ("at", JsonVal::Str(conflict.check_name)),
                        ("cause", JsonVal::from("seat")),
                        ("message", JsonVal::Str(conflict.message)),
                    ]));
                }
            }
            Err(err) => {
                checked_count = checked_count.saturating_add(1);
                problems.push(JsonVal::obj_from([
                    ("at", JsonVal::Str(root_part.name.clone())),
                    ("cause", JsonVal::from("seat")),
                    ("message", JsonVal::Str(err.to_string())),
                ]));
            }
        }
    }
    let pass = problems.is_empty();
    let body = JsonVal::obj_from([
        (
            "checked_count",
            JsonVal::Int(i64::try_from(checked_count).unwrap_or(i64::MAX)),
        ),
        ("part", JsonVal::Str(root_part.name)),
        ("pass", JsonVal::Bool(pass)),
        ("problems", JsonVal::Arr(problems)),
    ]);
    if pass {
        ToolOutput::ok(body)
    } else {
        ToolOutput::err(body)
    }
}

fn find_root_part(file: &File) -> Option<PartDecl> {
    let mut first_any: Option<&PartDecl> = None;
    for item in &file.items {
        if let ItemKind::Part(part) = &item.kind {
            if item.is_pub() {
                return Some(part.clone());
            }
            if first_any.is_none() {
                first_any = Some(part);
            }
        }
    }
    first_any.cloned()
}

fn parse_params_map(
    args: &BTreeMap<String, JsonVal>,
) -> Result<BTreeMap<String, JsonVal>, RpcError> {
    match args.get("params") {
        None | Some(JsonVal::Null) => Ok(BTreeMap::new()),
        Some(JsonVal::Obj(map)) => {
            for (k, v) in map {
                if v.as_f64().is_none() {
                    return Err(RpcError::invalid_params(format!(
                        "params.{k} must be a finite number"
                    )));
                }
            }
            Ok(map.clone())
        }
        Some(_) => Err(RpcError::invalid_params(
            "argument 'params' must be an object mapping names to numbers",
        )),
    }
}

fn is_int_default(expr: &Expr) -> bool {
    match expr {
        Expr::Int { .. } => true,
        Expr::Paren { inner, .. }
        | Expr::Origin { expr: inner, .. }
        | Expr::Unary { expr: inner, .. } => is_int_default(inner),
        _ => false,
    }
}

fn override_to_value(
    file_label: &str,
    file: &File,
    param: &arc_compiler::syntax::Param,
    raw_val: &JsonVal,
) -> Result<Value, RpcError> {
    let Some(num) = raw_val.as_f64() else {
        return Err(RpcError::invalid_params(format!(
            "params.{} must be a finite number",
            param.name
        )));
    };
    if let Some(ref default_expr) = param.default {
        if let Some(unit_str) = extract_unit_hint(default_expr) {
            let unit = parse_unit(&unit_str).map_err(|err| {
                RpcError::internal_error(format!(
                    "failed to parse default unit '{unit_str}' for param '{}': {err}",
                    param.name
                ))
            })?;
            let qty = Quantity::from_unit(num, &unit).map_err(|err| {
                RpcError::invalid_params(format!(
                    "invalid value for param '{}': {err}",
                    param.name
                ))
            })?;
            return Ok(Value::Qty(qty));
        }
        if is_int_default(default_expr)
            && let Some(i) = raw_val.as_i64()
        {
            return Ok(Value::Int(i));
        }
    } else if let Ok(table) = resolve_files(&[(file_label.to_owned(), file.clone())])
        && let Ok(ty) = resolve_type_expr(&param.ty, &table)
        && let Some(dims) = ty.dims()
    {
        let qty = Quantity::new(num, dims, false).map_err(|err| {
            RpcError::invalid_params(format!("invalid value for param '{}': {err}", param.name))
        })?;
        return Ok(Value::Qty(qty));
    }
    let qty = Quantity::dimensionless(num).map_err(|err| {
        RpcError::invalid_params(format!("invalid value for param '{}': {err}", param.name))
    })?;
    Ok(Value::Qty(qty))
}

fn collect_problems(part: &EvaluatedPart, checked: &mut usize, problems: &mut Vec<JsonVal>) {
    for inv in &part.invariants {
        *checked = checked.saturating_add(1);
        if !inv.passed {
            let msg = match (&inv.message, &inv.origin) {
                (Some(m), Some(o)) => format!("{m} ({o})"),
                (Some(m), None) => m.clone(),
                (None, Some(o)) => format!("fn violated ({o}) -> Bool"),
                (None, None) => "invariant violated".to_owned(),
            };
            problems.push(JsonVal::obj_from([
                ("at", JsonVal::Str(part.path.clone())),
                ("cause", JsonVal::from("invariant_failed")),
                ("message", JsonVal::Str(msg)),
            ]));
        }
    }
    for child in part.children.values() {
        collect_problems(child, checked, problems);
    }
}

fn has_seat_records(part: &EvaluatedPart) -> bool {
    if part.fields.contains_key("seat_spec") || part.fields.contains_key("seat") {
        return true;
    }
    for (key, val) in &part.fields {
        match val {
            Value::PartInstance(rec) if is_span_check_rec(rec) => return true,
            Value::List(items)
                if matches!(key.as_str(), "span_checks" | "spans")
                    && items
                        .iter()
                        .any(|item| matches!(item, Value::PartInstance(rec) if is_span_check_rec(rec))) =>
            {
                return true;
            }
            _ => {}
        }
    }
    part.children.values().any(has_seat_records)
}

fn is_span_check_rec(rec: &EvaluatedPart) -> bool {
    rec.part_name.eq_ignore_ascii_case("SpanCheck")
        || (rec.fields.contains_key("actual_span") || rec.fields.contains_key("actual_span_m"))
            && ((rec.fields.contains_key("member_a") && rec.fields.contains_key("member_b"))
                || (rec.fields.contains_key("member_a_host")
                    && rec.fields.contains_key("member_b_host")))
}

fn verify_err_output(
    part: &str,
    at: &str,
    cause: &str,
    message: String,
) -> Result<ToolOutput, RpcError> {
    let body = JsonVal::obj_from([
        ("checked_count", JsonVal::Int(0)),
        ("part", JsonVal::from(part)),
        ("pass", JsonVal::Bool(false)),
        (
            "problems",
            JsonVal::Arr(vec![JsonVal::obj_from([
                ("at", JsonVal::from(at)),
                ("cause", JsonVal::from(cause)),
                ("message", JsonVal::Str(message)),
            ])]),
        ),
    ]);
    ToolOutput::err(body)
}
