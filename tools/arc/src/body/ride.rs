use std::collections::BTreeMap;
use std::f64::consts::TAU;

use arc_design::{Design, Node, Value};
use arc_solid::{Body, Leaf, Pose, V3, touch};

use crate::Cause;
use crate::Problem;
use crate::ask::note::{base_path, node_map};
use crate::body::seat::size;
use crate::verify::turned_span;

const PLAY: f64 = 0.02;
const NEAR: f64 = 0.05;
const TOUCH: f64 = 0.2;
const STATIONS: u32 = 5;
const WAYS: u32 = 16;
const HALF: f64 = 0.5;
const LOOSEST: f64 = 0.1;
const ARC: u32 = 4;
const THIN: f64 = 0.5;

struct Seat<'b> {
    host: &'b Body,
    r: f64,
}

fn way(pose: &Pose, turn: u32) -> V3 {
    let (sin, cos) = (TAU * (f64::from(turn) + 0.5) / f64::from(WAYS)).sin_cos();
    pose.turn(V3::new(0.0, cos, sin))
}

fn stations((low, high): (f64, f64)) -> impl Iterator<Item = f64> {
    (0..STATIONS).map(move |step| {
        let part = (f64::from(step) + 0.5) / f64::from(STATIONS);
        (high - low).mul_add(part, low)
    })
}

fn under<'b>(leaf: &Leaf, span: (f64, f64), r: f64, others: &[&'b Body]) -> Option<Seat<'b>> {
    let mut best: Option<Seat<'b>> = None;
    for x in stations(span) {
        let from = leaf.pose.apply(V3::X * x);
        for turn in 0..WAYS {
            let toward = way(&leaf.pose, turn);
            for host in others {
                for (_, end) in host.spans(from, toward) {
                    if end > r + NEAR || end <= 0.0 {
                        continue;
                    }
                    if best.as_ref().is_none_or(|known| end > known.r) {
                        best = Some(Seat { host, r: end });
                    }
                }
            }
        }
    }
    best.filter(|seat| seat.r > HALF * r)
}

fn around<'b>(leaf: &Leaf, span: (f64, f64), r: f64, others: &[&'b Body]) -> Option<Seat<'b>> {
    let mut found: Vec<(&'b Body, u32, f64, f64)> = Vec::new();
    for x in stations(span) {
        let from = leaf.pose.apply(V3::X * x);
        for turn in 0..WAYS {
            let toward = way(&leaf.pose, turn);
            let near = others.iter().flat_map(|host| {
                let spans = host.spans(from, toward).into_iter();
                spans.map(move |(start, _)| (*host, start))
            });
            let near = near
                .filter(|(_, start)| *start > r - NEAR && *start < (1.0 + LOOSEST) * r)
                .min_by(|a, b| a.1.total_cmp(&b.1));
            let Some((host, start)) = near else {
                continue;
            };
            let slot = found.iter_mut().find(|one| one.0.path == host.path);
            if let Some(slot) = slot {
                slot.1 += 1;
                slot.2 = slot.2.min(start);
                slot.3 = slot.3.max(start);
            } else {
                found.push((host, 1, start, start));
            }
        }
    }
    let round = found.into_iter().filter(|(_, count, least, most)| {
        *count * ARC >= STATIONS * WAYS && *least > r + PLAY && most - least < NEAR
    });
    round
        .map(|(host, _, r, _)| Seat { host, r })
        .max_by(|a, b| a.r.total_cmp(&b.r))
}

fn problem(design: &Design, at: &str, message: String, fix: &str) -> Problem {
    let at = base_path(at);
    let (file, line) = design.line(at).unwrap_or((design.file.as_str(), 1));
    Problem {
        cause: Cause::Clash,
        file: file.to_owned(),
        line,
        at: at.to_owned(),
        message,
        fix: fix.to_owned(),
    }
}

