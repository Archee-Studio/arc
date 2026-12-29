use crate::lower::{Node, Quantity, Value};
use crate::lower::unit;

pub(crate) use crate::ink::figure::Figure;
use crate::project::view::whole::text;

const SAME: f64 = 0.01;
const ABOVE: f64 = 1.05;
const MONO: f64 = 1.000;
const STEP_MONO: f64 = 0.999;
const FLOOR: f64 = 1000.0;
const MOST: f64 = 1e6;
const ROMAN: [(usize, &str); 13] = [
    (1000, "M"),
    (900, "CM"),
    (500, "D"),
    (400, "CD"),
    (100, "C"),
    (90, "XC"),
    (50, "L"),
    (40, "XL"),
    (10, "X"),
    (9, "IX"),
    (5, "V"),
    (4, "IV"),
    (1, "I"),
];

pub(crate) fn roman(mut n: usize) -> String {
    let mut out = String::new();
    for (value, symbol) in ROMAN {
        while n >= value {
            out.push_str(symbol);
            n -= value;
        }
    }
    out
}

fn title_case(name: &str) -> String {
    let mut chars = name.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Spin {
    pub(crate) speed: f64,
    pub(crate) torque: f64,
}

impl Spin {
    #[must_use]
    pub(crate) fn power(&self) -> f64 {
        self.speed * self.torque
    }
}

fn dims(name: &str) -> Option<[i16; 5]> {
    unit(name).map(|unit| unit.dims)
}

fn quantity(value: Option<&Value>, name: &str) -> Option<f64> {
    let quantity = value?.number()?;
    (Some(quantity.dims) == dims(name)).then_some(quantity.base)
}

fn own(node: &Node) -> Option<(Spin, bool)> {
    let speed = quantity(node.fact("speed"), "rpm")?;
    let (torque, direct) = match quantity(node.fact("torque_in"), "Nm").filter(|&v| v > 0.0) {
        Some(value) => (value, true),
        None => (quantity(node.fact("torque"), "Nm")?, false),
    };
    (speed > 0.0 && torque > 0.0).then_some((Spin { speed, torque }, direct))
}

fn own_plain(node: &Node) -> Option<Spin> {
    let speed = quantity(node.fact("speed"), "rpm")?;
    let torque = quantity(node.fact("torque"), "Nm")?;
    (speed > 0.0 && torque > 0.0).then_some(Spin { speed, torque })
}

fn given(value: &Value) -> Option<Vec<Spin>> {
    let Value::List(rows) = value else {
        return None;
    };
    let read = |row: &Value| {
        Some(Spin {
            speed: quantity(row.field("speed"), "rpm")?,
            torque: quantity(row.field("torque"), "Nm")?,
        })
    };
    rows.iter().map(read).collect()
}

fn candidates(node: &Node) -> [Option<(Spin, bool)>; 2] {
    let Some(speed) = quantity(node.fact("speed"), "rpm").filter(|&v| v > 0.0) else {
        return [None, None];
    };
    let direct = quantity(node.fact("torque_in"), "Nm")
        .filter(|&v| v > 0.0)
        .map(|torque| (Spin { speed, torque }, true));
    let plain = quantity(node.fact("torque"), "Nm")
        .filter(|&v| v > 0.0)
        .map(|torque| (Spin { speed, torque }, false));
    [direct, plain]
}

struct Bin {
    speed: f64,
    candidates: Vec<(Spin, bool)>,
}

fn pick_candidate(
    candidates: &[(Spin, bool)],
    prev: Option<(f64, f64)>,
    bin_speed: f64,
    next_needed: f64,
) -> Option<Spin> {
    let (pool, minimize): (Vec<&(Spin, bool)>, bool) = match prev {
        Some((prev_speed, prev_power)) => {
            let factor = if prev_speed > bin_speed * (1.0 + SAME) {
                STEP_MONO
            } else {
                MONO
            };
            let limit = prev_power * factor;
            let under: Vec<&(Spin, bool)> = candidates
                .iter()
                .filter(|(spin, _)| spin.power() <= limit)
                .collect();
            if under.is_empty() {
                (candidates.iter().collect(), true)
            } else {
                (under, false)
            }
        }
        None => (candidates.iter().collect(), false),
    };
    let chosen = pool.into_iter().max_by(|a, b| {
        if minimize {
            b.0.power()
                .total_cmp(&a.0.power())
                .then_with(|| a.1.cmp(&b.1))
        } else {
            let a_cov = a.0.power() >= next_needed;
            let b_cov = b.0.power() >= next_needed;
            a_cov
                .cmp(&b_cov)
                .then_with(|| a.1.cmp(&b.1))
                .then_with(|| a.0.power().total_cmp(&b.0.power()))
        }
    })?;
    Some(chosen.0.clone())
}

fn asked_shafts(root: &Node) -> Option<&Value> {
    crate::layout::rules::wrap::sheet_hint(root, "shafts")
}

#[must_use]
pub(crate) fn shafts(root: &Node) -> Vec<Spin> {
    let asked = asked_shafts(root);
    let rows = asked.map(|asked| asked.field("rows").unwrap_or(asked));
    if let Some(rows) = rows.and_then(given) {
        return rows;
    }
    let most = root
        .walk()
        .filter_map(|node| quantity(node.fact("power"), "kW"))
        .fold(0.0, f64::max);
    let mut bins: Vec<Bin> = Vec::new();
    for (spin, direct) in root.walk().flat_map(candidates).flatten() {
        if most > 0.0 && spin.power() > ABOVE * most {
            continue;
        }
        let near = |bin: &&mut Bin| (bin.speed / spin.speed - 1.0).abs() < SAME;
        match bins.iter_mut().find(near) {
            Some(bin) => bin.candidates.push((spin, direct)),
            None => bins.push(Bin {
                speed: spin.speed,
                candidates: vec![(spin, direct)],
            }),
        }
    }
    bins.sort_by(|a, b| b.speed.total_cmp(&a.speed));
    let mut needed = vec![0.0_f64; bins.len()];
    let mut next_req = 0.0_f64;
    let mut next_speed: Option<f64> = None;
    for (bin, slot) in bins.iter().rev().zip(needed.iter_mut().rev()) {
        let min_p = bin
            .candidates
            .iter()
            .map(|(spin, _)| spin.power())
            .fold(f64::INFINITY, f64::min);
        let factor = if next_speed.is_some_and(|s| bin.speed > s * (1.0 + SAME)) {
            STEP_MONO
        } else {
            MONO
        };
        let req = min_p.max(next_req / factor);
        *slot = req;
        next_req = req;
        next_speed = Some(bin.speed);
    }
    let mut out = Vec::with_capacity(bins.len());
    let mut prev: Option<(f64, f64)> = None;
    for (i, bin) in bins.iter().enumerate() {
        let next_needed = bins.get(i + 1).map_or(0.0, |next_bin| {
            let factor = if bin.speed > next_bin.speed * (1.0 + SAME) {
                STEP_MONO
            } else {
                MONO
            };
            needed.get(i + 1).copied().unwrap_or(0.0) / factor
        });
        if let Some(spin) = pick_candidate(&bin.candidates, prev, bin.speed, next_needed) {
            prev = Some((bin.speed, spin.power()));
            out.push(spin);
        }
    }
    out
}

#[must_use]
pub(crate) fn drive(root: &Node) -> bool {
    shafts(root).len() >= 2
}

fn neat(value: f64) -> f64 {
    if value <= 0.0 {
        return value;
    }
    let mut step = 1.0;
    while value * step < FLOOR && step < MOST {
        step *= 10.0;
    }
    (value * step).round() / step
}

fn shown(base: f64, name: &str, figure: Figure) -> Value {
    let Some(found) = unit(name) else {
        return Value::Text(String::new());
    };
    let quantity = Quantity {
        base: neat(base / found.factor) * found.factor,
        dims: found.dims,
        unit: Some(name.to_owned()),
        fit: None,
        worked: true,
    };
    Value::Text(figure.value(&Value::Number(quantity)))
}

fn spin_of(value: &Value) -> Option<Spin> {
    let speed = quantity(value.field("speed"), "rpm")?;
    let torque = quantity(value.field("torque"), "Nm").or_else(|| {
        let power = quantity(value.field("power"), "kW")
            .or_else(|| quantity(value.field("rated"), "kW"))?;
        (speed > 0.0).then_some(power / speed)
    })?;
    (speed > 0.0 && torque > 0.0).then_some(Spin { speed, torque })
}

fn endpoint(
    root: &Node,
    asked: Option<&Value>,
    names: &[&'static str],
) -> Option<(&'static str, Spin)> {
    let pick_fact = |node: &Node| {
        names
            .iter()
            .find_map(|name| Some((*name, spin_of(node.fact(name)?)?)))
    };
    let mut nodes: Vec<&Node> = root.walk().collect();
    nodes.sort_by_key(|node| node.path.bytes().filter(|&b| b == b'.').count());
    if let Some((name, spin)) = asked
        .and_then(|v| names.iter().find_map(|n| Some((*n, spin_of(v.field(n)?)?))))
        .or_else(|| nodes.iter().find_map(|node| pick_fact(node)))
    {
        return Some((name, spin));
    }
    let is_output = names
        .iter()
        .any(|wanted| matches!(*wanted, "output" | "load" | "work" | "machine" | "driven"));
    names.iter().find_map(|name| {
        let child = nodes
            .iter()
            .find(|c| c.path != root.path && c.name == *name)?;
        let spin = if is_output {
            own_plain(child)
        } else {
            own(child).map(|(spin, _)| spin)
        }?;
        Some((*name, spin))
    })
}

fn same_speed(a: &Spin, b: &Spin) -> bool {
    (a.speed / b.speed - 1.0).abs() < SAME
}

pub(crate) fn columns(root: &Node) -> Vec<(String, Spin)> {
    let rows = shafts(root);
    let asked = asked_shafts(root);
    let motor = endpoint(root, asked, &["motor", "input", "prime", "engine"]);
    let load = endpoint(
        root,
        asked,
        &["output", "load", "work", "machine", "driven"],
    );
    let mut labels: Vec<Option<String>> = vec![None; rows.len()];
    let mut front: Option<(String, Spin)> = None;
    let mut back: Option<(String, Spin)> = None;
    if let Some((name, spin)) = motor {
        let label = title_case(name);
        let matched = rows.first().is_some_and(|first| same_speed(first, &spin));
        if matched {
            if let Some(slot) = labels.first_mut() {
                *slot = Some(label);
            }
        } else if rows
            .first()
            .is_none_or(|first| spin.speed >= first.speed * (1.0 - SAME))
        {
            front = Some((label, spin));
        }
    }
    if let Some((name, spin)) = load {
        let label = title_case(name);
        let last_free = labels.last().is_some_and(Option::is_none);
        let matched = last_free && rows.last().is_some_and(|last| same_speed(last, &spin));
        if matched {
            if let Some(slot) = labels.last_mut() {
                *slot = Some(label);
            }
        } else if rows
            .last()
            .is_none_or(|last| spin.speed <= last.speed * (1.0 + SAME))
        {
            back = Some((label, spin));
        }
    }
    let mut out: Vec<(String, Spin)> = Vec::new();
    if let Some((name, spin)) = front {
        out.push((name, spin));
    }
    let mut stage = 0_usize;
    for (spin, label) in rows.into_iter().zip(labels) {
        let name = match label {
            Some(text) => text,
            None => {
                stage += 1;
                roman(stage)
            }
        };
        out.push((name, spin));
    }
    if let Some((name, spin)) = back {
        out.push((name, spin));
    }
    out
}

pub(crate) fn table(cols: &[(String, Spin)], setup: &Value, figure: Figure) -> Value {
    let units = setup
        .field("units")
        .cloned()
        .unwrap_or(Value::Record(Vec::new()));
    let power = text(&units, "power", "kW");
    let speed = text(&units, "speed", "rpm");
    let torque = text(&units, "torque", "Nm");
    let text = |words: &str| Value::Text(words.to_owned());
    let mut head = vec![text(&crate::project::view::whole::drive::text(setup, "head", ""))];
    head.extend(cols.iter().map(|(name, _)| text(name)));
    let line = |name: &str, cells: Vec<Value>| {
        let mut out = vec![text(name)];
        out.extend(cells);
        Value::List(out)
    };
    let ratios = std::iter::once(text("")).chain(cols.windows(2).map(|pair| match pair {
        [(_, a), (_, b)] => {
            Value::Text(figure.value(&Value::Number(Quantity::plain(neat(a.speed / b.speed)))))
        }
        _ => text(""),
    }));
    let body = vec![
        Value::List(head),
        line(
            "Power",
            cols.iter()
                .map(|(_, row)| shown(row.power(), &power, figure))
                .collect(),
        ),
        line("Ratio", ratios.collect()),
        line(
            "Speed",
            cols.iter()
                .map(|(_, row)| shown(row.speed, &speed, figure))
                .collect(),
        ),
        line(
            "Torque",
            cols.iter()
                .map(|(_, row)| shown(row.torque, &torque, figure))
                .collect(),
        ),
    ];
    let first = setup
        .field("first")
        .and_then(Value::number)
        .map_or(34.0, |q| q.base);
    let each = setup
        .field("each")
        .and_then(Value::number)
        .map_or(24.0, |q| q.base);
    let mut widths = vec![Value::Number(Quantity::length(first))];
    widths.extend(cols.iter().map(|_| Value::Number(Quantity::length(each))));
    let mut fields = vec![
        (
            "title".to_owned(),
            text(&crate::project::view::whole::drive::text(
                setup,
                "title",
                "Technical data",
            )),
        ),
        (
            "place".to_owned(),
            text(&crate::project::view::whole::drive::text(
                setup,
                "place",
                "top right",
            )),
        ),
        ("widths".to_owned(), Value::List(widths)),
        ("rows".to_owned(), Value::List(body)),
    ];
    fields.retain(|(_, value)| !matches!(value, Value::Text(words) if words.is_empty()));
    Value::Record(fields)
}
