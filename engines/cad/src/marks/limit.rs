use arc_design::{Quantity, Value};

use super::measure::plain;
use crate::paper::STACK;

pub fn given(value: &Value, size: f64) -> Option<(f64, f64)> {
    let class = |text| crate::limit::limits(size, text);
    match value.text() {
        Some(text) => class(text).map(|(upper, lower)| (upper / 1e3, lower / 1e3)),
        None => ends(value),
    }
}

fn ends(value: &Value) -> Option<(f64, f64)> {
    Some(match value {
        Value::Number(one) => (one.base.abs(), -one.base.abs()),
        Value::List(two) => match two.as_slice() {
            [upper, lower] => {
                let (a, b) = (upper.number()?.base, lower.number()?.base);
                (a.max(b), a.min(b))
            }
            _ => return None,
        },
        _ => return None,
    })
}

pub(super) fn bound(value: &Value) -> Option<String> {
    let (upper, lower) = ends(value)?;
    let number = |value: f64| plain(&Quantity::length(value.abs()));
    let signed = |value: f64| match value {
        _ if value.abs() < 1e-9 => "0".to_owned(),
        _ if value < 0.0 => format!("-{}", number(value)),
        _ => format!("+{}", number(value)),
    };
    Some(if (upper + lower).abs() < 1e-9 {
        format!(" \u{b1}{}", number(upper))
    } else {
        format!(" {STACK}{}{STACK}{}{STACK}", signed(upper), signed(lower))
    })
}
