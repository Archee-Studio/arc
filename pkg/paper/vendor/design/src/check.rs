use arc_syntax::{Expr, ExprKind, Op, Source};

use crate::value::Value;

fn text<'s>(source: &'s Source, expr: &Expr) -> &'s str {
    source
        .text
        .get(expr.span.start..expr.span.end)
        .unwrap_or("")
}

fn side(source: &Source, expr: &Expr, eval: &dyn Fn(&Expr) -> Option<Value>) -> String {
    let words = text(source, expr);
    if matches!(expr.kind, ExprKind::Number { .. } | ExprKind::Text(_)) {
        return words.to_owned();
    }
    eval(expr).map_or_else(|| words.to_owned(), |value| format!("{words} ({value})"))
}

#[must_use]
pub fn explain(source: &Source, expr: &Expr, eval: &dyn Fn(&Expr) -> Option<Value>) -> String {
    match &expr.kind {
        ExprKind::Binary(Op::And, a, b) => {
            let holds = eval(a).and_then(|value| value.flag()) == Some(true);
            explain(source, if holds { b } else { a }, eval)
        }
        ExprKind::Binary(op, a, b) if !matches!(op, Op::Or) => format!(
            "{} {} {}",
            side(source, a, eval),
            op.text(),
            side(source, b, eval)
        ),
        ExprKind::Approx {
            left,
            right,
            tol,
            relative,
        } => {
            let suffix = if *relative { "%" } else { "" };
            format!(
                "{} ~= {} within {}{suffix}",
                side(source, left, eval),
                side(source, right, eval),
                text(source, tol)
            )
        }
        ExprKind::In { value, target } => {
            format!("{} in {}", side(source, value, eval), text(source, target))
        }
        _ => side(source, expr, eval),
    }
}
