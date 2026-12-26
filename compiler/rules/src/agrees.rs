use arc_design::{Design, Node, Quantity, Value, evaluate};
use arc_syntax::{Expr, ExprKind, Report, Source};
use serde::Serialize;

const ZERO_EPS: f64 = 1e-12;
const MARGIN_EPS: f64 = 1e-9;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Agreement {
    pub left_name: String,
    pub right_name: String,
    pub left_value: f64,
    pub right_value: f64,
    pub unit: String,
    pub abs_diff: f64,
    pub rel_diff_pct: f64,
    pub tol_pct: f64,
    pub pass: bool,
    pub detail: String,
}

fn rel_diff_pct(left: f64, right: f64) -> (f64, f64) {
    let abs_diff = (left - right).abs();
    let pct = if right.abs() > ZERO_EPS {
        (abs_diff / right.abs()) * 100.0
    } else if abs_diff <= ZERO_EPS {
        0.0
    } else {
        100.0
    };
    (abs_diff, pct)
}

pub fn agrees(
    left_name: &str,
    left: &Quantity,
    right_name: &str,
    right: &Quantity,
    tol_pct: f64,
) -> Result<Agreement, String> {
    if left.dims != right.dims {
        let (_, lu) = left.shown();
        let (_, ru) = right.shown();
        return Err(format!(
            "cannot compare `{left_name}` ({lu}) with `{right_name}` ({ru}): incompatible units"
        ));
    }
    if !left.base.is_finite() || !right.base.is_finite() {
        return Err(format!(
            "cannot compare `{left_name}` and `{right_name}`: non-finite value"
        ));
    }
    if !tol_pct.is_finite() || tol_pct < 0.0 {
        return Err(format!(
            "tolerance must be a non-negative finite percentage, got {tol_pct}"
        ));
    }
    let (left_text, unit) = left.shown();
    let right_in_left = Quantity {
        base: right.base,
        dims: right.dims,
        unit: left.unit.clone(),
        fit: None,
        worked: true,
    };
    let (right_text, _) = right_in_left.shown();
    let left_value: f64 = left_text.parse().unwrap_or(left.base);
    let right_value: f64 = right_text.parse().unwrap_or(right.base);
    let (abs_diff, pct) = rel_diff_pct(left.base, right.base);
    let pass = pct <= tol_pct + MARGIN_EPS;
    let suffix = if unit.is_empty() {
        String::new()
    } else {
        format!(" {unit}")
    };
    let detail = format!(
        "agrees({left_name}, {right_name}, {tol_pct:.2}%): {left_text}{suffix} vs {right_text}{suffix} (diff {pct:.2}% {} {tol_pct:.2}%)",
        if pass { "<=" } else { ">" }
    );
    Ok(Agreement {
        left_name: left_name.to_owned(),
        right_name: right_name.to_owned(),
        left_value,
        right_value,
        unit,
        abs_diff,
        rel_diff_pct: pct,
        tol_pct,
        pass,
        detail,
    })
}

fn node_quantity(node: &Node, name: &str) -> Option<Quantity> {
    node.facts
        .iter()
        .find(|fact| fact.name == name)
        .and_then(|fact| fact.value.number().cloned())
}

fn lookup_quantity(root: &Node, path: &str) -> Option<Quantity> {
    let parts: Vec<&str> = path.split('.').filter(|part| !part.is_empty()).collect();
    let (&last, head) = parts.split_last()?;
    let mut node = root;
    for (idx, seg) in head.iter().enumerate() {
        if idx == 0 && *seg == root.name {
            continue;
        }
        node = node.nodes.iter().find(|child| child.name == *seg)?;
    }
    node_quantity(node, last)
}

pub fn agrees_by_name(
    design: &Design,
    left_path: &str,
    right_path: &str,
    tol_pct: f64,
) -> Result<Agreement, String> {
    let left = lookup_quantity(&design.root, left_path)
        .ok_or_else(|| format!("quantity `{left_path}` not found in design"))?;
    let right = lookup_quantity(&design.root, right_path)
        .ok_or_else(|| format!("quantity `{right_path}` not found in design"))?;
    agrees(left_path, &left, right_path, &right, tol_pct)
}

fn expr_label(source: &Source, expr: &Expr) -> String {
    source
        .text
        .get(expr.span.start..expr.span.end)
        .map_or_else(|| "value".to_owned(), |s| s.trim().to_owned())
}

pub(crate) fn eval_call(
    expr: &Expr,
    source: &Source,
    names: &dyn Fn(&str) -> Option<Value>,
) -> Option<Result<Agreement, Report>> {
    let ExprKind::Call { name, args } = &expr.kind else {
        return None;
    };
    if name.text != "agrees" {
        return None;
    }
    let [left_expr, right_expr, tol_expr] = args.as_slice() else {
        return Some(Err(Report::new(
            source,
            expr.span,
            format!(
                "`agrees` expects 3 arguments (a, b, tol_pct), got {}",
                args.len()
            ),
            "write `agrees(a.value, b.value, 2)` for a 2% tolerance",
        )));
    };
    let left_val = match evaluate(left_expr, source, names) {
        Ok(value) => value,
        Err(report) => return Some(Err(report)),
    };
    let right_val = match evaluate(right_expr, source, names) {
        Ok(value) => value,
        Err(report) => return Some(Err(report)),
    };
    let tol_val = match evaluate(tol_expr, source, names) {
        Ok(value) => value,
        Err(report) => return Some(Err(report)),
    };
    let Some(left_qty) = left_val.number() else {
        return Some(Err(Report::new(
            source,
            left_expr.span,
            format!("`agrees` needs a number, got {}", left_val.what()),
            "pass two comparable numeric quantities",
        )));
    };
    let Some(right_qty) = right_val.number() else {
        return Some(Err(Report::new(
            source,
            right_expr.span,
            format!("`agrees` needs a number, got {}", right_val.what()),
            "pass two comparable numeric quantities",
        )));
    };
    let Some(tol_qty) = tol_val.number() else {
        return Some(Err(Report::new(
            source,
            tol_expr.span,
            format!("`agrees` tolerance needs a number, got {}", tol_val.what()),
            "pass a percentage number like `2` for 2%",
        )));
    };
    if tol_qty.dims != [0; 5] {
        return Some(Err(Report::new(
            source,
            tol_expr.span,
            "`agrees` tolerance must be a plain percentage number",
            "write `2` for 2%",
        )));
    }
    let left_name = expr_label(source, left_expr);
    let right_name = expr_label(source, right_expr);
    match agrees(&left_name, left_qty, &right_name, right_qty, tol_qty.base) {
        Ok(agreement) => Some(Ok(agreement)),
        Err(message) => Some(Err(Report::new(
            source,
            expr.span,
            message,
            "compare two quantities with the same unit and a non-negative tolerance",
        ))),
    }
}
