use arc_kernel::units::{Quantity, parse_unit};

use crate::syntax::{StringSegment, parse_expr_str, parse_interpolated_segments};

use crate::eval::env::Scope;
use crate::eval::error::EvalError;
use crate::eval::engine::expr::Evaluator;
use crate::eval::ops::value_to_scalar;
use crate::eval::value::Value;

const DIGITS: i32 = 6;

fn number(value: f64) -> String {
    if !value.is_finite() {
        return value.to_string();
    }
    if value.abs() < 1e-12 {
        return "0".to_owned();
    }
    let mut whole = 1_i32;
    let mut size = value.abs();
    while size >= 10.0 {
        size /= 10.0;
        whole = whole.saturating_add(1);
    }
    while size < 1.0 {
        size *= 10.0;
        whole = whole.saturating_sub(1);
    }
    let places = usize::try_from(DIGITS.saturating_sub(whole).max(0)).unwrap_or(0);
    let text = format!("{value:.places$}");
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    }
}

const UNITS: [&str; 15] = [
    "mm", "deg", "kg", "s", "K", "N", "Nm", "MPa", "kW", "rpm", "m/s", "mm^2", "mm^3", "V", "A",
];

pub(crate) fn plain(value: &Value) -> Option<String> {
    match value.clone().bare() {
        Value::Qty(size) if !size.dims.is_dimensionless() => {
            let mut units = UNITS.iter().filter_map(|name| Some((name, parse_unit(name).ok()?)));
            let unit = units.find(|(_, unit)| unit.dims == size.dims);
            let (name, one) = unit.and_then(|(name, unit)| Some((name, Quantity::from_unit(1.0, &unit).ok()?)))?;
            Some(format!("{} {name}", number(size.base / one.base)))
        }
        Value::Text(text) => Some(format!("\"{text}\"")),
        Value::Variant(name) => Some(format!(".{name}")),
        value @ Value::Interval(_) => value.as_qty().ok().and_then(|size| plain(&Value::Qty(size))),
        other => written(other).ok(),
    }
}

fn written(value: Value) -> Result<String, EvalError> {
    match value.bare() {
        Value::Text(text) | Value::Variant(text) => Ok(text),
        Value::Bool(flag) => Ok(flag.to_string()),
        Value::Int(whole) => Ok(whole.to_string()),
        Value::Qty(size) if !size.dims.is_dimensionless() => Err(EvalError::Unwritable {
            what: "size with a unit",
        }),
        value @ (Value::Qty(_) | Value::Rational { .. }) => Ok(number(value_to_scalar(&value)?)),
        other => Err(EvalError::Unwritable {
            what: other.kind_name(),
        }),
    }
}

impl Evaluator {
    pub(crate) fn eval_text(
        &mut self,
        scope: &mut Scope,
        content: &str,
    ) -> Result<Value, EvalError> {
        if !content.contains('$') {
            return Ok(Value::Text(content.to_owned()));
        }
        let hint = scope.next_child_hint.take();
        let mut out = String::new();
        for piece in parse_interpolated_segments(content) {
            match piece {
                StringSegment::Literal(words) => out.push_str(&words),
                StringSegment::Var(name) => {
                    out.push_str(&written(self.resolve_name(scope, &name)?)?)
                }
                StringSegment::Expr(source) => {
                    let (read, wrong) = parse_expr_str(&source);
                    if let Some(err) = wrong.first() {
                        return Err(EvalError::Parse {
                            message: format!("`{source}` in a text: {}", err.message),
                        });
                    }
                    out.push_str(&written(self.eval_expr(scope, &read)?)?);
                }
            }
        }
        scope.next_child_hint = hint;
        Ok(Value::Text(out))
    }

    pub(crate) fn rule_text(&mut self, scope: &mut Scope, content: &str) -> Result<String, EvalError> {
        written(self.eval_text(scope, content)?)
    }
}

#[cfg(test)]
mod tests {
    use super::number;

    #[test]
    fn number_handles_non_finite_values_without_looping() {
        assert_eq!(number(f64::INFINITY), "inf");
        assert_eq!(number(f64::NEG_INFINITY), "-inf");
        assert_eq!(number(f64::NAN), "NaN");
        assert_eq!(number(0.0), "0");
        assert_eq!(number(12.5), "12.5");
    }
}
