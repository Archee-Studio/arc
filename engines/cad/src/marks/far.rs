use std::f64::consts::TAU;

use arc_solid::{Body, Leaf, Outline, Shape, V3};

use super::measure::Size;
use super::say::Written;
use crate::paper::STACK;

const SAME: f64 = 1e-4;

fn radii(outline: &Outline, at: f64) -> Vec<f64> {
    let met = outline.edges().filter_map(|edge| {
        let (a, b) = (edge.at(0.0), edge.at(1.0));
        let part = (at - a.0) / (b.0 - a.0);
        (0.0..=1.0)
            .contains(&part)
            .then(|| (b.1 - a.1).mul_add(part, a.1))
    });
    met.collect()
}

struct Rest {
    edge: f64,
    round: f64,
    out: bool,
}

fn rest(leaf: &Leaf, middle: V3, way: V3, ends: (f64, f64)) -> Option<Rest> {
    let Shape::Turn { outline, sweep } = &leaf.shape else {
        return None;
    };
    let axis = leaf.pose.x;
    let by = middle - leaf.pose.at;
    let aside = by - axis * by.dot(axis) - way * by.dot(way);
    if *sweep < TAU || axis.dot(way).abs() > 1e-6 || aside.size() > SAME {
        return None;
    }
    let radii = radii(outline, by.dot(axis));
    let wide = radii.iter().copied().reduce(f64::max)?;
    let thin = radii.iter().copied().reduce(f64::min)?;
    let bore = if leaf.cut { wide } else { thin };
    let (low, high) = ends;
    let near = |a: f64, b: f64| (a - b).abs() < SAME;
    if !leaf.cut && near(high, wide) && low.abs() < wide - SAME {
        return Some(Rest {
            edge: low,
            round: wide,
            out: false,
        });
    }
    (bore > SAME && near(low, 0.0) && high > bore + SAME).then_some(Rest {
        edge: high,
        round: bore,
        out: true,
    })
}

fn scaled(tail: &str, by: f64) -> String {
    let parts: Vec<&str> = tail.split(STACK).collect();
    let [_, upper, lower, _] = *parts.as_slice() else {
        return tail.to_owned();
    };
    let Some((upper, lower)) = upper.parse::<f64>().ok().zip(lower.parse::<f64>().ok()) else {
        return tail.to_owned();
    };
    let (one, two) = (upper * by, lower * by);
    let sign = |value: f64| match (value * 1e4).round() / 1e4 {
        0.0 => "0".to_owned(),
        value => format!("{value:+}"),
    };
    let (upper, lower) = (sign(one.max(two)), sign(one.min(two)));
    format!(" {STACK}{upper}{STACK}{lower}{STACK}")
}

pub(crate) fn far(body: Option<&Body>, sizes: &mut [Size], written: &Written) {
    for size in sizes {
        let Size::Span {
            a,
            b,
            around,
            label,
            value,
            cut: true,
            ..
        } = size
        else {
            continue;
        };
        let Some(tail) = label.strip_prefix(&written.length(*value)) else {
            continue;
        };
        if !tail.is_empty() && !tail.starts_with([' ']) {
            continue;
        }
        let tail = tail.to_owned();
        let round = body
            .into_iter()
            .flat_map(|body| &body.leaves)
            .filter(|leaf| !leaf.fill);
        let found = round.filter_map(|leaf| {
            [(*a, *b), (*b, *a)].into_iter().find_map(|(low, high)| {
                let way = (high - low).unit();
                let off = |p: V3| (p - leaf.pose.at).dot(way);
                let middle = around.middle();
                let rest = rest(leaf, middle, way, (off(low), off(high)))?;
                let core = middle - way * off(middle);
                if !rest.out && !body.is_some_and(|body| body.contains(core)) {
                    return None;
                }
                let across = core - way * f64::midpoint(rest.edge, rest.round);
                let twin = body.is_some_and(|body| !body.contains(across));
                let whole = rest.edge + if twin { rest.edge } else { rest.round };
                let by = if twin { 2.0 } else { 1.0 } * if rest.out { 1.0 } else { -1.0 };
                let bottom = if rest.out { high } else { low };
                Some((bottom - way * whole, bottom, whole, by))
            })
        });
        if let Some((side, bottom, whole, by)) = found.max_by(|a, b| a.2.total_cmp(&b.2)) {
            (*a, *b, *value) = (side, bottom, whole);
            *label = format!("{}{}", written.length(whole), scaled(&tail, by));
        }
    }
}
