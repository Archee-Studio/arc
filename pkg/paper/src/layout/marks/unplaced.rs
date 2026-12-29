use std::f64::consts::TAU;

use crate::lower::{Quantity, Value};
use arc_kernel::solid::{Body, Box3, Leaf, Shape, V3};

use crate::layout::check::{Told, number};
use crate::layout::marks::measure::{Role, Size};

const NEAR: f64 = 0.01;
const WAYS: [V3; 3] = [V3::X, V3::Y, V3::Z];
const SHOWN: usize = 4;

struct Run {
    way: V3,
    ends: (f64, f64),
    centres: (bool, bool),
    label: String,
}

impl Run {
    fn same(&self, other: &Self) -> bool {
        self.way == other.way
            && close(self.ends.0, other.ends.0)
            && close(self.ends.1, other.ends.1)
    }
}

fn runs(sizes: &[Size]) -> Vec<Run> {
    let run = |size: &Size| {
        let Size::Span {
            a, b, label, base, ..
        } = size
        else {
            return None;
        };
        let way = WAYS.into_iter().find(|way| {
            let by = *b - *a;
            (by.dot(*way).abs() - by.size()).abs() < 1e-6
        })?;
        let (a, b) = (a.dot(way), b.dot(way));
        let (one, two) = base.centres;
        Some(Run {
            way,
            ends: (a.min(b), a.max(b)),
            centres: if a > b { (two, one) } else { (one, two) },
            label: label.clone(),
        })
    };
    sizes.iter().filter_map(run).collect()
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < NEAR
}

fn joined(nets: &mut Vec<Vec<(V3, f64, bool)>>, run: &Run) -> bool {
    let ends = [(run.ends.0, run.centres.0), (run.ends.1, run.centres.1)];
    let ends = ends.map(|(at, centre)| (run.way, at, centre));
    let on = |net: &Vec<(V3, f64, bool)>, end: &(V3, f64, bool)| {
        let same =
            |known: &(V3, f64, bool)| known.0 == end.0 && close(known.1, end.1) && known.2 == end.2;
        net.iter().any(same)
    };
    if nets.iter().any(|net| ends.iter().all(|end| on(net, end))) {
        return false;
    }
    let met = nets.extract_if(.., |net| ends.iter().any(|end| on(net, end)));
    let mut whole: Vec<(V3, f64, bool)> = met.flatten().collect();
    whole.extend(ends);
    nets.push(whole);
    true
}

pub(crate) fn ringed(leaf: &Leaf, sizes: &[Size]) -> bool {
    let axis = leaf.pose.x;
    sizes.iter().any(|size| {
        let (at, value) = match size {
            Size::Span {
                a, b, value, base, ..
            } if base.role == Role::Ring => (a.mix(*b, 0.5), *value),
            Size::Round { from, value, .. } => (*from, *value),
            _ => return false,
        };
        let by = leaf.pose.at - at;
        close(2.0 * (by - axis * by.dot(axis)).size(), value)
    })
}

pub(crate) fn round(leaf: &Leaf) -> bool {
    matches!(&leaf.shape, Shape::Turn { outline, sweep }
        if *sweep >= TAU && outline.bounds().0.1 < 1e-6)
}

fn known(way: V3, runs: &[Run], reach: &Box3, body: &Body) -> Vec<f64> {
    let (low, high) = (reach.low.dot(way), reach.high.dot(way));
    let mut out = vec![low, high, f64::midpoint(low, high)];
    let main = body.leaves.iter().find(|leaf| !leaf.cut);
    if let Some(main) = main {
        let (low, high) = (main.bounds.low.dot(way), main.bounds.high.dot(way));
        out.extend([low, high, f64::midpoint(low, high)]);
    }
    let own: Vec<&Run> = runs.iter().filter(|run| run.way == way).collect();
    loop {
        let has = |out: &[f64], at: f64| out.iter().any(|known| close(*known, at));
        let next = own.iter().find_map(|run| {
            let (a, b) = run.ends;
            let held = has(&out, a) || has(&out, b) || has(&out, f64::midpoint(a, b));
            (held && !(has(&out, a) && has(&out, b))).then_some([a, b])
        });
        match next {
            Some(ends) => out.extend(ends),
            None => return out,
        }
    }
}

fn turned(body: &Body) -> bool {
    let mut solid = body.leaves.iter().filter(|leaf| !leaf.cut);
    solid.all(|leaf| matches!(leaf.shape, Shape::Turn { .. }))
}

pub(crate) fn aside<'s>(body: &Body, sizes: impl Iterator<Item = &'s mut Size>) {
    if turned(body) {
        return;
    }
    let mut sizes: Vec<&mut Size> = sizes.collect();
    let long = |size: &Size| match size {
        Size::Span { value, .. } => *value,
        _ => 0.0,
    };
    sizes.sort_by(|a, b| long(a).total_cmp(&long(b)));
    let mut nets: Vec<Vec<(V3, f64, bool)>> = Vec::new();
    let mut told: Vec<Run> = Vec::new();
    for size in sizes {
        let Some(run) = runs(std::slice::from_ref(size)).pop() else {
            continue;
        };
        if told.iter().any(|known| known.same(&run)) {
            continue;
        }
        if !joined(&mut nets, &run)
            && let Size::Span { label, .. } = size
            && label.parse::<f64>().is_ok()
        {
            *label = format!("({label})");
        }
        told.push(run);
    }
}

pub(crate) fn held(body: &Body, reach: &Box3, sizes: &[Size]) -> Vec<Told> {
    let runs = runs(sizes);
    let places = WAYS.map(|way| (way, known(way, &runs, reach, body)));
    let free = |leaf: &Leaf| {
        let axis = leaf.pose.x;
        let level = WAYS.iter().any(|way| way.dot(axis).abs() > 1.0 - 1e-9);
        let off = |(way, known): &(V3, Vec<f64>)| {
            let at = leaf.pose.at.dot(*way);
            way.dot(axis).abs() < 1e-6 && !known.iter().any(|known| close(*known, at))
        };
        if !level || !places.iter().any(off) {
            return false;
        }
        !ringed(leaf, sizes)
    };
    let mut loose: Vec<&str> = Vec::new();
    for leaf in body.leaves.iter().filter(|leaf| leaf.cut && round(leaf)) {
        if !loose.contains(&leaf.path.as_str()) && free(leaf) {
            loose.push(&leaf.path);
        }
    }
    let mut out = Vec::new();
    let mut nets: Vec<Vec<(V3, f64, bool)>> = Vec::new();
    let turned = turned(body);
    for (index, run) in runs.iter().enumerate() {
        if runs.iter().take(index).any(|known| known.same(run)) {
            continue;
        }
        let twice = !joined(&mut nets, run) && !turned && !run.label.starts_with('(');
        out.push(Told {
            kind: "size",
            name: run.label.clone(),
            facts: vec![
                (
                    "value",
                    Value::Number(Quantity::length(run.ends.1 - run.ends.0)),
                ),
                ("twice", Value::Flag(twice)),
            ],
        });
    }
    let count = loose.iter().fold(0.0, |sum, _| sum + 1.0);
    out.push(Told {
        kind: "shape",
        name: body.path.clone(),
        facts: vec![("loose", number(count))],
    });
    if !loose.is_empty() {
        let shown = loose.iter().take(SHOWN).copied().collect::<Vec<_>>();
        out.push(Told::fault(
            &body.path,
            format!(
                "no size gives the place of {}; add one with `cad = {{ dims = [...] }}`",
                shown.join(", ")
            ),
        ));
    }
    out
}