fn ring(design: &Design, node: &Node, body: &Body, bodies: &[Body]) -> Option<Problem> {
    let kind = node.hint("cad", "ring").and_then(Value::text)?;
    let leaf = body
        .leaves
        .iter()
        .find(|leaf| !leaf.cut && base_path(&leaf.path) == node.path)?;
    let (low, high, inner, outer) = turned_span(leaf)?;
    let others: Vec<&Body> = bodies.iter().filter(|one| one.path != body.path).collect();
    let name = &body.path;
    match kind {
        "inner" => {
            let seat = under(leaf, (low, high), inner, &others)?;
            (seat.r < inner - PLAY).then(|| {
                let message = format!(
                    "{name} is loose on {}: its bore is {} mm and the shaft in it {} mm",
                    seat.host.path,
                    size(2.0 * inner),
                    size(2.0 * seat.r)
                );
                let fix = "give the seat of the shaft the bore of the bearing, or take the bearing made for that shaft";
                problem(design, name, message, fix)
            })
        }
        "outer" => around(leaf, (low, high), outer, &others).map(|seat| {
            let message = format!(
                "{name} is loose in {}: it is {} mm across and the hole around it {} mm",
                seat.host.path,
                size(2.0 * outer),
                size(2.0 * seat.r)
            );
            let fix =
                "give the hole the outside of the bearing, or take the bearing made for that hole";
            problem(design, name, message, fix)
        }),
        _ => None,
    }
}

fn keyed(node: &Node) -> bool {
    node.of.split(['.', '/', '_']).any(|word| word == "key")
        && !node.of.ends_with("way")
        && node.hint("cad", "whole").and_then(Value::flag) == Some(true)
}

fn hub(design: &Design, key: &Body, bodies: &[Body], keys: &[&str]) -> Option<Problem> {
    let bounds = key.bounds()?;
    let centre = bounds.middle();
    let others: Vec<&Body> = bodies
        .iter()
        .filter(|one| !keys.contains(&one.path.as_str()))
        .collect();
    let mut shafts = others.iter().flat_map(|body| {
        let leaves = body.leaves.iter().filter(|leaf| !leaf.cut);
        leaves.map(move |leaf| (*body, leaf))
    });
    let (shaft, pose, x) = shafts.find_map(|(body, leaf)| {
        let (low, high, _, _) = turned_span(leaf)?;
        let at = leaf.pose.undo(centre);
        let inside = at.x > low && at.x < high && at.y.hypot(at.z) > PLAY;
        let solid = inside && body.contains(leaf.pose.apply(V3::X * at.x));
        (solid && touch(key, body, TOUCH)).then_some((body, leaf.pose, at.x))
    })?;
    let from = pose.apply(V3::X * x);
    let mut lands: Vec<(&Body, f64, f64)> = Vec::new();
    for turn in 0..WAYS {
        let toward = way(&pose, turn);
        let floor = shaft
            .spans(from, toward)
            .into_iter()
            .filter(|(start, end)| *start <= PLAY && *end > 0.0)
            .map(|(_, end)| end)
            .fold(0.0, f64::max);
        let next = others.iter().filter(|one| one.path != shaft.path);
        let next = next.flat_map(|one| {
            let spans = one.spans(from, toward).into_iter();
            spans.map(move |span| (*one, span.0))
        });
        let next = next.filter(|(_, start)| *start > floor - NEAR);
        if let Some((host, start)) = next.min_by(|a, b| a.1.total_cmp(&b.1)) {
            lands.push((host, floor, start));
        }
    }
    let widest = lands.iter().map(|land| land.1).fold(0.0, f64::max);
    lands.retain(|land| land.1 > widest - NEAR);
    let (host, floor, bore) = lands
        .into_iter()
        .min_by(|a, b| (a.2 - a.1).total_cmp(&(b.2 - b.1)))?;
    (bore > floor + PLAY && touch(key, host, TOUCH)).then(|| {
        let message = format!(
            "{} is loose on {}: its bore is {} mm and the shaft in it {} mm",
            host.path,
            shaft.path,
            size(2.0 * bore),
            size(2.0 * floor)
        );
        let fix = "a key turns the hub but does not centre it: give the bore and the shaft one size, and a fit such as H7/k6";
        problem(design, &host.path, message, fix)
    })
}

struct Sized<'b> {
    body: &'b Body,
    leaf: &'b Leaf,
    span: (f64, f64),
    r: f64,
    hole: bool,
}

