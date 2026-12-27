mod bath;
mod fluid;
#[cfg(test)]
#[path = "junction.test.rs"]
mod tests;
mod thread;

use std::collections::BTreeMap;
use std::f64::consts::TAU;

use arc_cad::{regular_hex, threads};
use arc_design::{Design, Node, Value};
use arc_solid::{Body, Leaf, Pose, Shape, V3};

use crate::ask::note::{Note, base_path, node_map};
pub(crate) use bath::dry;
use thread::NutSeat;

pub(super) const PARALLEL: f64 = 1e-3;
const COAXIAL: f64 = 0.5;
const STATIONS: u32 = 48;
const WAYS: u32 = 8;

pub(crate) fn same_axis(a: &Pose, b: &Pose) -> Option<f64> {
    let ax = a.x.unit();
    let bx = b.x.unit();
    let dot = ax.dot(bx);
    if dot.abs() <= 1.0 - PARALLEL {
        return None;
    }
    let delta = b.at - a.at;
    let perp = delta - ax * delta.dot(ax);
    (perp.size() < COAXIAL).then_some(dot)
}

pub(super) fn radial_gap(axis_at: V3, axis_dir: V3, point: V3) -> f64 {
    let delta = point - axis_at;
    (delta - axis_dir * delta.dot(axis_dir)).size()
}

pub(crate) fn turned_span(leaf: &Leaf) -> Option<(f64, f64, f64, f64)> {
    let Shape::Turn { outline, sweep } = &leaf.shape else {
        return None;
    };
    if *sweep < TAU - 1e-3 {
        return None;
    }
    let ((lo, inner), (hi, outer)) = outline.bounds();
    let ok = lo.is_finite()
        && hi.is_finite()
        && inner.is_finite()
        && outer.is_finite()
        && hi > lo
        && outer > inner;
    ok.then_some((lo, hi, inner, outer))
}

fn is_hex_head(nodes: &BTreeMap<&str, &Node>, leaf: &Leaf) -> bool {
    if leaf.cut || !matches!(leaf.shape, Shape::Extrude { .. }) {
        return false;
    }
    let Some(node) = nodes.get(base_path(&leaf.path)) else {
        return false;
    };
    node.hint("cad", "hex").is_some()
        && node.hint("cad", "hex_both").and_then(Value::flag) != Some(true)
}

fn is_hex_solid(nodes: &BTreeMap<&str, &Node>, leaf: &Leaf) -> bool {
    if leaf.cut {
        return false;
    }
    let Shape::Extrude { outline, length } = &leaf.shape else {
        return false;
    };
    if !length.is_finite() || *length <= 0.0 {
        return false;
    }
    if nodes
        .get(base_path(&leaf.path))
        .is_some_and(|node| node.hint("cad", "hex").is_some())
    {
        return true;
    }
    regular_hex(outline).is_some()
}

pub(super) fn has_long_shank(body: &Body) -> bool {
    body.leaves.iter().any(|leaf| {
        !leaf.cut
            && turned_span(leaf)
                .is_some_and(|(lo, hi, inner, outer)| inner < 0.05 && hi - lo > 2.0 * outer)
    })
}

fn nut_seats(bodies: &[Body], nodes: &BTreeMap<&str, &Node>) -> Vec<NutSeat> {
    let mut out = Vec::new();
    for (body_idx, body) in bodies.iter().enumerate() {
        if has_long_shank(body) {
            continue;
        }
        for hex in body.leaves.iter().filter(|leaf| is_hex_solid(nodes, leaf)) {
            let Shape::Extrude { length, .. } = hex.shape else {
                continue;
            };
            let bore = body.leaves.iter().find_map(|leaf| {
                if !leaf.cut || same_axis(&hex.pose, &leaf.pose).is_none() {
                    return None;
                }
                let (_, _, _, outer_r) = turned_span(leaf)?;
                (outer_r > 0.5).then_some(outer_r)
            });
            if let Some(bore_r) = bore {
                out.push(NutSeat {
                    body_idx,
                    pose: hex.pose,
                    span: (0.0, length),
                    bore_r,
                });
            }
        }
    }
    out
}

fn max_host_station(
    rod: &Leaf,
    tip_dir: V3,
    (lo, hi, outer_r): (f64, f64, f64),
    hosts: &[&Body],
) -> Option<f64> {
    let meets = |from: V3, way: V3| {
        hosts.iter().any(|host| {
            host.spans(from, way)
                .iter()
                .any(|(a, b)| *a < 4.0 * outer_r && *b > 0.5 * outer_r)
        })
    };
    let mut farthest: Option<f64> = None;
    for step in 0..STATIONS {
        let frac = (f64::from(step) + 0.5) / f64::from(STATIONS);
        let from = rod.pose.apply(V3::X * (hi - lo).mul_add(frac, lo));
        let surrounded = (0..WAYS / 2).any(|turn| {
            let (sin, cos) = (TAU * f64::from(turn) / f64::from(WAYS)).sin_cos();
            let way = rod.pose.turn(V3::new(0.0, cos, sin));
            meets(from, way) && meets(from, -way)
        });
        if surrounded {
            let proj = (from - rod.pose.at).dot(tip_dir);
            farthest = Some(farthest.map_or(proj, |known| known.max(proj)));
        }
    }
    farthest
}

pub(crate) fn check(design: &Design, bodies: &[Body]) -> Vec<Note> {
    let nodes = node_map(&design.root);
    let all_threads = threads(&design.root);
    let nuts = nut_seats(bodies, &nodes);
    let mut out = Vec::new();
    thread::check(design, bodies, &nodes, &all_threads, &nuts, &mut out);
    for cavity in fluid::media_cavities(design, bodies) {
        if cavity.liquid {
            fluid::unsealed_exits(design, bodies, cavity.bounds, &mut out);
        }
        if cavity.vented {
            fluid::unvented_cavity(design, bodies, &nodes, cavity, &mut out);
        }
    }
    out
}
