use std::f64::consts::TAU;

use arc_design::{Node, Quantity, Value};
use arc_solid::{Body, Shape, V3};

use super::{
    DEFAULT_BORE_FIT, DEFAULT_LARGE_PIN_FIT, DEFAULT_PIN_FIT, Mate, NEAR, PARALLEL, Seat, SeatKind,
    class::{self, FxMap},
    fact_fit, node_at, parent_at, spans_overlap,
};
use crate::flat::cell_coord;
use crate::marks::Written;

fn radius_bucket(r: f64) -> Option<i64> {
    cell_coord(r, 2.0 * NEAR)
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum RingSide {
    Inner,
    Outer,
}

struct RingEntry<'d> {
    body: usize,
    side: RingSide,
    from: V3,
    to: V3,
    way: V3,
    long: f64,
    r: f64,
    fit: &'d str,
    path: &'d str,
}

pub(super) struct RingIndex<'d> {
    entries: Vec<RingEntry<'d>>,
    by_body_rad: FxMap<(usize, RingSide, i64), Vec<usize>>,
    fallback: FxMap<(usize, RingSide), Vec<usize>>,
}

impl<'d> RingIndex<'d> {
    pub(super) fn build(root: &'d Node, bodies: &[Body]) -> Self {
        let mut entries = Vec::new();
        let mut by_body_rad: FxMap<(usize, RingSide, i64), Vec<usize>> = FxMap::default();
        let mut fallback: FxMap<(usize, RingSide), Vec<usize>> = FxMap::default();
        for (body_idx, body) in bodies.iter().enumerate() {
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
                let (side, radius) = match kind {
                    "inner" => (RingSide::Inner, low.1),
                    "outer" => (RingSide::Outer, high.1),
                    _ => continue,
                };
                let Some((primary, fallback_key, default_fit)) = ring_params(kind, radius) else {
                    continue;
                };
                let fit =
                    explicit_ring_fit(root, node, primary, fallback_key).unwrap_or(default_fit);
                let from = leaf.pose.apply(V3::X * low.0);
                let to = leaf.pose.apply(V3::X * high.0);
                let idx = entries.len();
                entries.push(RingEntry {
                    body: body_idx,
                    side,
                    from,
                    to,
                    way: leaf.pose.x,
                    long: high.0 - low.0,
                    r: radius,
                    fit,
                    path: node.path.as_str(),
                });
                if let Some(bucket) = radius_bucket(radius) {
                    by_body_rad
                        .entry((body_idx, side, bucket))
                        .or_default()
                        .push(idx);
                } else {
                    fallback.entry((body_idx, side)).or_default().push(idx);
                }
            }
        }
        Self {
            entries,
            by_body_rad,
            fallback,
        }
    }

    pub(super) fn body_radii(&self) -> impl Iterator<Item = (usize, f64)> + '_ {
        self.entries.iter().map(|entry| (entry.body, entry.r))
    }

    pub(super) fn match_seat(&self, other: usize, seat: &Seat<'_>) -> Option<&'d str> {
        let side = match seat.kind {
            SeatKind::Hole => RingSide::Outer,
            SeatKind::Pin => RingSide::Inner,
        };
        let mut best: Option<usize> = None;
        let mut check = |list: &[usize]| {
            for &idx in list {
                if best.is_some_and(|cur| idx >= cur) {
                    continue;
                }
                let Some(entry) = self.entries.get(idx) else {
                    continue;
                };
                if entry.body != other || entry.side != side {
                    continue;
                }
                let apart = entry.from - seat.from;
                let off = apart - seat.way * seat.way.dot(apart);
                if seat.way.cross(entry.way).size() >= 1e-6 || off.size() >= NEAR {
                    continue;
                }
                if (entry.r - seat.r).abs() >= NEAR {
                    continue;
                }
                if !spans_overlap(
                    (seat.from, seat.way, seat.long),
                    (entry.from, entry.way, entry.long),
                ) {
                    continue;
                }
                best = Some(idx);
            }
        };
        if let Some(b) = radius_bucket(seat.r) {
            for nb in [b - 1, b, b + 1] {
                if let Some(list) = self.by_body_rad.get(&(other, side, nb)) {
                    check(list);
                }
            }
        }
        if let Some(list) = self.fallback.get(&(other, side)) {
            check(list);
        }
        best.and_then(|idx| self.entries.get(idx).map(|e| e.fit))
    }

    pub(super) fn append_unmated(&self, written: &Written, out: &mut Vec<Mate>) {
        let mut by_rad: FxMap<i64, Vec<usize>> = FxMap::default();
        let mut fallback: Vec<usize> = Vec::new();
        for (idx, mate) in out.iter().enumerate() {
            if let Mate::Round { r, .. } = mate {
                if let Some(b) = radius_bucket(*r) {
                    by_rad.entry(b).or_default().push(idx);
                } else {
                    fallback.push(idx);
                }
            }
        }
        for entry in &self.entries {
            if entry.r <= 1e-6 || entry.long <= 1e-6 {
                continue;
            }
            let covered_in = |list: &[usize]| {
                list.iter().any(|&idx| match out.get(idx) {
                    Some(Mate::Round {
                        from: mf,
                        to: mt,
                        r: mr,
                        ..
                    }) => {
                        (*mr - entry.r).abs() < NEAR
                            && (class::coaxial_overlap(
                                (*mf, *mt),
                                (entry.from, entry.to),
                                (PARALLEL, NEAR),
                            ) || class::coaxial_covered(
                                (*mf, *mt),
                                (entry.from, entry.to),
                                entry.r,
                            ))
                    }
                    _ => false,
                })
            };
            let bucket = radius_bucket(entry.r);
            let mut covered = covered_in(&fallback);
            if !covered && let Some(b) = bucket {
                for nb in [b - 1, b, b + 1] {
                    if let Some(list) = by_rad.get(&nb)
                        && covered_in(list)
                    {
                        covered = true;
                        break;
                    }
                }
            }
            if covered {
                continue;
            }
            let number = written.number(&Quantity::length(2.0 * entry.r));
            let idx = out.len();
            out.push(Mate::Round {
                from: entry.from,
                to: entry.to,
                r: entry.r,
                label: format!("\u{2300}{number} {}", entry.fit),
                path: entry.path.to_owned(),
                hole: None,
            });
            if let Some(b) = bucket {
                by_rad.entry(b).or_default().push(idx);
            } else {
                fallback.push(idx);
            }
        }
    }
}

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

#[cfg(test)]
#[path = "ring.test.rs"]
mod tests;
