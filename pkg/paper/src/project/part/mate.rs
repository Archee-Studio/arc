mod class;
mod key;
mod pair;
mod ring;
mod sort;
mod tail;

use std::f64::consts::TAU;

use arc_machine::{Node, Quantity, Value};
use arc_kernel::solid::{Body, Box3, Shape, V3};

pub(crate) use crate::project::part::mate::class::{is_fit_class, prune_covered_rounds};
use crate::project::part::mate::sort::Sort;
pub(crate) use crate::project::part::mate::tail::{Tail, tails};

use crate::layout::marks::{Size, Written};
pub(crate) use crate::layout::table::ledger::Owners;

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
        kind: (usize, bool),
        main: bool,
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
                kind,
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
                kind,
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

fn covered_by_combined(candidate: &Mate, all: &[Mate]) -> Option<usize> {
    let Mate::Round {
        from,
        to,
        r,
        label,
        kind: (_, false),
        ..
    } = candidate
    else {
        return None;
    };
    if !matches!(
        class::parse_fit_label(label),
        Some(class::FitLabel::Single { .. })
    ) {
        return None;
    }
    all.iter().position(|other| match other {
        Mate::Round {
            from: of,
            to: ot,
            r: or,
            label: olabel,
            ..
        } => {
            (*or - *r).abs() < NEAR
                && class::fit_covers(olabel, label)
                && class::coaxial_covered((*of, *ot), (*from, *to), *r)
        }
        Mate::Slot(_) => false,
    })
}

fn clean_fit(text: Option<&str>) -> Option<&str> {
    text.map(str::trim).filter(|s| !s.is_empty())
}

pub(crate) fn node_at<'d>(root: &'d Node, leaf_path: &str) -> Option<&'d Node> {
    let path = leaf_path.split('#').next().unwrap_or("");
    let rest = path.strip_prefix(root.path.as_str())?;
    if rest.is_empty() {
        return Some(root);
    }
    let rel = rest.strip_prefix('.')?;
    root.find(rel)
}

pub(crate) fn parent_at<'d>(root: &'d Node, node_path: &str) -> Option<&'d Node> {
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

fn met(seat: &Seat<'_>, own: &Body, other: &Body) -> Option<(f64, f64)> {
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
    let box_min = V3::new(
        seat.from.x.min(end.x),
        seat.from.y.min(end.y),
        seat.from.z.min(end.z),
    ) - pad;
    let box_max = V3::new(
        seat.from.x.max(end.x),
        seat.from.y.max(end.y),
        seat.from.z.max(end.z),
    ) + pad;
    let zone = Box3 {
        low: box_min,
        high: box_max,
    };
    let own_near: Vec<_> = own
        .leaves
        .iter()
        .filter(|leaf| leaf.bounds.meets(&zone, 0.0))
        .collect();
    let other_near: Vec<_> = other
        .leaves
        .iter()
        .filter(|leaf| leaf.bounds.meets(&zone, 0.0))
        .collect();
    let held = |leaves: &[&arc_kernel::solid::Leaf], p: V3| {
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
            if held(&other_near, at + out * (seat.r + sign * SIDE))
                && held(&own_near, at + out * (seat.r - sign * SIDE))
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
    (kind, main): ((usize, bool), bool),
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
        kind,
        main,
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
    let sort = Sort::new(root, bodies);
    let mut seats_by_body: Vec<Vec<usize>> = vec![Vec::new(); bodies.len()];
    for (idx, seat) in seats.iter().enumerate() {
        if let Some(bucket) = seats_by_body.get_mut(seat.body) {
            bucket.push(idx);
        }
    }
    let mut used: Vec<Vec<(f64, f64)>> = vec![Vec::new(); seats.len()];
    let mut out = Vec::new();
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
            let mut matched = false;
            for (other, body) in bodies.iter().enumerate().filter(|(at, _)| *at != seat.body) {
                let Some(Some(other_bounds)) = body_bounds.get(other) else {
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
                    ring::ring_fit(root, body, seat)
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
                let Some(ends) = met(seat, own, body) else {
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
                let sorted = sort.of(seat.body, other, (seat.kind, ring.is_some()));
                out.push(round_mate(seat, ends, &fit, shut, sorted, written));
            }
            if kind == SeatKind::Hole
                && !matched
                && used.get(index).is_none_or(Vec::is_empty)
                && !is_toothed(root, seat.path)
                && let Some(fit) = format_class(seat.fit, None)
            {
                let sorted = ((sort.kind(seat.body), false), true);
                out.push(round_mate(seat, (0.0, seat.long), &fit, None, sorted, written));
            }
        }
    }
    ring::append_unmated(root, bodies, written, &sort, &mut out);
    out.extend(
        key::mates(root, bodies, written)
            .into_iter()
            .map(Mate::Slot),
    );
    out
}

pub(crate) fn fits(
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
    let mut owners: Owners = Vec::new();
    for mate in found {
        let at = match owners.iter().position(|(label, _)| label == mate.label()) {
            Some(at) => at,
            None => {
                owners.push((mate.label().to_owned(), Vec::new()));
                owners.len() - 1
            }
        };
        if let Some((_, paths)) = owners.get_mut(at) {
            for path in std::iter::once(mate.path()).chain(mate.other()) {
                if !paths.iter().any(|known| known == path) {
                    paths.push(path.to_owned());
                }
            }
        }
        if let Some(pos) = kept.iter().position(|known| known.same_site(&mate)) {
            if let Some(paths) = site_paths.get_mut(pos) {
                for path in std::iter::once(mate.path()).chain(mate.other()) {
                    if !paths.iter().any(|known| known == path) {
                        paths.push(path.to_owned());
                    }
                }
            }
        } else {
            site_paths.push(
                std::iter::once(mate.path())
                    .chain(mate.other())
                    .map(str::to_owned)
                    .collect(),
            );
            kept.push(mate);
        }
    }
    let mut dropped = Vec::new();
    for (idx, mate) in kept.iter().enumerate() {
        if let Some(cover_idx) = covered_by_combined(mate, &kept) {
            dropped.push((idx, cover_idx));
        }
    }
    for &(idx, cover_idx) in &dropped {
        if let (Some(paths), Some(combined)) = (site_paths.get(idx), kept.get(cover_idx)) {
            let cover_label = combined.label();
            if let Some((_, owner_paths)) =
                owners.iter_mut().find(|(label, _)| label == cover_label)
            {
                for path in paths {
                    if !owner_paths.iter().any(|known| known == path) {
                        owner_paths.push(path.clone());
                    }
                }
            }
        }
    }
    for (idx, _) in dropped.into_iter().rev() {
        kept.remove(idx);
    }
    let aside = sort::aside(&kept);
    let kept = kept.into_iter().zip(aside);
    let kept = kept.filter(|own| !own.1).map(|own| own.0.into_size());
    (kept.collect(), owners)
}

pub(crate) fn axes(fits: &[Size]) -> Vec<(V3, V3)> {
    let axis = |size: &Size| match size {
        Size::Round { from, to, .. } => Some((*from, (*to - *from).unit())),
        _ => None,
    };
    fits.iter().filter_map(axis).collect()
}
