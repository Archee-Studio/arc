mod shell;

use std::collections::BTreeMap;

use self::shell::convert_shell_node;

use arc_compiler::eval::{EvaluatedJoin, EvaluatedPart, PLACE_OPTIONS, Value as EvalValue};
use arc_kernel::solid::Pose;

use super::model::{Fact, Join, Node, Seat};
use super::own;
use super::tooth::{Lean, involute};
use super::unit::DIM_STEP;
use super::value::{Quantity, Value};
use super::text::snake;
use crate::error::MachineError;

const SHAPES: [&str; 12] = [
    "cylinder", "tube", "cone", "block", "extrude", "revolve", "sweep", "loft", "shell", "fillet",
    "chamfer", "cut",
];
const PAPER: &str = "Paper";
const DRAWN: [&str; 3] = [PAPER, "View", "Mark"];
const CALLS: [&str; 1] = ["involute"];
const ROW: [&str; 3] = ["name", "sign", "value"];
const SIZED: [&str; 2] = ["d", "d_end"];
const STEP: i16 = DIM_STEP;
const LENGTH: i32 = 3;
const MILLI: f64 = 1e-3;
const ROLE: &str = "role";

pub(crate) type JoinsMap = BTreeMap<String, Vec<EvaluatedJoin>>;
pub(crate) type SolvedOverlay = BTreeMap<String, arc_kernel::units::Quantity>;

fn is_record(part: &EvaluatedPart) -> bool {
    part.inputs.is_empty() && part.order.is_empty() && part.children.is_empty()
}

fn int_to_f64(value: i64) -> f64 {
    i32::try_from(value).map_or_else(
        |_| value.to_string().parse::<f64>().unwrap_or(0.0),
        f64::from,
    )
}

fn u64_to_f64(value: u64) -> f64 {
    u32::try_from(value).map_or_else(
        |_| value.to_string().parse::<f64>().unwrap_or(0.0),
        f64::from,
    )
}

fn listed(name: &str) -> &str {
    match name.strip_prefix(['B', 'T']) {
        Some(code) if code.bytes().all(|byte| byte.is_ascii_digit()) => code,
        _ => name,
    }
}

fn blank(value: &EvalValue) -> bool {
    match value {
        EvalValue::Qty(size) => size.base == 0.0,
        EvalValue::Int(whole) => *whole == 0,
        EvalValue::Text(text) => text.is_empty(),
        EvalValue::List(items) => items.is_empty(),
        EvalValue::PartInstance(part) => is_record(part) && part.fields.is_empty(),
        _ => false,
    }
}

