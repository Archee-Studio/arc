mod class;
mod key;
mod pair;
mod ring;
mod tail;

use std::f64::consts::TAU;

use arc_design::{Node, Quantity, Value};
use arc_solid::{Body, Box3, Leaf, Shape, V3};

pub(in crate::sheet) use class::{is_fit_class, prune_covered_rounds};
pub(super) use tail::{Tail, tails};

use super::ledger::Owners;
use crate::marks::{Size, Written};
use class::{CombinedIndex, FxMap, OwnerTable, RadBodies};

const TURNS: u32 = 16;
const STEPS: u32 = 24;
const SIDE: f64 = 0.15;
const NEAR: f64 = 0.02;
const PARALLEL: f64 = 1e-3;
const DEFAULT_BORE_FIT: &str = "H7";
const DEFAULT_PIN_FIT: &str = "k6";
const DEFAULT_LARGE_PIN_FIT: &str = "m6";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SeatKind {
    Pin,
    Hole,
}

struct Seat<'d> {
    body: usize,
    kind: SeatKind,
    from: V3,
    way: V3,
    long: f64,
    r: f64,
    fit: Option<&'d str>,
    path: &'d str,
}

enum Mate {
    Round {
        from: V3,
        to: V3,
        r: f64,
        label: String,
        path: String,
        hole: Option<String>,
    },
    Slot(key::SlotMate),
}

impl Mate {
    fn label(&self) -> &str {
        match self {
            Self::Round { label, .. } => label,
            Self::Slot(slot) => &slot.label,
        }
    }

    fn path(&self) -> &str {
        match self {
            Self::Round { path, .. } => path,
            Self::Slot(slot) => &slot.path,
        }
    }

    fn other(&self) -> Option<&str> {
        match self {
            Self::Round { hole, .. } => hole.as_deref(),
            Self::Slot(slot) => slot.other.as_deref(),
        }
    }

    fn same_site(&self, other: &Self) -> bool {
        match (self, other) {
            (
                Self::Round {
                    from: af,
                    to: at,
                    label: al,
                    ..
                },
                Self::Round {
                    from: bf,
                    to: bt,
                    label: bl,
                    ..
                },
            ) => same_round_site((*af, *at), al, (*bf, *bt), bl),
            (Self::Slot(a), Self::Slot(b)) => a.same_site(b),
            _ => false,
        }
    }

    fn into_size(self) -> Size {
        match self {
            Self::Round {
                from,
                to,
                r,
                label,
                path,
                ..
            } => Size::Round {
                from,
                to,
                r,
                label,
                value: 2.0 * r,
                hole: false,
                at: None,
                twins: Vec::new(),
                path,
                own: true,
            },
            Self::Slot(slot) => slot.into_size(),
        }
    }
}

fn spans_overlap((af, a_way, a_long): (V3, V3, f64), (bf, b_way, b_long): (V3, V3, f64)) -> bool {
    let (a_lo, a_hi) = (a_long.min(0.0), a_long.max(0.0));
    let b0 = (bf - af).dot(a_way);
    let b1 = (bf + b_way * b_long - af).dot(a_way);
    let (b_lo, b_hi) = (b0.min(b1), b0.max(b1));
    a_lo <= b_hi + NEAR && b_lo <= a_hi + NEAR
}

fn same_round_site((af, at): (V3, V3), al: &str, (bf, bt): (V3, V3), bl: &str) -> bool {
    al == bl && class::coaxial_overlap((af, at), (bf, bt), (PARALLEL, NEAR))
}

fn clean_fit(text: Option<&str>) -> Option<&str> {
    text.map(str::trim).filter(|s| !s.is_empty())
}

pub(super) fn node_at<'d>(root: &'d Node, leaf_path: &str) -> Option<&'d Node> {
    let path = leaf_path.split('#').next().unwrap_or("");
    let rest = path.strip_prefix(root.path.as_str())?;
    if rest.is_empty() {
        return Some(root);
    }
    let rel = rest.strip_prefix('.')?;
    root.find(rel)
}

