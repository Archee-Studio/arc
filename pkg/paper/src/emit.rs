use std::collections::BTreeMap;

use arc_eval::{EvaluatedJoin, EvaluatedPart, PLACE_OPTIONS, Value};
use arc_paper_design::Node;
use arc_syntax::JoinKind;
use arc_units::Quantity;

use crate::error::PaperError;
use crate::name::{quote, snake};

pub(crate) const FILE: &str = "model.arcl";

const SHAPES: [&str; 10] = [
    "cylinder", "tube", "cone", "block", "extrude", "revolve", "sweep", "fillet", "chamfer", "cut",
];
const CALLS: [&str; 1] = ["involute"];
const ROW: [&str; 3] = ["name", "sign", "value"];
const SIZED: [&str; 2] = ["d", "d_end"];
const STEP: i16 = 6;
const LENGTH: i32 = 3;
const MILLI: f64 = 1e-3;

type Kinds = BTreeMap<String, String>;
type Written = Result<String, PaperError>;

#[derive(Debug, Default)]
pub(crate) struct Text {
    pub(crate) body: String,
    pub(crate) kinds: Kinds,
}

fn is_record(part: &EvaluatedPart) -> bool {
    part.inputs.is_empty() && part.order.is_empty() && part.children.is_empty()
}

fn power(dim: i16) -> String {
    if dim % STEP == 0 {
        format!("{}", dim / STEP)
    } else {
        format!("({dim}/{STEP})")
    }
}

fn size(of: &Quantity) -> Written {
    let [length, mass, time, current, heat, amount, luminous, angle] = of.dims.0;
    if current != 0 || amount != 0 || luminous != 0 {
        return Err(PaperError::Design(format!(
            "cannot draw quantity with unsupported dimension {}",
            of.dims
        )));
    }
    let steps = f64::from(length) / f64::from(STEP);
    let factor = 10_f64.powf(f64::from(LENGTH) * steps);
    let inverse = if length % STEP == 0 {
        MILLI.powi(i32::from(length / STEP))
    } else {
        10_f64.powf(-f64::from(LENGTH) * steps)
    };
    let whole = of.base * factor;
    if !of.base.is_finite() || !whole.is_finite() {
        return Err(PaperError::Design(
            "cannot draw a non-finite quantity".to_owned(),
        ));
    }
    let short: f64 = format!("{whole:.6e}").parse().unwrap_or(whole);
    let exact: f64 = format!("{whole:.14e}").parse().unwrap_or(whole);
    let number = if whole == 0.0 || (length != 0 && whole.abs() < 1e-14) {
        0.0
    } else if length != 0 && (short - whole).abs() <= whole.abs() * 1e-14 {
        short
    } else if (exact * inverse).to_bits() == of.base.to_bits() {
        exact
    } else {
        whole
    };
    let names = [
        ("mm", length),
        ("kg", mass),
        ("s", time),
        ("K", heat),
        ("rad", angle),
    ];
    let mut out = format!("{number}");
    let mut held = names.iter().filter(|(_, dim)| *dim != 0);
    if names.iter().filter(|(_, dim)| *dim != 0).count() == 1
        && let Some((name, STEP)) = held.next()
    {
        return Ok(format!("{out} {name}"));
    }
    for (name, dim) in names.iter().filter(|(_, dim)| *dim != 0) {
        out.push_str(&format!(" * (1 {name})^{}", power(*dim)));
    }
    Ok(out)
}

fn listed(name: &str) -> &str {
    match name.strip_prefix(['B', 'T']) {
        Some(code) if code.bytes().all(|byte| byte.is_ascii_digit()) => code,
        _ => name,
    }
}

fn blank(value: &Value) -> bool {
    match value {
        Value::Qty(size) => size.base == 0.0,
        Value::Int(whole) => *whole == 0,
        Value::Text(text) => text.is_empty(),
        Value::List(items) => items.is_empty(),
        Value::PartInstance(part) => is_record(part) && part.fields.is_empty(),
        _ => false,
    }
}

fn joined(parts: impl Iterator<Item = Written>) -> Written {
    Ok(parts.collect::<Result<Vec<_>, _>>()?.join(", "))
}

impl Text {
    fn value(&mut self, value: &Value) -> Written {
        Ok(match value {
            Value::Qty(of) => size(of)?,
            Value::Fitted { size: of, hole, shaft } if shaft.is_empty() => {
                format!("{} @ {hole}", size(of)?)
            }
            Value::Fitted { size: of, hole, shaft } => format!("{} @ {hole}/{shaft}", size(of)?),
            Value::Int(whole) => whole.to_string(),
            Value::Rational { num, den } => format!("({num} / {den})"),
            Value::Text(text) => quote(text),
            Value::Variant(name) => quote(listed(name)),
            Value::Bool(flag) => flag.to_string(),
            Value::List(items) => format!("[{}]", joined(items.iter().map(|item| self.value(item)))?),
            Value::PartInstance(part) => self.instance(part)?,
            Value::Interval(_) | Value::Range { .. } => {
                return Err(PaperError::Design("a range cannot be drawn".to_owned()));
            }
        })
    }