fn classed(node: &Node, r: f64) -> Option<bool> {
    let size = node.fact("d").and_then(Value::number)?;
    let hint = node
        .hint("cad", "tolerances")
        .and_then(|all| all.field("d"))
        .and_then(Value::text);
    let class = size.fit.as_deref().or(hint)?;
    let first = class.trim().chars().next()?;
    ((size.base / 2.0 - r).abs() < PLAY).then(|| first.is_uppercase())
}

fn sized<'b>(nodes: &BTreeMap<&str, &Node>, bodies: &'b [Body]) -> Vec<Sized<'b>> {
    let mut out = Vec::new();
    for body in bodies {
        for leaf in &body.leaves {
            let Some((low, high, _, r)) = turned_span(leaf) else {
                continue;
            };
            let node = nodes.get(base_path(&leaf.path));
            let Some(hole) = node.and_then(|node| classed(node, r)) else {
                continue;
            };
            if hole == leaf.cut {
                out.push(Sized {
                    body,
                    leaf,
                    span: (low, high),
                    r,
                    hole,
                });
            }
        }
    }
    out
}

fn pin(design: &Design, pin: &Sized<'_>, all: &[Sized<'_>], bodies: &[Body]) -> Option<Problem> {
    let holes = all
        .iter()
        .filter(|one| one.hole && one.body.path != pin.body.path);
    let spans = holes.filter_map(|hole| {
        let (from, to) = (
            hole.leaf.pose.apply(V3::X * hole.span.0),
            hole.leaf.pose.apply(V3::X * hole.span.1),
        );
        let (a, b) = (pin.leaf.pose.undo(from), pin.leaf.pose.undo(to));
        let near = a.y.hypot(a.z) < NEAR && b.y.hypot(b.z) < NEAR;
        let low = a.x.min(b.x).max(pin.span.0);
        let high = a.x.max(b.x).min(pin.span.1);
        (near && high - low > NEAR).then_some((hole, f64::midpoint(low, high)))
    });
    let (hole, x) = spans.min_by(|a, b| a.0.r.total_cmp(&b.0.r))?;
    if hole.r < pin.r + PLAY || hole.r > (1.0 + LOOSEST) * pin.r + THIN {
        return None;
    }
    let from = pin.leaf.pose.apply(V3::X * x);
    let filled = (0..WAYS).any(|turn| {
        let toward = way(&pin.leaf.pose, turn);
        let point = from + toward * f64::midpoint(pin.r, hole.r);
        bodies.iter().any(|body| body.contains(point))
    });
    (!filled).then(|| {
        let message = format!(
            "{} is loose in {}: it is {} mm across and the hole {} mm, though both name a fit",
            pin.body.path,
            hole.body.path,
            size(2.0 * pin.r),
            size(2.0 * hole.r)
        );
        problem(
            design,
            &pin.body.path,
            message,
            "a fit needs one size for the hole and the shaft; the class makes the play",
        )
    })
}

pub(crate) fn rides(design: &Design, bodies: &[Body]) -> Vec<Problem> {
    let nodes = node_map(&design.root);
    let part = |body: &Body| nodes.get(base_path(&body.path)).copied();
    let keys = bodies.iter().filter(|body| part(body).is_some_and(keyed));
    let keys: Vec<&str> = keys.map(|body| body.path.as_str()).collect();
    let mut out: Vec<Problem> = Vec::new();
    for body in bodies {
        let mut rings: Vec<&str> = body
            .leaves
            .iter()
            .map(|leaf| base_path(&leaf.path))
            .collect();
        rings.dedup();
        let rings = rings.into_iter().filter_map(|path| nodes.get(path));
        let found = rings
            .filter_map(|node| ring(design, node, body, bodies))
            .chain(
                keys.contains(&body.path.as_str())
                    .then(|| hub(design, body, bodies, &keys))
                    .flatten(),
            );
        for one in found {
            if !out.iter().any(|known| known.at == one.at) {
                out.push(one);
            }
        }
    }
    let all = sized(&nodes, bodies);
    let pins = all.iter().filter(|one| !one.hole);
    for one in pins.filter_map(|one| pin(design, one, &all, bodies)) {
        if !out.iter().any(|known| known.at == one.at) {
            out.push(one);
        }
    }
    out
}