pub(super) fn parent_at<'d>(root: &'d Node, node_path: &str) -> Option<&'d Node> {
    let rest = node_path
        .strip_prefix(root.path.as_str())?
        .strip_prefix('.')?;
    match rest.rsplit_once('.') {
        Some((parent, _)) => root.find(parent),
        None => Some(root),
    }
}

fn is_toothed(root: &Node, node_path: &str) -> bool {
    let mut current = node_at(root, node_path);
    while let Some(node) = current {
        if node.hint("cad", "kind").and_then(Value::text) == Some("toothed") {
            return true;
        }
        if node.path == root.path {
            break;
        }
        current = parent_at(root, &node.path);
    }
    false
}

fn fact_fit<'d>(node: &'d Node, name: &str) -> Option<&'d str> {
    clean_fit(node.fact(name).and_then(Value::text))
}

fn declared_fit<'d>(node: &'d Node, name: &str, kind: SeatKind) -> Option<&'d str> {
    let size = node.fact(name).and_then(Value::number);
    let direct = size.and_then(|q| clean_fit(q.fit.as_deref()));
    let tol = node
        .hint("cad", "tolerances")
        .and_then(|record| record.field(name))
        .and_then(Value::text);
    direct.or_else(|| clean_fit(tol)).or_else(|| {
        if kind != SeatKind::Hole {
            return None;
        }
        fact_fit(node, "bore_fit").or_else(|| fact_fit(node, "outer_fit"))
    })
}

fn span_along(target: &Seat<'_>, from: V3, way: V3, (low, high): (f64, f64)) -> (f64, f64) {
    let a = (from + way * low - target.from).dot(target.way);
    let b = (from + way * high - target.from).dot(target.way);
    (a.min(b), a.max(b))
}

fn interval_overlaps(used: &[(f64, f64)], (lo, hi): (f64, f64)) -> bool {
    let (lo, hi) = (lo.min(hi), lo.max(hi));
    used.iter()
        .any(|&(u_lo, u_hi)| lo < u_hi - NEAR && u_lo < hi - NEAR)
}

fn lined<'d>(root: &'d Node, node: &Node, r: f64) -> Option<&'d str> {
    let parent = parent_at(root, &node.path)?;
    let size = parent.fact("bore").and_then(Value::number)?;
    if r <= 1e-6 || (size.base / 2.0 - r).abs() > 1e-6 {
        return None;
    }
    clean_fit(size.fit.as_deref()).or_else(|| fact_fit(parent, "bore_fit"))
}

fn seats<'d>(root: &'d Node, bodies: &[Body]) -> Vec<Seat<'d>> {
    let mut out = Vec::new();
    for (body, own) in bodies.iter().enumerate() {
        for leaf in &own.leaves {
            let Shape::Turn { outline, sweep } = &leaf.shape else {
                continue;
            };
            let Some(node) = node_at(root, &leaf.path).filter(|_| *sweep >= TAU) else {
                continue;
            };
            let (low, high) = outline.bounds();
            let long = high.0 - low.0;
            let from = leaf.pose.apply(V3::X * low.0);
            let mut pushed = false;
            for (name, kind) in [
                (
                    "d",
                    if leaf.cut {
                        SeatKind::Hole
                    } else {
                        SeatKind::Pin
                    },
                ),
                ("bore", SeatKind::Hole),
            ] {
                let size = node.fact(name).and_then(Value::number);
                let Some(size) = size.filter(|size| size.base > 1e-6) else {
                    continue;
                };
                out.push(Seat {
                    body,
                    kind,
                    from,
                    way: leaf.pose.x,
                    long,
                    r: size.base / 2.0,
                    fit: declared_fit(node, name, kind),
                    path: &node.path,
                });
                pushed = true;
            }
            if let Some(fit) = lined(root, node, low.1).filter(|_| !pushed && !leaf.cut) {
                out.push(Seat {
                    body,
                    kind: SeatKind::Hole,
                    from,
                    way: leaf.pose.x,
                    long,
                    r: low.1,
                    fit: Some(fit),
                    path: &node.path,
                });
            }
            if !pushed && leaf.cut && high.1 > 1e-6 && long > 1e-6 {
                let fit = fact_fit(node, "bore_fit")
                    .or_else(|| fact_fit(node, "outer_fit"))
                    .or_else(|| {
                        clean_fit(
                            node.hint("cad", "tolerances")
                                .and_then(|r| r.field("d"))
                                .and_then(Value::text),
                        )
                    });
                out.push(Seat {
                    body,
                    kind: SeatKind::Hole,
                    from,
                    way: leaf.pose.x,
                    long,
                    r: high.1,
                    fit,
                    path: &node.path,
                });
            }
        }
    }
    out
}

