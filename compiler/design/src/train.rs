use arc_syntax::unit;

use crate::model::Node;
use crate::value::Value;

const PEAK: &str = "motor_load";
const SAME: f64 = 0.01;
const BUILT: f64 = 0.05;
const ABOVE: f64 = 1.05;
const MONO: f64 = 1.000;
const STEP_MONO: f64 = 0.999;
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

fn roman(mut n: usize) -> String {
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
pub struct Spin {
    pub speed: f64,
    pub torque: f64,
}

impl Spin {
    #[must_use]
    pub fn power(&self) -> f64 {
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
    built: bool,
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

fn built<'n>(node: &'n Node, out: &mut Vec<&'n Node>) {
    let solid = node.nodes.iter().any(|kid| kid.walk().any(|one| one.solid));
    if solid && own_plain(node).is_some() {
        out.push(node);
        return;
    }
    for kid in &node.nodes {
        built(kid, out);
    }
}

fn lines(root: &Node) -> Vec<Spin> {
    let mut found = Vec::new();
    built(root, &mut found);
    found.into_iter().filter_map(own_plain).collect()
}

#[must_use]
pub fn shafts(root: &Node, asked: Option<&Value>) -> Vec<Spin> {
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
                built: false,
            }),
        }
    }
    for spin in lines(root) {
        let near = |bin: &Bin, most: f64| (bin.speed / spin.speed - 1.0).abs() < most;
        bins.retain(|bin| !near(bin, BUILT) || bin.built);
        if !bins.iter().any(|bin| near(bin, SAME)) {
            bins.push(Bin {
                speed: spin.speed,
                candidates: vec![(spin, true)],
                built: true,
            });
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

#[must_use]
pub fn at_peak(root: &Node) -> bool {
    root.walk().any(|node| node.fact(PEAK).is_some())
}

fn same_speed(a: &Spin, b: &Spin) -> bool {
    (a.speed / b.speed - 1.0).abs() < BUILT
}

#[must_use]
pub fn columns(root: &Node, asked: Option<&Value>) -> Vec<(String, Spin)> {
    let mut rows = shafts(root, asked);
    let motor = endpoint(root, asked, &[PEAK])
        .or_else(|| endpoint(root, asked, &["motor", "input", "prime", "engine"]));
    let load = endpoint(
        root,
        asked,
        &["output", "load", "work", "machine", "driven"],
    );
    let mut labels: Vec<Option<String>> = vec![None; rows.len()];
    let mut front: Option<(String, Spin)> = None;
    let mut back: Option<(String, Spin)> = None;
    if let Some((name, spin)) = motor {
        let label = title_case(name.split('_').next().unwrap_or(name));
        let matched = rows.first().is_some_and(|first| same_speed(first, &spin));
        if matched {
            if let Some(slot) = labels.first_mut() {
                *slot = Some(label);
            }
            if let Some(first) = rows.first_mut().filter(|_| name == PEAK) {
                *first = spin;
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

#[cfg(test)]
#[path = "train.test.rs"]
mod tests;
