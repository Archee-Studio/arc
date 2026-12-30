use std::collections::BTreeSet;

use crate::emit::error::EmitError;
use crate::emit::format::{format_canonical_f64, normalize_zero};
use arc_sys::format::{Carries, File, Format, Made, Work, unmarked};
use crate::emit::types::{Compiled, SolvedParam, WatExpr, WatFunction};

fn sanitize_ident(raw: &str) -> Result<String, EmitError> {
    if raw.is_empty() {
        return Err(EmitError::EmptyWatName);
    }
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else {
            out.push('_');
        }
    }
    if out.chars().all(|c| c == '_') {
        return Err(EmitError::EmptyWatName);
    }
    Ok(out)
}

fn validate_expr(expr: &WatExpr, fn_name: &str, arity: usize) -> Result<(), EmitError> {
    match expr {
        WatExpr::Const(v) => {
            if !v.is_finite() {
                return Err(EmitError::NonFiniteWatValue(fn_name.to_owned()));
            }
            Ok(())
        }
        WatExpr::Param(idx) => {
            if *idx >= arity {
                return Err(EmitError::WatParamOutOfRange {
                    function: fn_name.to_owned(),
                    index: *idx,
                    arity,
                });
            }
            Ok(())
        }
        WatExpr::Neg(inner) | WatExpr::Sqrt(inner) => validate_expr(inner, fn_name, arity),
        WatExpr::Add(a, b)
        | WatExpr::Sub(a, b)
        | WatExpr::Mul(a, b)
        | WatExpr::Div(a, b)
        | WatExpr::Min(a, b)
        | WatExpr::Max(a, b) => {
            validate_expr(a, fn_name, arity)?;
            validate_expr(b, fn_name, arity)
        }
    }
}

fn write_expr(out: &mut String, expr: &WatExpr, indent: usize) {
    let pad = " ".repeat(indent);
    match expr {
        WatExpr::Const(v) => {
            out.push_str(&format!("{pad}(f64.const {})\n", format_canonical_f64(*v)));
        }
        WatExpr::Param(idx) => {
            out.push_str(&format!("{pad}(local.get $p{idx})\n"));
        }
        WatExpr::Neg(inner) => {
            out.push_str(&format!("{pad}(f64.neg\n"));
            write_expr(out, inner, indent + 2);
            out.push_str(&format!("{pad})\n"));
        }
        WatExpr::Sqrt(inner) => {
            out.push_str(&format!("{pad}(f64.sqrt\n"));
            write_expr(out, inner, indent + 2);
            out.push_str(&format!("{pad})\n"));
        }
        WatExpr::Add(a, b) => write_binary(out, "f64.add", a, b, indent),
        WatExpr::Sub(a, b) => write_binary(out, "f64.sub", a, b, indent),
        WatExpr::Mul(a, b) => write_binary(out, "f64.mul", a, b, indent),
        WatExpr::Div(a, b) => write_binary(out, "f64.div", a, b, indent),
        WatExpr::Min(a, b) => write_binary(out, "f64.min", a, b, indent),
        WatExpr::Max(a, b) => write_binary(out, "f64.max", a, b, indent),
    }
}

fn write_binary(out: &mut String, op: &str, lhs: &WatExpr, rhs: &WatExpr, indent: usize) {
    let pad = " ".repeat(indent);
    out.push_str(&format!("{pad}({op}\n"));
    write_expr(out, lhs, indent + 2);
    write_expr(out, rhs, indent + 2);
    out.push_str(&format!("{pad})\n"));
}

struct CanonicalParam {
    export_name: String,
    value: f64,
}

struct CanonicalFn<'a> {
    export_name: String,
    arity: usize,
    body: &'a WatExpr,
}

fn canonicalize_params(params: &[SolvedParam]) -> Result<Vec<CanonicalParam>, EmitError> {
    let mut seen_exports = BTreeSet::new();
    let mut out = Vec::with_capacity(params.len());
    for param in params {
        if !param.value.is_finite() {
            return Err(EmitError::NonFiniteWatValue(param.name.clone()));
        }
        let sanitized = sanitize_ident(&param.name)?;
        let export_name = format!("param.{sanitized}");
        if !seen_exports.insert(export_name.clone()) {
            return Err(EmitError::DuplicateWatName(export_name));
        }
        out.push(CanonicalParam {
            export_name,
            value: normalize_zero(param.value),
        });
    }
    out.sort_by(|a, b| a.export_name.cmp(&b.export_name));
    Ok(out)
}

fn canonicalize_functions<'a>(
    functions: &'a [WatFunction],
) -> Result<Vec<CanonicalFn<'a>>, EmitError> {
    let mut seen_exports = BTreeSet::new();
    let mut out = Vec::with_capacity(functions.len());
    for func in functions {
        let sanitized = sanitize_ident(&func.name)?;
        let export_name = format!("fn.{sanitized}");
        if !seen_exports.insert(export_name.clone()) {
            return Err(EmitError::DuplicateWatName(export_name));
        }
        let mut seen_params = BTreeSet::new();
        for p in &func.params {
            let p_id = sanitize_ident(p)?;
            if !seen_params.insert(p_id.clone()) {
                return Err(EmitError::DuplicateWatName(format!("{export_name}.{p_id}")));
            }
        }
        validate_expr(&func.body, &func.name, func.params.len())?;
        out.push(CanonicalFn {
            export_name,
            arity: func.params.len(),
            body: &func.body,
        });
    }
    out.sort_by(|a, b| a.export_name.cmp(&b.export_name));
    Ok(out)
}

pub(crate) fn render_wat(
    params: &[SolvedParam],
    functions: &[WatFunction],
) -> Result<String, EmitError> {
    let c_params = canonicalize_params(params)?;
    let c_fns = canonicalize_functions(functions)?;

    let mut out = String::with_capacity(512);
    out.push_str("(module\n");

    for (idx, param) in c_params.iter().enumerate() {
        out.push_str(&format!(
            "  (func $param_{idx} (export \"{}\") (result f64)\n",
            param.export_name
        ));
        out.push_str(&format!(
            "    (f64.const {})\n",
            format_canonical_f64(param.value)
        ));
        out.push_str("  )\n");
    }

    for (idx, func) in c_fns.iter().enumerate() {
        out.push_str(&format!(
            "  (func $fn_{idx} (export \"{}\")",
            func.export_name
        ));
        for p_idx in 0..func.arity {
            out.push_str(&format!(" (param $p{p_idx} f64)"));
        }
        out.push_str(" (result f64)\n");
        write_expr(&mut out, func.body, 4);
        out.push_str("  )\n");
    }

    out.push_str(")\n");
    Ok(out)
}

fn write(work: &Work<'_>) -> Result<Made, String> {
    let input = work.shelf.need::<Compiled>()?;
    let text = render_wat(&input.solved_params, &input.wat_functions);
    let text = text.map_err(|err| err.to_string())?;
    let mut made = Made::from(File::new("wasm/design.wat", text));
    if input.solved_params.is_empty() {
        let why = input.missing.as_deref().unwrap_or("the design has no solid part");
        made.notes.push(format!("the wat file holds no sizes: {why}"));
    }
    Ok(made)
}

pub(crate) const FORMAT: Format = Format {
    name: "wat",
    endings: &["wat"],
    settings: &[],
    carries: Carries::Table,
    without: "shapes and materials",
    known: unmarked,
    write: Some(write),
    read: None,
};