fn met<'a>(
    seat: &Seat<'_>,
    own: &'a Body,
    other: &'a Body,
    (own_near, other_near): (&mut Vec<&'a Leaf>, &mut Vec<&'a Leaf>),
) -> Option<(f64, f64)> {
    let side = seat.way.normal();
    let third = seat.way.cross(side);
    let sign = if seat.kind == SeatKind::Hole {
        -1.0
    } else {
        1.0
    };
    let reach = seat.r + SIDE + 1e-3;
    let end = seat.from + seat.way * seat.long;
    let pad = V3::new(reach, reach, reach);
    let zone = Box3 {
        low: V3::new(
            seat.from.x.min(end.x),
            seat.from.y.min(end.y),
            seat.from.z.min(end.z),
        ) - pad,
        high: V3::new(
            seat.from.x.max(end.x),
            seat.from.y.max(end.y),
            seat.from.z.max(end.z),
        ) + pad,
    };
    own_near.clear();
    own_near.extend(
        own.leaves
            .iter()
            .filter(|leaf| leaf.bounds.meets(&zone, 0.0)),
    );
    other_near.clear();
    other_near.extend(
        other
            .leaves
            .iter()
            .filter(|leaf| leaf.bounds.meets(&zone, 0.0)),
    );
    let held = |leaves: &[&Leaf], p: V3| {
        let mut inside = false;
        for leaf in leaves {
            if (leaf.cut || !inside) && leaf.contains(p) {
                if leaf.cut {
                    return false;
                }
                inside = true;
            }
        }
        inside
    };
    let even = |step: u32, count: u32| (f64::from(step) + 0.5) / f64::from(count);
    let mut found: Option<(f64, f64)> = None;
    for step in 0..STEPS {
        let x = seat.long * even(step, STEPS);
        let at = seat.from + seat.way * x;
        let mut count = 0_u32;
        for turn in 0..TURNS {
            let (sin, cos) = (TAU * even(turn, TURNS)).sin_cos();
            let out = side * cos + third * sin;
            if held(other_near, at + out * (seat.r + sign * SIDE))
                && held(own_near, at + out * (seat.r - sign * SIDE))
            {
                count += 1;
                if count * 8 >= 3 * 16 {
                    found = Some(found.map_or((x, x), |(low, _)| (low, x)));
                    break;
                }
            }
        }
    }
    let half = seat.long / f64::from(2 * STEPS);
    found.map(|(low, high)| (low - half, high + half))
}

fn paired(a: &Seat<'_>, b: &Seat<'_>) -> bool {
    let apart = b.from - a.from;
    let off = apart - a.way * a.way.dot(apart);
    a.way.cross(b.way).size() < 1e-6
        && off.size() < NEAR
        && (a.r - b.r).abs() < NEAR
        && spans_overlap((a.from, a.way, a.long), (b.from, b.way, b.long))
}

fn round_mate(
    seat: &Seat<'_>,
    (low, high): (f64, f64),
    fit: &str,
    hole: Option<&str>,
    written: &Written,
) -> Mate {
    let number = written.number(&Quantity::length(2.0 * seat.r));
    Mate::Round {
        from: seat.from + seat.way * low,
        to: seat.from + seat.way * high,
        r: seat.r,
        label: format!("\u{2300}{number} {fit}"),
        path: seat.path.to_owned(),
        hole: hole.map(str::to_owned),
    }
}