fn size_qty(of: &arc_kernel::units::Quantity) -> Result<Quantity, MachineError> {
    let [length, mass, time, current, heat, amount, luminous, angle] = of.dims.0;
    if current != 0 || amount != 0 || luminous != 0 {
        return Err(MachineError::Design(format!(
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
        return Err(MachineError::Design(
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
    let dims = [length, mass, time, heat, angle];
    let names = [
        ("mm", length),
        ("kg", mass),
        ("s", time),
        ("K", heat),
        ("rad", angle),
    ];
    let nonzero = names.iter().filter(|(_, dim)| *dim != 0).count();
    let unit = if nonzero == 1 {
        names
            .iter()
            .find(|(_, dim)| *dim != 0)
            .filter(|(_, dim)| *dim == STEP)
            .map(|(name, _)| (*name).to_owned())
    } else {
        None
    };
    Ok(Quantity {
        base: number,
        dims,
        unit,
        fit: None,
        worked: true,
    })
}

fn child_path(parent: &str, name: &str) -> String {
    if parent.is_empty() {
        name.to_owned()
    } else {
        format!("{parent}.{name}")
    }
}

fn overlay_qty<'a>(
    solved: Option<&'a SolvedOverlay>,
    path: &str,
    name: &str,
) -> Option<&'a arc_kernel::units::Quantity> {
    let map = solved?;
    map.get(&child_path(path, name)).or_else(|| map.get(name))
}

fn eval_involute(part: &EvaluatedPart, solved: Option<&SolvedOverlay>) -> Result<Value, MachineError> {
    let mut args = part
        .inputs
        .iter()
        .filter_map(|input| part.fields.get(input))
        .map(|val| convert_value(val, solved, &part.path));
    let first = args
        .next()
        .ok_or_else(|| MachineError::Design("`involute` needs a module argument".to_owned()))??;
    let Value::Number(module) = first else {
        return Err(MachineError::Design(
            "`involute` needs a module such as 2 mm".to_owned(),
        ));
    };
    let mut numbers = Vec::new();
    for item in args {
        let val = item?;
        let Some(qty) = val.number() else {
            return Err(MachineError::Design(
                "`involute` expects numeric arguments".to_owned(),
            ));
        };
        numbers.push(qty.base);
    }
    let mut iter = numbers.into_iter();
    let teeth = iter.next().unwrap_or(0.0);
    let shift = iter.next().unwrap_or(0.0);
    let helix = iter.next().unwrap_or(0.0);
    let cone = iter.next().unwrap_or(0.0);
    involute(
        &module,
        teeth,
        Lean {
            shift,
            helix,
            cone,
            ..Lean::default()
        },
    )
    .map_err(|wrong| MachineError::Design(format!("{}; {}", wrong.message, wrong.fix)))
}

fn convert_record_fields(
    part: &EvaluatedPart,
    filter_shape: bool,
    solved: Option<&SolvedOverlay>,
    path: &str,
) -> Result<Value, MachineError> {
    let mut fields = Vec::new();
    for (key, value) in &part.fields {
        if filter_shape && !SIZED.contains(&key.as_str()) && blank(value) {
            continue;
        }
        let converted = if let Some(found) = overlay_qty(solved, path, key) {
            Value::Number(size_qty(found)?)
        } else {
            convert_value(value, solved, path)?
        };
        fields.push((key.clone(), converted));
    }
    Ok(Value::Record(fields))
}

fn convert_value(
    value: &EvalValue,
    solved: Option<&SolvedOverlay>,
    path: &str,
) -> Result<Value, MachineError> {
    Ok(match value {
        EvalValue::Qty(of) => Value::Number(size_qty(of)?),
        EvalValue::Fitted { size, hole, shaft } => {
            let mut qty = size_qty(size)?;
            qty.fit = Some(if shaft.is_empty() {
                hole.clone()
            } else {
                format!("{hole}/{shaft}")
            });
            Value::Number(qty)
        }
        EvalValue::Int(whole) => Value::Number(Quantity::plain(int_to_f64(*whole))),
        EvalValue::Rational { num, den } => {
            Value::Number(Quantity::plain(int_to_f64(*num) / u64_to_f64(*den)))
        }
        EvalValue::Text(text) => Value::Text(text.clone()),
        EvalValue::Variant(name) => Value::Text(listed(name).to_owned()),
        EvalValue::Bool(flag) => Value::Flag(*flag),
        EvalValue::List(items) => {
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                out.push(convert_value(item, solved, path)?);
            }
            Value::List(out)
        }
        EvalValue::PartInstance(part) => {
            if DRAWN.contains(&part.part_name.as_str()) && !is_record(part) {
                return Err(MachineError::Design(format!(
                    "{path} writes `{0}(…)`; write `{0} {{ … }}` with only the fields it gives",
                    part.part_name
                )));
            }
            let name = part.part_name.as_str();
            if CALLS.contains(&name) {
                eval_involute(part, solved)?
            } else if name == "Row" {
                let mut out = Vec::new();
                for key in ROW {
                    if let Some(field) = part.fields.get(key) {
                        out.push(convert_value(field, solved, path)?);
                    }
                }
                Value::List(out)
            } else {
                convert_record_fields(part, SHAPES.contains(&name), solved, path)?
            }
        }
        EvalValue::Interval(_) | EvalValue::Range { .. } => {
            return Err(MachineError::Design("a range cannot be drawn".to_owned()));
        }
    })
}

fn convert_shape_node(
    name: String,
    path: String,
    part: &EvaluatedPart,
    cut: bool,
    solved: Option<&SolvedOverlay>,
) -> Result<Node, MachineError> {
    let mut facts = Vec::new();
    let mut bands = Vec::new();
    for (key, value) in &part.fields {
        if !SIZED.contains(&key.as_str()) && blank(value) {
            continue;
        }
        let converted = if let Some(found) = overlay_qty(solved, &path, key) {
            Value::Number(size_qty(found)?)
        } else if let EvalValue::Interval(band) = value {
            let (middle, limits) = own::banded(key, band.lo(), band.hi()).ok_or_else(|| {
                MachineError::Design(format!("{path}.{key} is an angle, and only a length takes a tolerance"))
            })?;
            bands.push((key.clone(), limits));
            middle
        } else {
            convert_value(value, solved, &path)?
        };
        let mut fact = Fact::new(key.clone(), converted, true, false);
        fact.per = part.per.get(key).cloned();
        facts.push(fact);
    }
    own::tolerate(&mut facts, bands);
    own::read(&mut facts, true);
    let role = facts
        .iter()
        .find(|fact| fact.name == ROLE)
        .and_then(|fact| fact.value.text())
        .filter(|text| !text.is_empty())
        .map(str::to_owned);
    Ok(Node {
        name,
        path,
        of: part.part_name.clone(),
        solid: true,
        cut,
        fused: false,
        facts,
        poses: vec![Pose::default()],
        pieces: Vec::new(),
        piece_kinds: Vec::new(),
        piece_edge_kinds: Vec::new(),
        host: None,
        seat: Seat::default(),
        sunk: None,
        loose: false,
        shifts: Vec::new(),
        evens: Vec::new(),
        rounds: Vec::new(),
        rests: Vec::new(),
        role,
        topo_id: Some(part.topo_id),
        paper: None,
        gone: Vec::new(),
        per: part.per.get("").cloned(),
        joins: Vec::new(),
        nodes: Vec::new(),
    })
}

fn convert_part_node(
    name: String,
    path: String,
    part: &EvaluatedPart,
    cut: bool,
    solved: Option<&SolvedOverlay>,
    joins: &mut JoinsMap,
) -> Result<Node, MachineError> {
    if part.part_name == "shell" {
        return convert_shell_node(name, path, part, cut, solved, joins);
    }
    if SHAPES.contains(&part.part_name.as_str()) {
        return convert_shape_node(name, path, part, cut, solved);
    }
    let mut facts = Vec::new();
    let mut nodes = Vec::new();
    let mut paper = None;
    for field_name in part.inputs.iter().chain(&part.order) {
        let Some(value) = part.fields.get(field_name) else {
            continue;
        };
        let is_input = part.inputs.contains(field_name);
        if matches!(value, EvalValue::Interval(_)) {
            continue;
        }
        if let EvalValue::PartInstance(held) = value {
            let held_name = held.part_name.as_str();
            if held_name == PAPER {
                paper = Some(convert_value(value, solved, &path)?);
                continue;
            }
            if held_name == "cut" {
                let Some(body) = held.fields.values().next() else {
                    continue;
                };
                if let EvalValue::PartInstance(target) = body {
                    let sub_path = child_path(&path, field_name);
                    nodes.push(convert_part_node(
                        field_name.clone(),
                        sub_path,
                        target,
                        true,
                        solved,
                        joins,
                    )?);
                }
                continue;
            }
            let is_shape = SHAPES.contains(&held_name);
            if is_input && !is_shape && !is_record(held) {
                continue;
            }
            if is_shape || (!CALLS.contains(&held_name) && held_name != "Row" && !is_record(held)) {
                let sub_path = child_path(&path, field_name);
                let mut node = convert_part_node(
                    field_name.clone(),
                    sub_path,
                    held,
                    false,
                    solved,
                    joins,
                )?;
                node.fused = !node.solid && part.lets.contains(field_name);
                nodes.push(node);
                continue;
            }
        }
        let converted = if let Some(found) = overlay_qty(solved, &path, field_name) {
            let mut qty = size_qty(found)?;
            if let EvalValue::Fitted { hole, shaft, .. } = value {
                qty.fit = Some(if shaft.is_empty() {
                    hole.clone()
                } else {
                    format!("{hole}/{shaft}")
                });
            }
            Value::Number(qty)
        } else {
            convert_value(value, solved, &path)?
        };
        let mut fact = Fact::new(field_name.clone(), converted, is_input, false);
        fact.per = part.per.get(field_name).cloned();
        facts.push(fact);
    }
    own::read(&mut facts, false);
    if !part.joins.is_empty() {
        let _ = joins.insert(path.clone(), part.joins.clone());
    }
    let role = facts
        .iter()
        .find(|fact| fact.name == ROLE)
        .and_then(|fact| fact.value.text())
        .filter(|text| !text.is_empty())
        .map(str::to_owned);
    Ok(Node {
        name,
        path,
        of: snake(&part.part_name),
        solid: false,
        cut,
        fused: false,
        facts,
        poses: vec![Pose::default()],
        pieces: Vec::new(),
        piece_kinds: Vec::new(),
        piece_edge_kinds: Vec::new(),
        host: None,
        seat: Seat::default(),
        sunk: None,
        loose: false,
        shifts: Vec::new(),
        evens: Vec::new(),
        rounds: Vec::new(),
        rests: Vec::new(),
        role,
        topo_id: Some(part.topo_id),
        paper,
        gone: part.absent.clone(),
        per: part.per.get("").cloned(),
        joins: Vec::new(),
        nodes,
    })
}

pub(crate) fn convert(
    root: &EvaluatedPart,
    solved: Option<&SolvedOverlay>,
) -> Result<(Node, JoinsMap), MachineError> {
    let root_name = snake(&root.part_name);
    let mut joins = JoinsMap::new();
    let node = convert_part_node(root_name.clone(), root_name, root, false, solved, &mut joins)?;
    Ok((node, joins))
}

pub fn plain_part(part: &EvaluatedPart) -> Option<Value> {
    convert_record_fields(part, false, None, "").ok()
}

pub fn plain_value(value: &EvalValue) -> Option<Value> {
    convert_value(value, None, "").ok()
}

fn convert_place_value(value: &EvalValue) -> Value {
    match value {
        EvalValue::List(items) => Value::List(items.iter().map(convert_place_value).collect()),
        EvalValue::Text(name) => Value::Text(name.clone()),
        other => Value::Text(other.kind_name().to_owned()),
    }
}

pub(crate) fn convert_joins(
    joins: &JoinsMap,
) -> Result<BTreeMap<String, Vec<Join>>, MachineError> {
    let mut out = BTreeMap::new();
    for (path, items) in joins {
        let mut converted = Vec::with_capacity(items.len());
        for join in items {
            let mut options = BTreeMap::new();
            for (key, value) in &join.options {
                let named = matches!(value, EvalValue::Text(_) | EvalValue::List(_));
                let val = if named && PLACE_OPTIONS.contains(&key.as_str()) {
                    convert_place_value(value)
                } else {
                    convert_value(value, None, path)?
                };
                let _ = options.insert(key.clone(), val);
            }
            if join.kind != arc_compiler::syntax::JoinKind::Chain && join.targets.len() > 1 {
                for target in &join.targets {
                    converted.push(Join {
                        kind: join.kind,
                        targets: vec![target.clone()],
                        hosts: join.hosts.clone(),
                        options: options.clone(),
                    });
                }
            } else {
                converted.push(Join {
                    kind: join.kind,
                    targets: join.targets.clone(),
                    hosts: join.hosts.clone(),
                    options,
                });
            }
        }
        let _ = out.insert(path.clone(), converted);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use arc_kernel::units::{Dims, Quantity as UnitQty};

    use super::size_qty;
    use crate::error::MachineError;
    use crate::unit::{describe, unit};
    use crate::value::alike;

    fn check(cond: bool, msg: &'static str) -> Result<(), MachineError> {
        if cond {
            Ok(())
        } else {
            Err(MachineError::Design(msg.to_owned()))
        }
    }

    #[test]
    fn energy_and_torque_dimensions_do_not_invert() -> Result<(), MachineError> {
        let energy_in = UnitQty::new(10.0, Dims::ENERGY, false)
            .map_err(|err| MachineError::Design(err.to_string()))?;
        let torque_in = UnitQty::new(10.0, Dims::TORQUE, false)
            .map_err(|err| MachineError::Design(err.to_string()))?;
        let energy = size_qty(&energy_in)?;
        let torque = size_qty(&torque_in)?;
        check(
            energy.shown() == ("10".to_owned(), "J".to_owned()),
            "energy shown mismatch",
        )?;
        check(format!("{energy}") == "10 J", "energy format mismatch")?;
        check(
            torque.shown() == ("10".to_owned(), "Nm".to_owned()),
            "torque shown mismatch",
        )?;
        check(format!("{torque}") == "10 Nm", "torque format mismatch")?;
        check(!alike(energy.dims, torque.dims), "energy/torque collided")?;
        check(describe(energy.dims) == "energy", "energy describe")?;
        check(describe(torque.dims) == "torque", "torque describe")?;
        check(unit("J").map(|u| u.dims) == Some(energy.dims), "J dims")?;
        check(unit("Nm").map(|u| u.dims) == Some(torque.dims), "Nm dims")?;
        Ok(())
    }
}
