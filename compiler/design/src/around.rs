use std::f64::consts::TAU;

use crate::value::{Quantity, Value, Wrong};

const MOST: f64 = 360.0;

fn length(value: f64) -> Value {
    Value::Number(Quantity::length(value))
}

pub(crate) fn polar(radius: &Quantity, angle: &Quantity) -> Value {
    let (sin, cos) = angle.base.sin_cos();
    Value::List(vec![length(radius.base * cos), length(radius.base * sin)])
}

fn turned(item: &Value, angle: f64) -> Value {
    let (sin, cos) = angle.sin_cos();
    match item {
        Value::List(items) => {
            let mut sizes = items.iter().filter_map(Value::number).map(|q| q.base);
            let (Some(x), Some(y)) = (sizes.next(), sizes.next()) else {
                return item.clone();
            };
            let mut out = vec![
                length(x.mul_add(cos, -(y * sin))),
                length(x.mul_add(sin, y * cos)),
            ];
            out.extend(items.iter().skip(2).cloned());
            Value::List(out)
        }
        Value::Record(fields) => Value::Record(
            fields
                .iter()
                .map(|(name, value)| (name.clone(), turned(value, angle)))
                .collect(),
        ),
        _ => item.clone(),
    }
}

pub(crate) fn around(count: f64, items: &[Value]) -> Result<Value, Wrong> {
    if count.fract().abs() > 1e-9 || !(1.0..=MOST).contains(&count) {
        return Err(Wrong::new(
            "`around` needs a whole number of copies",
            "write around(6, [items])",
        ));
    }
    let mut out = Vec::new();
    let mut copy = 0.0;
    while copy < count {
        out.extend(items.iter().map(|item| turned(item, TAU * copy / count)));
        copy += 1.0;
    }
    Ok(Value::List(out))
}