fn format_class(hole: Option<&str>, pin: Option<&str>) -> Option<String> {
    match pair::fit(hole, pin) {
        Some((hole, Some(pin))) => Some(format!("{hole}/{pin}")),
        Some((fit, None)) => Some(fit.to_owned()),
        None => None,
    }
}

fn pairs(root: &Node, bodies: &[Body], written: &Written) -> Vec<Mate> {
    let seats = seats(root, bodies);
    let body_bounds: Vec<Option<Box3>> = bodies.iter().map(Body::bounds).collect();
    let ring_idx = ring::RingIndex::build(root, bodies);
    let mut seats_by_body: Vec<Vec<usize>> = vec![Vec::new(); bodies.len()];
    let mut rad_bodies = RadBodies::new();
    for (idx, seat) in seats.iter().enumerate() {
        if let Some(bucket) = seats_by_body.get_mut(seat.body) {
            bucket.push(idx);
        }
        rad_bodies.insert(seat.body, seat.r);
    }
    for (body, r) in ring_idx.body_radii() {
        rad_bodies.insert(body, r);
    }
    rad_bodies.finish();
    let mut used: Vec<Vec<(f64, f64)>> = vec![Vec::new(); seats.len()];
    let mut out = Vec::new();
    let mut own_near = Vec::new();
    let mut other_near = Vec::new();
    let mut cands = Vec::new();
    for kind in [SeatKind::Pin, SeatKind::Hole] {
        for (index, seat) in seats
            .iter()
            .enumerate()
            .filter(|(_, seat)| seat.kind == kind)
        {
            let (Some(own), Some(Some(own_bounds))) =
                (bodies.get(seat.body), body_bounds.get(seat.body))
            else {
                continue;
            };
            rad_bodies.fill(seat.r, &mut cands);
            let mut matched = false;
            for &other in &cands {
                if other == seat.body {
                    continue;
                }
                let (Some(body), Some(Some(other_bounds))) =
                    (bodies.get(other), body_bounds.get(other))
                else {
                    continue;
                };
                if !own_bounds.meets(other_bounds, SIDE) {
                    continue;
                }
                let target_kind = match kind {
                    SeatKind::Pin => SeatKind::Hole,
                    SeatKind::Hole => SeatKind::Pin,
                };
                let mate = seats_by_body.get(other).and_then(|indices| {
                    indices.iter().copied().find_map(|at| {
                        let found = seats.get(at)?;
                        (found.kind == target_kind && paired(seat, found)).then_some((at, found))
                    })
                });
                let their = mate.and_then(|(_, mate)| mate.fit);
                let shut = mate.map(|(_, mate)| mate.path);
                let ring = if mate.is_none() {
                    ring_idx.match_seat(other, seat)
                } else {
                    None
                };
                let (hole_fit, pin_fit) = match kind {
                    SeatKind::Pin => (their, seat.fit.or(ring)),
                    SeatKind::Hole => (seat.fit.or(ring), their),
                };
                if mate.is_none() && ring.is_none() {
                    continue;
                }
                let Some(fit) = format_class(hole_fit, pin_fit) else {
                    continue;
                };
                let Some(ends) = met(seat, own, body, (&mut own_near, &mut other_near)) else {
                    continue;
                };
                let self_busy = used
                    .get(index)
                    .is_some_and(|spans| interval_overlaps(spans, ends));
                let mate_busy = mate.is_some_and(|(at, other_seat)| {
                    let span = span_along(other_seat, seat.from, seat.way, ends);
                    used.get(at)
                        .is_some_and(|spans| interval_overlaps(spans, span))
                });
                if self_busy || mate_busy {
                    continue;
                }
                if let Some((at, other_seat)) = mate {
                    let span = span_along(other_seat, seat.from, seat.way, ends);
                    if let Some(spans) = used.get_mut(at) {
                        spans.push(span);
                    }
                }
                if let Some(spans) = used.get_mut(index) {
                    spans.push(ends);
                }
                matched = true;
                out.push(round_mate(seat, ends, &fit, shut, written));
            }
            if kind == SeatKind::Hole
                && !matched
                && used.get(index).is_none_or(Vec::is_empty)
                && !is_toothed(root, seat.path)
                && let Some(fit) = format_class(seat.fit, None)
            {
                out.push(round_mate(seat, (0.0, seat.long), &fit, None, written));
            }
        }
    }
    ring_idx.append_unmated(written, &mut out);
    out.extend(
        key::mates(root, bodies, written)
            .into_iter()
            .map(Mate::Slot),
    );
    out
}