    fn instance(&mut self, part: &EvaluatedPart) -> Written {
        let name = part.part_name.as_str();
        if CALLS.contains(&name) {
            let fields = part.inputs.iter().filter_map(|input| part.fields.get(input));
            return Ok(format!("{name}({})", joined(fields.map(|field| self.value(field)))?));
        }
        if name == "Row" {
            let fields = ROW.iter().filter_map(|key| part.fields.get(*key));
            return Ok(format!("[{}]", joined(fields.map(|field| self.value(field)))?));
        }
        let shape = SHAPES.contains(&name);
        if shape || is_record(part) {
            let given = part.fields.iter().filter(|(key, value)| {
                !shape || SIZED.contains(&key.as_str()) || !blank(value)
            });
            let fields = joined(given.map(|(key, value)| Ok(format!("{key} = {}", self.value(value)?))))?;
            let head = if shape { format!("{name} ") } else { String::new() };
            return Ok(format!("{head}{{ {fields} }}"));
        }
        let made = format!("{}_{}", snake(name), self.kinds.len());
        let _ = self.kinds.insert(made.clone(), snake(name));
        self.part(&made, part)?;
        Ok(format!("{made} {{ }}"))
    }

    fn part(&mut self, made: &str, part: &EvaluatedPart) -> Result<(), PaperError> {
        let mut lines = vec![format!("part {made} {{")];
        for name in part.inputs.iter().chain(&part.order) {
            let Some(value) = part.fields.get(name) else {
                continue;
            };
            let line = match value {
                Value::PartInstance(held) if held.part_name == "cut" => {
                    let Some(body) = held.fields.values().next() else {
                        continue;
                    };
                    format!("    cut {name} = {}", self.value(body)?)
                }
                Value::PartInstance(held) if part.inputs.contains(name) && !is_record(held) => {
                    continue;
                }
                other => format!("    {name} = {}", self.value(other)?),
            };
            lines.push(line);
        }
        for join in &part.joins {
            lines.push(self.join(join)?);
        }
        lines.push("}\n".to_owned());
        self.body.push_str(&lines.join("\n"));
        Ok(())
    }

    fn option(&mut self, key: &str, value: &Value) -> Written {
        let place = |item: &Value| match item {
            Value::Text(name) => name.clone(),
            other => other.kind_name().to_owned(),
        };
        Ok(match value {
            Value::List(items) if PLACE_OPTIONS.contains(&key) => {
                let names: Vec<String> = items.iter().map(place).collect();
                format!("{key} = [{}]", names.join(", "))
            }
            one if PLACE_OPTIONS.contains(&key) => format!("{key} = {}", place(one)),
            other => format!("{key} = {}", self.value(other)?),
        })
    }

    fn join(&mut self, join: &EvaluatedJoin) -> Written {
        let names = join.targets.join(", ");
        let hosts = join.hosts.join(", ");
        let head = match (join.kind, join.targets.len()) {
            (JoinKind::Chain, _) => names,
            (JoinKind::On, 0 | 1) => format!("{names} on {hosts}"),
            (JoinKind::On, _) => format!("[{names}] on {hosts}"),
            (JoinKind::In, 0 | 1) => format!("{names} in {hosts}"),
            (JoinKind::In, _) => format!("[{names}] in {hosts}"),
        };
        let given = join.options.iter();
        let with = joined(given.map(|(key, value)| self.option(key, value)))?;
        Ok(if with.is_empty() {
            format!("    join {head}")
        } else {
            format!("    join {head} {{ {with} }}")
        })
    }
}

pub(crate) fn emit(root: &EvaluatedPart) -> Result<Text, PaperError> {
    let mut out = Text {
        body: "arc 0.1.0\n".to_owned(),
        kinds: Kinds::new(),
    };
    out.part(&snake(&root.part_name), root)?;
    Ok(out)
}

pub(crate) fn rename(node: &mut Node, kinds: &Kinds) {
    if let Some(name) = kinds.get(&node.of) {
        node.of.clone_from(name);
    }
    for inner in &mut node.nodes {
        rename(inner, kinds);
    }
}

#[cfg(test)]
mod tests {
    use arc_units::{Dims, Quantity};

    use super::size;

    fn qty(base: f64, dims: Dims) -> Quantity {
        Quantity {
            base,
            dims,
            is_affine: false,
        }
    }

    #[test]
    fn tiny_non_length_quantities_are_not_zeroed() {
        let angle = size(&qty(1e-15, Dims::ANGLE));
        assert_eq!(angle.ok().as_deref(), Some("0.000000000000001 rad"));
        let mass = size(&qty(2e-15, Dims::MASS));
        assert_eq!(mass.ok().as_deref(), Some("0.000000000000002 kg"));
        let ratio = size(&qty(1e-15, Dims::DIMENSIONLESS));
        assert_eq!(ratio.ok().as_deref(), Some("0.000000000000001"));
    }

    #[test]
    fn negative_zero_and_tiny_length_noise_snap_to_zero() {
        assert_eq!(size(&qty(-0.0, Dims::ANGLE)).ok().as_deref(), Some("0 rad"));
        assert_eq!(size(&qty(1e-18, Dims::LENGTH)).ok().as_deref(), Some("0 mm"));
    }

    #[test]
    fn unsupported_si_dimensions_are_rejected() {
        assert!(size(&qty(1.0, Dims::CURRENT)).is_err());
        assert!(size(&qty(1.0, Dims::AMOUNT)).is_err());
        assert!(size(&qty(1.0, Dims::LUMINOUS)).is_err());
        assert!(size(&qty(1.0, Dims::VOLTAGE)).is_err());
    }

    #[test]
    fn non_finite_quantity_is_rejected() {
        assert!(size(&qty(f64::NAN, Dims::LENGTH)).is_err());
        assert!(size(&qty(f64::INFINITY, Dims::MASS)).is_err());
    }
}
