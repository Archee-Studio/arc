use arc_design::{Node, Quantity, Value};

use super::measure::plain;

const SAME: f64 = 1e-9;

#[derive(Debug, Default)]
pub(crate) struct Written(Vec<f64>);

impl Written {
    pub(crate) fn new(root: &Node) -> Self {
        let mut found = Vec::new();
        for fact in root.walk().flat_map(|node| &node.facts) {
            if fact.name == "cad" {
                if let Value::Record(fields) = &fact.value {
                    for (name, value) in fields {
                        if !matches!(name.as_str(), "margins" | "layers" | "style") {
                            gather(value, &mut found);
                        }
                    }
                }
            } else {
                gather(&fact.value, &mut found);
            }
        }
        let shifts = root.walk().flat_map(|node| &node.shifts);
        let typed = shifts.filter(|shift| !shift.size.worked);
        found.extend(typed.map(|shift| shift.size.base));
        found.sort_by(f64::total_cmp);
        found.dedup();
        Self(found)
    }

    pub(crate) fn typed(&self, value: f64) -> bool {
        let near = self.0.partition_point(|known| *known < value - SAME);
        let known = self.0.get(near);
        known.is_some_and(|known| (known - value).abs() < SAME)
    }

    pub(crate) fn number(&self, quantity: &Quantity) -> String {
        let value = quantity.base;
        let steps = if self.typed(value) { 1000.0 } else { 100.0 };
        let short = value.mul_add(steps, 1e-6).round() / steps;
        if short.abs() < SAME && value.abs() > SAME {
            return plain(quantity);
        }
        plain(&Quantity {
            base: short,
            ..quantity.clone()
        })
    }

    pub(crate) fn length(&self, value: f64) -> String {
        self.number(&Quantity::length(value))
    }

    pub(crate) fn angle(&self, degrees: f64) -> String {
        let (steps, digits) = if self.typed(degrees.to_radians()) {
            (1000.0, 3)
        } else {
            (100.0, 2)
        };
        let mag = degrees.abs();
        let rounded = mag.mul_add(steps, 1e-6).round() / steps;
        let text = if rounded < SAME && mag > SAME {
            format!("{mag:.6}")
        } else {
            format!("{rounded:.digits$}")
        };
        let trimmed = text.trim_end_matches('0').trim_end_matches('.');
        if trimmed.is_empty() || trimmed == "0" {
            return "0\u{b0}".to_owned();
        }
        let sign = if degrees < 0.0 { "-" } else { "" };
        format!("{sign}{trimmed}\u{b0}")
    }
}

fn gather(value: &Value, out: &mut Vec<f64>) {
    match value {
        Value::Number(number) if !number.worked => out.push(number.base),
        Value::List(items) => items.iter().for_each(|item| gather(item, out)),
        Value::Record(fields) => fields.iter().for_each(|(_, value)| gather(value, out)),
        _ => {}
    }
}

#[cfg(test)]
#[path = "say.test.rs"]
mod tests;