pub(super) fn fits(
    root: &Node,
    bodies: &[Body],
    only: Option<&[&str]>,
    written: &Written,
) -> (Vec<Size>, Owners) {
    let limits = root.hint("cad", "limits").and_then(Value::flag) == Some(true);
    if !limits && only.is_some_and(|names| !names.contains(&"fits")) {
        return (Vec::new(), Vec::new());
    }
    let found = pairs(root, bodies, written);
    let mut kept: Vec<Mate> = Vec::new();
    let mut site_paths: Vec<Vec<String>> = Vec::new();
    let mut site_by_label: FxMap<String, Vec<usize>> = FxMap::default();
    let mut owners = OwnerTable::new();
    for mate in found {
        let label = mate.label().to_owned();
        owners.record(&label, std::iter::once(mate.path()).chain(mate.other()));
        let hit = site_by_label.get(&label).and_then(|bucket| {
            bucket
                .iter()
                .copied()
                .find(|&pos| kept.get(pos).is_some_and(|known| known.same_site(&mate)))
        });
        if let Some(pos) = hit {
            if let Some(paths) = site_paths.get_mut(pos) {
                for path in std::iter::once(mate.path()).chain(mate.other()) {
                    if !paths.iter().any(|known| known == path) {
                        paths.push(path.to_owned());
                    }
                }
            }
        } else {
            let pos = kept.len();
            site_paths.push(
                std::iter::once(mate.path())
                    .chain(mate.other())
                    .map(str::to_owned)
                    .collect(),
            );
            kept.push(mate);
            site_by_label.entry(label).or_default().push(pos);
        }
    }
    let mut combined = CombinedIndex::new();
    for (idx, mate) in kept.iter().enumerate() {
        if let Mate::Round {
            from, to, r, label, ..
        } = mate
        {
            combined.push(idx, (*from, *to, *r), label);
        }
    }
    let mut drop_flag = vec![false; kept.len()];
    if !combined.is_empty() {
        for (idx, mate) in kept.iter().enumerate() {
            let Mate::Round {
                from, to, r, label, ..
            } = mate
            else {
                continue;
            };
            if let Some(cover_idx) = combined.first_cover((*from, *to, *r), label) {
                if let Some(flag) = drop_flag.get_mut(idx) {
                    *flag = true;
                }
                if let (Some(paths), Some(cover)) = (site_paths.get(idx), kept.get(cover_idx)) {
                    owners.record(cover.label(), paths.iter().map(String::as_str));
                }
            }
        }
    }
    let mut flags = drop_flag.into_iter();
    kept.retain(|_| !flags.next().unwrap_or(false));
    (
        kept.into_iter().map(Mate::into_size).collect(),
        owners.owners,
    )
}

pub(super) fn axes(fits: &[Size]) -> Vec<(V3, V3)> {
    let axis = |size: &Size| match size {
        Size::Round { from, to, .. } => Some((*from, (*to - *from).unit())),
        _ => None,
    };
    fits.iter().filter_map(axis).collect()
}

#[cfg(test)]
#[path = "mate.test.rs"]
mod tests;

#[cfg(test)]
#[path = "mate/cover.test.rs"]
mod cover;
