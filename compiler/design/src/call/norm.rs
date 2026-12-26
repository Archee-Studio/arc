use crate::value::{Quantity, Value, Wrong, alike, is_poly_zero};

struct Entry {
    value: f64,
    weight: f64,
    rate: Option<f64>,
}

fn require_field<'a>(row: &'a Value, index: usize, column: &str) -> Result<&'a Quantity, Wrong> {
    let field = row.field(column).ok_or_else(|| {
        Wrong::new(
            format!("item {} of list has no `{column}`", index + 1),
            format!("add `{column} = ...` to every row"),
        )
    })?;
    field.number().ok_or_else(|| {
        Wrong::new(
            format!(
                "item {} field `{column}` needs a number, got {}",
                index + 1,
                field.what()
            ),
            format!("give `{column}` a numeric value with its unit"),
        )
    })
}

fn match_unit(
    slot: &mut Option<Quantity>,
    candidate: &Quantity,
    column: &str,
) -> Result<(), Wrong> {
    if is_poly_zero(candidate) {
        if slot.is_none() {
            *slot = Some(candidate.clone());
        }
        return Ok(());
    }
    match slot {
        Some(existing) if is_poly_zero(existing) => {
            *slot = Some(candidate.clone());
            Ok(())
        }
        Some(existing) if alike(existing.dims, candidate.dims) => Ok(()),
        Some(_) => Err(Wrong::new(
            format!("column `{column}` mixes different kinds of units"),
            format!("give every `{column}` the same kind of unit"),
        )),
        None => {
            *slot = Some(candidate.clone());
            Ok(())
        }
    }
}

fn scaled(template: Option<Quantity>, base: f64) -> Value {
    let out = template.map_or_else(
        || Quantity::plain(base),
        |q| Quantity {
            base,
            fit: None,
            worked: true,
            ..q
        },
    );
    Value::Number(out)
}

fn empty_result() -> Value {
    Value::Record(vec![
        ("highest".to_owned(), Value::Number(Quantity::plain(0.0))),
        ("time".to_owned(), Value::Number(Quantity::plain(0.0))),
        ("speed".to_owned(), Value::Number(Quantity::plain(0.0))),
        ("share".to_owned(), Value::Number(Quantity::plain(0.0))),
        ("load".to_owned(), Value::Number(Quantity::plain(0.0))),
        ("peak".to_owned(), Value::Number(Quantity::plain(0.0))),
        ("steady".to_owned(), Value::Flag(true)),
        ("missing_speed".to_owned(), Value::Flag(false)),
    ])
}

pub(super) fn weighted_norm(args: &[Value]) -> Result<Value, Wrong> {
    let [
        Value::List(rows),
        Value::Text(value_col),
        Value::Text(weight_col),
        Value::Text(rate_col),
        Value::Number(power_q),
    ] = args
    else {
        return Err(Wrong::new(
            "`weighted_norm` needs (rows, value_col, weight_col, rate_col, power)",
            "write weighted_norm(rows, \"load\", \"time\", \"speed\", 3)",
        ));
    };
    if power_q.dims != [0; 5] || !power_q.base.is_finite() || power_q.base <= 0.0 {
        return Err(Wrong::new(
            "`weighted_norm` needs a positive plain exponent",
            "pass a positive unitless number such as 3",
        ));
    }
    if rows.is_empty() {
        return Ok(empty_result());
    }
    let power = power_q.base;
    let mut entries = Vec::with_capacity(rows.len());
    let mut val_tpl = None;
    let mut wt_tpl = None;
    let mut rate_tpl = None;
    let mut highest = 0.0_f64;
    let mut total_weight = 0.0_f64;
    let mut steady = true;

    for (idx, row) in rows.iter().enumerate() {
        let val = require_field(row, idx, value_col)?;
        let wt = require_field(row, idx, weight_col)?;
        if wt.base < 0.0 || !wt.base.is_finite() {
            return Err(Wrong::new(
                format!("item {} field `{weight_col}` must not be negative", idx + 1),
                format!("give every `{weight_col}` a value >= 0"),
            ));
        }
        match_unit(&mut val_tpl, val, value_col)?;
        match_unit(&mut wt_tpl, wt, weight_col)?;
        let rate = match row.field(rate_col) {
            None => None,
            Some(field) => {
                let q = field.number().ok_or_else(|| {
                    Wrong::new(
                        format!(
                            "item {} field `{rate_col}` needs a number, got {}",
                            idx + 1,
                            field.what()
                        ),
                        format!("give `{rate_col}` a numeric value with its unit"),
                    )
                })?;
                if q.base < 0.0 {
                    None
                } else {
                    match_unit(&mut rate_tpl, q, rate_col)?;
                    steady = false;
                    Some(q.base)
                }
            }
        };
        highest = highest.max(val.base.abs());
        total_weight += wt.base;
        entries.push(Entry {
            value: val.base,
            weight: wt.base,
            rate,
        });
    }

    let denom = if highest > 0.0 { highest } else { 1.0 };
    let mut missing_speed = false;
    let mut turns = 0.0_f64;
    let mut acc = 0.0_f64;
    for entry in &entries {
        if !steady && entry.value.abs() > 0.0 && entry.rate.is_none() {
            missing_speed = true;
        }
        let r = if steady {
            1.0
        } else {
            entry.rate.unwrap_or(0.0)
        };
        let step_turns = r * entry.weight;
        turns += step_turns;
        acc += step_turns * (entry.value.abs() / denom).powf(power);
    }
    let share = if turns > 0.0 { acc / turns } else { 0.0 };
    let eq = highest * share.powf(1.0 / power);
    let peak = if eq > 0.0 { highest / eq } else { 0.0 };
    let avg_rate = if steady || total_weight <= 0.0 {
        0.0
    } else {
        turns / total_weight
    };
    let speed = if steady {
        Value::Number(Quantity::plain(0.0))
    } else {
        scaled(rate_tpl, avg_rate)
    };
    Ok(Value::Record(vec![
        ("highest".to_owned(), scaled(val_tpl.clone(), highest)),
        ("time".to_owned(), scaled(wt_tpl, total_weight)),
        ("speed".to_owned(), speed),
        ("share".to_owned(), Value::Number(Quantity::plain(share))),
        ("load".to_owned(), scaled(val_tpl, eq)),
        ("peak".to_owned(), Value::Number(Quantity::plain(peak))),
        ("steady".to_owned(), Value::Flag(steady)),
        ("missing_speed".to_owned(), Value::Flag(missing_speed)),
    ]))
}

#[cfg(test)]
#[path = "norm.test.rs"]
mod tests;
