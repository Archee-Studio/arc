use std::f64::consts::TAU;

use arc_design::{Answer, Finding, Node, Value};
use arc_solid::{Body, Leaf, Pose, Shape, V3};

use crate::design::{shop, shopped};
use crate::shop::Shop;

const SAG: f64 = 1e-3;
const SLACK: f64 = 1e-6;
const FRAMES: usize = 64;

type Sides = [f64; 3];

fn chain<'d>(root: &'d Node, path: &str) -> Option<Vec<&'d Node>> {
    let rest = path.split('#').next()?.strip_prefix(root.path.as_str())?;
    let mut out = vec![root];
    for name in rest.split('.').filter(|name| !name.is_empty()) {
        let next = out.last()?.nodes.iter().find(|node| node.name == name)?;
        out.push(next);
    }
    Some(out)
}

fn bought(node: &Node) -> bool {
    node.facts.iter().any(|fact| fact.file.starts_with("std/"))
}

fn far(leaf: &Leaf, way: V3) -> f64 {
    let own = leaf.back.turn(way);
    let points = leaf.shape.outline().chords(SAG);
    let points = points.into_iter().flat_map(|(a, b)| [a, b]);
    let reach = match &leaf.shape {
        Shape::Extrude { length, .. } => {
            let along = (length * own.x).max(0.0);
            points
                .map(|(y, z)| along + y * own.y + z * own.z)
                .fold(f64::NEG_INFINITY, f64::max)
        }
        Shape::Turn { sweep, .. } => {
            let round = own.y.hypot(own.z);
            let whole = *sweep >= TAU || own.z.atan2(own.y).rem_euclid(TAU) <= *sweep;
            let side = if whole {
                round
            } else {
                own.y.max(own.y * sweep.cos() + own.z * sweep.sin())
            };
            points
                .map(|(x, r)| x * own.x + r * side)
                .fold(f64::NEG_INFINITY, f64::max)
        }
    };
    leaf.pose.apply(V3::default()).dot(way) + reach
}

fn sides(body: &Body, frame: &Pose) -> Option<Sides> {
    if !body.leaves.iter().any(|leaf| !leaf.cut) {
        return None;
    }
    let measured = [V3::X, V3::Y, V3::Z].map(|axis| {
        let way = frame.turn(axis);
        let solid = || body.leaves.iter().filter(|leaf| !leaf.cut);
        let high = solid().map(|leaf| far(leaf, way));
        let low = solid().map(|leaf| far(leaf, way * -1.0));
        high.fold(f64::NEG_INFINITY, f64::max) + low.fold(f64::NEG_INFINITY, f64::max)
    });
    measured.into_iter().all(f64::is_finite).then_some(measured)
}

fn sorted(mut sides: Sides) -> Sides {
    sides.sort_by(|a, b| b.total_cmp(a));
    sides
}

fn tightest(sides: Sides, room: Sides) -> (f64, f64) {
    let pairs = sorted(sides).into_iter().zip(sorted(room));
    pairs
        .max_by(|(a, b), (c, d)| {
            let ra = if *b > 0.0 { a / b } else { f64::INFINITY };
            let rc = if *d > 0.0 { c / d } else { f64::INFINITY };
            ra.total_cmp(&rc)
        })
        .unwrap_or_default()
}

fn turned(p: f64, q: f64, a: f64, b: f64) -> bool {
    if p <= a {
        return q <= b;
    }
    let long = p * p + q * q;
    let needs = (2.0 * p * q * a + (p * p - q * q) * (long - a * a).sqrt()) / long;
    q <= b && needs <= b
}

fn at_an_angle(sides: Sides, [width, depth, height]: Sides) -> bool {
    let [a, b, c] = sorted(sides);
    let (wide, narrow) = (width.max(depth), width.min(depth));
    [(a, b, c), (a, c, b), (b, c, a)]
        .into_iter()
        .any(|(p, q, up)| up <= height && turned(p, q, wide, narrow))
}

fn shown([a, b, c]: Sides) -> String {
    let size = |value: f64| {
        let text = format!("{value:.2}");
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    };
    format!("{} x {} x {} mm", size(a), size(b), size(c))
}

fn room(path: &str, body: &Body, shop: &Shop, size: Sides, answer: &mut Answer) {
    let own = body.leaves.iter().filter(|leaf| !leaf.cut);
    let frames = std::iter::once(Pose::default()).chain(own.map(|leaf| leaf.pose));
    let measured: Vec<Sides> = frames
        .take(FRAMES)
        .filter_map(|frame| sides(body, &frame))
        .collect();
    let load = |sides: &Sides| {
        let (side, limit) = tightest(*sides, size);
        side / limit
    };
    let Some(best) = measured
        .iter()
        .min_by(|a, b| load(a).total_cmp(&load(b)))
        .copied()
    else {
        return;
    };
    let (side, limit) = tightest(best, size);
    if side > limit + SLACK && measured.iter().any(|sides| at_an_angle(*sides, size)) {
        answer.skipped.push(format!(
            "{path} is {} and fits {}, {}, only turned on the bed",
            shown(best),
            shop.called(),
            shown(size)
        ));
        return;
    }
    let say = format!(
        "it is {} and {} takes {}",
        shown(best),
        shop.called(),
        shown(size)
    );
    answer.findings.push(Finding {
        pass: side <= limit + SLACK,
        ..Finding::most(path, "size", side, limit, "mm").say(say)
    });
}

fn stock(path: &str, nodes: &[&Node], shop: &Shop, answer: &mut Answer) {
    if shop.materials.is_empty() {
        return;
    }
    let given = nodes.iter().rev().find_map(|node| node.fact("material"));
    let Some(material) = given.and_then(Value::text) else {
        answer.skipped.push(format!(
            "{path} names no material to compare with the stock"
        ));
        return;
    };
    let same = |one: &String| one.trim().eq_ignore_ascii_case(material.trim());
    let missing = if shop.materials.iter().any(same) {
        0.0
    } else {
        1.0
    };
    let say = format!(
        "it is made of {material} and {} has {}",
        shop.called(),
        shop.materials.join(", ")
    );
    answer
        .findings
        .push(Finding::most(path, "materials_not_in_stock", missing, 0.0, "").say(say));
}

pub(crate) fn fit(root: &Node, bodies: &[Body], answer: &mut Answer) -> Result<(), String> {
    let mut seen: Vec<&str> = Vec::new();
    let mut library: Vec<&str> = Vec::new();
    let mut alone: Vec<&str> = Vec::new();
    for body in bodies {
        let path = body.path.split('#').next().unwrap_or_default();
        if seen.contains(&path) {
            continue;
        }
        seen.push(path);
        let Some(nodes) = chain(root, path) else {
            continue;
        };
        let owner = nodes.iter().rposition(|node| shopped(node));
        let inner = nodes.iter().skip(owner.map_or(0, |owner| owner + 1));
        if inner.into_iter().any(|node| bought(node)) {
            library.push(path);
            continue;
        }
        let Some(owner) = owner.and_then(|owner| nodes.get(owner)) else {
            alone.push(path);
            continue;
        };
        let Some(shop) = shop(owner)? else {
            continue;
        };
        if let Some(size) = shop.size {
            room(path, body, &shop, size, answer);
        }
        stock(path, &nodes, &shop, answer);
    }
    for (paths, why) in [
        (library, "from the library, taken as bought"),
        (alone, "made in no shop: give it dfm.shop"),
    ] {
        if !paths.is_empty() {
            answer.skipped.push(format!("{}: {why}", paths.join(", ")));
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "fit.test.rs"]
mod tests;
