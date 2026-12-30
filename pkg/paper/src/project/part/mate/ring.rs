use std::f64::consts::TAU;

use arc_machine::{Node, Quantity, Value};
use arc_kernel::solid::{Body, Shape, V3};

use crate::layout::marks::Written;
use crate::project::part::mate::{
    DEFAULT_BORE_FIT, DEFAULT_LARGE_PIN_FIT, DEFAULT_PIN_FIT, Mate, NEAR, PARALLEL, Seat, SeatKind,
    class, fact_fit, node_at, parent_at, sort::Sort, spans_overlap,
};

fn ring_params(kind: &str, r: f64) -> Option<(&'static str, &'static str, &'static str)> {
    match kind {
        "outer" => Some(("outer_fit", "bore_fit", DEFAULT_BORE_FIT)),
        "inner" => Some((
            "inner_fit",
            "pin_fit",
            if 2.0 * r <= 100.0 {
                DEFAULT_PIN_FIT
            } else {
                DEFAULT_LARGE_PIN_FIT
            },
        )),
        _ => None,
    }
}

fn explicit_ring_fit<'d>(
    root: &'d Node,
    node: &'d Node,
    primary: &str,
    fallback: &str,
) -> Option<&'d str> {
    let parent = parent_at(root, &node.path);
    fact_fit(node, primary)
        .or_else(|| fact_fit(node, fallback))
        .or_else(|| parent.and_then(|p| fact_fit(p, primary)))
        .or_else(|| parent.and_then(|p| fact_fit(p, fallback)))
}

pub(crate) fn ring_fit<'d>(root: &'d Node, other: &Body, seat: &Seat<'_>) -> Option<&'d str> {
    let wanted = match seat.kind {
        SeatKind::Hole => "outer",
        SeatKind::Pin => "inner",
    };
    let (primary, fallback, default_fit) = ring_params(wanted, seat.r)?;
    for leaf in &other.leaves {
        let Shape::Turn { outline, sweep } = &leaf.shape else {
            continue;
        };
        if *sweep < TAU {
            continue;
        }
        let Some(node) = node_at(root, &leaf.path) else {
            continue;
        };
        if node.hint("cad", "ring").and_then(Value::text) != Some(wanted) {
            continue;
        }
        let (low, high) = outline.bounds();
        let from = leaf.pose.apply(V3::X * low.0);
        let apart = from - seat.from;
        let off = apart - seat.way * seat.way.dot(apart);
        if seat.way.cross(leaf.pose.x).size() >= 1e-6 || off.size() >= NEAR {
            continue;
        }
        let radius = match seat.kind {
            SeatKind::Hole => high.1,
            SeatKind::Pin => low.1,
        };
        if (radius - seat.r).abs() >= NEAR {
            continue;
        }
        if !spans_overlap(
            (seat.from, seat.way, seat.long),
            (from, leaf.pose.x, high.0 - low.0),
        ) {
            continue;
        }
        return Some(explicit_ring_fit(root, node, primary, fallback).unwrap_or(default_fit));
    }
    None
}

fn already_covered(from: V3, to: V3, r: f64, emitted: &[Mate]) -> bool {
    emitted.iter().any(|mate| match mate {
        Mate::Round {
            from: mf,
            to: mt,
            r: mr,
            ..
        } => {
            (*mr - r).abs() < NEAR
                && (class::coaxial_overlap((*mf, *mt), (from, to), (PARALLEL, NEAR))
                    || class::coaxial_covered((*mf, *mt), (from, to), r))
        }
        Mate::Slot(_) => false,
    })
}

pub(crate) fn append_unmated(
    root: &Node,
    bodies: &[Body],
    written: &Written,
    sort: &Sort,
    out: &mut Vec<Mate>,
) {
    for (index, body) in bodies.iter().enumerate() {
        for leaf in &body.leaves {
            let Shape::Turn { outline, sweep } = &leaf.shape else {
                continue;
            };
            if *sweep < TAU {
                continue;
            }
            let Some(node) = node_at(root, &leaf.path) else {
                continue;
            };
            let Some(kind) = node.hint("cad", "ring").and_then(Value::text) else {
                continue;
            };
            let (low, high) = outline.bounds();
            let radius = match kind {
                "inner" => low.1,
                "outer" => high.1,
                _ => continue,
            };
            if radius <= 1e-6 || high.0 - low.0 <= 1e-6 {
                continue;
            }
            let Some((primary, fallback, default_fit)) = ring_params(kind, radius) else {
                continue;
            };
            let from = leaf.pose.apply(V3::X * low.0);
            let to = leaf.pose.apply(V3::X * high.0);
            if already_covered(from, to, radius, out) {
                continue;
            }
            let fit = explicit_ring_fit(root, node, primary, fallback).unwrap_or(default_fit);
            let number = written.number(&Quantity::length(2.0 * radius));
            out.push(Mate::Round {
                from,
                to,
                r: radius,
                label: format!("\u{2300}{number} {fit}"),
                path: node.path.clone(),
                hole: None,
                kind: (sort.kind(index), true),
                main: true,
            });
        }
    }
}
