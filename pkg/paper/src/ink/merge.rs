use std::f64::consts::TAU;

use crate::ink::flat::{Box2, Ink, P2, Path2, Stroke, bows};
use crate::ink::paper::Item;
use crate::ink::weld::weld;

const NEAR: f64 = 1e-3;
const COVER: f64 = 0.03;
const TWIN: f64 = 0.3;
const SPECK: f64 = 2.0;
const LEAST: f64 = 2.0;

fn union(mut spans: Vec<(f64, f64)>, gap: f64) -> Vec<(f64, f64)> {
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out: Vec<(f64, f64)> = Vec::new();
    for (a, b) in spans {
        match out.last_mut() {
            Some(last) if a <= last.1 + gap => last.1 = last.1.max(b),
            _ => out.push((a, b)),
        }
    }
    out
}

fn minus(spans: Vec<(f64, f64)>, taken: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let mut left = spans;
    for &(from, to) in taken {
        left = left
            .into_iter()
            .flat_map(|(a, b)| [(a, b.min(from)), (a.max(to), b)])
            .filter(|(a, b)| b - a > NEAR)
            .collect();
    }
    left
}

fn laid(items: &[Item], own: usize, (a, b): (P2, P2)) -> Vec<(f64, f64)> {
    let way = a.way(b);
    let long = a.to(b);
    let span = |(p, q): (P2, P2)| {
        let local = |p: P2| {
            let off = P2::new(p.x - a.x, p.y - a.y);
            (off.dot(way), off.dot(way.left()).abs())
        };
        let ((from, up), (to, down)) = (local(p), local(q));
        let (from, to) = (from.min(to), from.max(to));
        (up < COVER && down < COVER && to > NEAR && from < long - NEAR).then_some((from, to))
    };
    let mut out = Vec::new();
    for (index, item) in items.iter().enumerate() {
        match item {
            Item::Dim(dim) => out.extend(dim.lines().into_iter().filter_map(span)),
            Item::Stroke(Stroke {
                ink,
                path: Path2::Line(p, q),
            }) if index != own => {
                let first = p.to(*q) > long + NEAR || (p.to(*q) > long - NEAR && index < own);
                if *ink == Ink::Outline || (*ink == Ink::Center && first) {
                    out.extend(span((*p, *q)));
                }
            }
            _ => {}
        }
    }
    out
}

pub(crate) fn once(items: &mut Vec<Item>) {
    let mut out = Vec::with_capacity(items.len());
    for (index, item) in items.iter().enumerate() {
        let Item::Stroke(Stroke {
            ink: Ink::Center,
            path: Path2::Line(a, b),
        }) = item
        else {
            out.push(item.clone());
            continue;
        };
        let taken = laid(items, index, (*a, *b));
        if taken.is_empty() {
            out.push(item.clone());
            continue;
        }
        let way = a.way(*b);
        let left = minus(vec![(0.0, a.to(*b))], &taken);
        out.extend(left.into_iter().filter(|(from, to)| to - from > LEAST).map(|(from, to)| {
            Item::Stroke(Stroke {
                ink: Ink::Center,
                path: Path2::Line(a.along(way, from), a.along(way, to)),
            })
        }));
    }
    *items = out;
}

struct Row {
    at: P2,
    way: P2,
    seen: Vec<(f64, f64)>,
    hidden: Vec<(f64, f64)>,
}

struct Ring {
    center: P2,
    radius: f64,
    seen: Vec<(f64, f64)>,
    hidden: Vec<(f64, f64)>,
}

fn lines(rows: &mut Vec<Row>, a: P2, b: P2, ink: Ink) {
    if a.to(b) <= NEAR {
        return;
    }
    let way = a.way(b);
    let found = rows.iter_mut().find(|row| {
        let off = |p: P2| {
            P2::new(p.x - row.at.x, p.y - row.at.y)
                .dot(row.way.left())
                .abs()
        };
        off(a) < NEAR && off(b) < NEAR
    });
    let row = match found {
        Some(row) => row,
        None => {
            rows.push(Row {
                at: a,
                way,
                seen: Vec::new(),
                hidden: Vec::new(),
            });
            let Some(row) = rows.last_mut() else { return };
            row
        }
    };
    let along = |p: P2| P2::new(p.x - row.at.x, p.y - row.at.y).dot(row.way);
    let (s, t) = (along(a), along(b));
    let span = (s.min(t), s.max(t));
    if ink == Ink::Outline {
        row.seen.push(span);
    } else {
        row.hidden.push(span);
    }
}

fn arcs(rings: &mut Vec<Ring>, (center, radius): (P2, f64), from: f64, sweep: f64, ink: Ink) {
    if radius <= NEAR || sweep.abs() * radius <= NEAR {
        return;
    }
    let found = rings
        .iter_mut()
        .find(|ring| ring.center.to(center) < NEAR && (ring.radius - radius).abs() < NEAR);
    let ring = match found {
        Some(ring) => ring,
        None => {
            rings.push(Ring {
                center,
                radius,
                seen: Vec::new(),
                hidden: Vec::new(),
            });
            let Some(ring) = rings.last_mut() else { return };
            ring
        }
    };
    let start = if sweep < 0.0 { from + sweep } else { from }.rem_euclid(TAU);
    let end = start + sweep.abs();
    let list = if ink == Ink::Outline {
        &mut ring.seen
    } else {
        &mut ring.hidden
    };
    if end > TAU {
        list.push((start, TAU));
        list.push((0.0, end - TAU));
    } else {
        list.push((start, end));
    }
}

fn close(mut spans: Vec<(f64, f64)>, gap: f64) -> Vec<(f64, f64)> {
    if let (Some(first), Some(last)) = (spans.first().copied(), spans.last().copied())
        && spans.len() > 1
        && first.0 < gap
        && last.1 > TAU - gap
    {
        spans.pop();
        if let Some(span) = spans.first_mut() {
            span.0 = last.0 - TAU;
        }
    }
    spans
}

pub(crate) fn path_bounds(path: &Path2, pad: f64) -> Option<Box2> {
    let raw = match path {
        Path2::Line(a, b) => Some(Box2 {
            low: P2::new(a.x.min(b.x), a.y.min(b.y)),
            high: P2::new(a.x.max(b.x), a.y.max(b.y)),
        }),
        Path2::Arc { center, radius, .. } => {
            let r = radius.abs();
            Some(Box2 {
                low: P2::new(center.x - r, center.y - r),
                high: P2::new(center.x + r, center.y + r),
            })
        }
        Path2::Poly(points) => Box2::around(points.iter().copied()),
        Path2::Ellipse {
            center,
            major,
            ratio,
            ..
        } => {
            let r = major.x.hypot(major.y) * ratio.abs().max(1.0);
            Some(Box2 {
                low: P2::new(center.x - r, center.y - r),
                high: P2::new(center.x + r, center.y + r),
            })
        }
        Path2::Bend(points) => bows(points)
            .filter_map(|piece| path_bounds(&piece, 0.0))
            .reduce(Box2::joined),
    }?;
    Some(Box2 {
        low: P2::new(raw.low.x - pad, raw.low.y - pad),
        high: P2::new(raw.high.x + pad, raw.high.y + pad),
    })
}

fn covered(path: &Path2, kept: &[(Stroke, Option<Box2>)], ink: Ink) -> bool {
    let reach = if ink == Ink::Hidden { TWIN } else { COVER };
    let under = |p: P2| {
        kept.iter()
            .filter(|(stroke, box2)| {
                (stroke.ink == Ink::Outline || stroke.ink == ink) && box2.is_none_or(|b| b.holds(p))
            })
            .any(|(stroke, _)| within(&stroke.path, p, reach))
    };
    match path {
        Path2::Poly(points) if points.len() > 12 => points.iter().all(|p| under(*p)),
        _ => (0..=12).all(|step| under(path.at(f64::from(step) / 12.0))),
    }
}

pub(crate) fn runs_on(path: &Path2, stroke: &Path2) -> bool {
    match (path, stroke) {
        (Path2::Line(a, b), Path2::Line(p, q)) if a.to(*b) < COVER => {
            p.to(*q) > COVER && near(stroke, *a)
        }
        (Path2::Line(a, b), Path2::Line(p, q)) => {
            a.way(*b).dot(p.way(*q).left()).abs() < 1e-3 && near(path, stroke.at(0.5))
        }
        (
            Path2::Arc { center, radius, .. },
            Path2::Arc {
                center: at,
                radius: r,
                ..
            },
        ) => center.to(*at) < COVER && (radius - r).abs() < COVER && near(path, stroke.at(0.5)),
        _ => false,
    }
}

pub(crate) fn near(path: &Path2, p: P2) -> bool {
    within(path, p, COVER)
}

pub(crate) fn within(path: &Path2, p: P2, reach: f64) -> bool {
    let segment = |a: P2, b: P2| {
        let size = a.to(b).max(1e-12);
        let t = (P2::new(p.x - a.x, p.y - a.y).dot(a.way(b)) / size).clamp(0.0, 1.0);
        a.mix(b, t).to(p) < reach
    };
    match path {
        Path2::Line(a, b) => segment(*a, *b),
        Path2::Arc {
            center,
            radius,
            from,
            sweep,
        } => {
            let angle = (p.y - center.y).atan2(p.x - center.x);
            let start = if *sweep < 0.0 { from + sweep } else { *from };
            let slack = reach / radius.max(1e-9);
            (center.to(p) - radius).abs() < reach
                && (angle - start + slack).rem_euclid(TAU) <= sweep.abs() + 2.0 * slack
        }
        Path2::Poly(points) => points.windows(2).any(|pair| match *pair {
            [a, b] => segment(a, b),
            _ => false,
        }),
        Path2::Ellipse { .. } | Path2::Bend(_) => (0..64).any(|step| {
            segment(
                path.at(f64::from(step) / 64.0),
                path.at(f64::from(step + 1) / 64.0),
            )
        }),
    }
}

pub(crate) fn merge(strokes: &[Stroke]) -> Vec<Stroke> {
    let mut rows = Vec::new();
    let mut rings = Vec::new();
    let mut polys: Vec<&Stroke> = Vec::new();
    for stroke in strokes {
        match &stroke.path {
            Path2::Line(a, b) => lines(&mut rows, *a, *b, stroke.ink),
            Path2::Arc {
                center,
                radius,
                from,
                sweep,
            } => arcs(&mut rings, (*center, *radius), *from, *sweep, stroke.ink),
            Path2::Ellipse { .. } | Path2::Bend(_) | Path2::Poly(_) => polys.push(stroke),
        }
    }
    let mut out = Vec::new();
    for row in rows {
        let seen = union(row.seen, NEAR);
        let hidden = minus(union(row.hidden, NEAR), &seen);
        for (ink, spans) in [(Ink::Outline, seen), (Ink::Hidden, hidden)] {
            out.extend(
                spans
                    .into_iter()
                    .filter(|(a, b)| b - a > NEAR)
                    .map(|(a, b)| Stroke {
                        ink,
                        path: Path2::Line(row.at.along(row.way, a), row.at.along(row.way, b)),
                    }),
            );
        }
    }
    for ring in rings {
        let gap = NEAR / ring.radius.max(NEAR);
        let seen = union(ring.seen, gap);
        let hidden = close(minus(union(ring.hidden, gap), &seen), gap);
        for (ink, spans) in [(Ink::Outline, close(seen, gap)), (Ink::Hidden, hidden)] {
            out.extend(
                spans
                    .into_iter()
                    .filter(|(a, b)| b - a > gap)
                    .map(|(a, b)| Stroke {
                        ink,
                        path: Path2::Arc {
                            center: ring.center,
                            radius: ring.radius,
                            from: a,
                            sweep: if b - a > TAU - 2.0 * gap { TAU } else { b - a },
                        },
                    }),
            );
        }
    }
    polys.sort_by(|a, b| {
        (a.ink != Ink::Outline)
            .cmp(&(b.ink != Ink::Outline))
            .then(b.path.length().total_cmp(&a.path.length()))
    });
    let mut kept_boxes: Vec<(Stroke, Option<Box2>)> = out
        .into_iter()
        .map(|stroke| {
            let b = path_bounds(&stroke.path, TWIN);
            (stroke, b)
        })
        .collect();
    for stroke in polys {
        if stroke.path.length() > NEAR && !covered(&stroke.path, &kept_boxes, stroke.ink) {
            let b = path_bounds(&stroke.path, TWIN);
            kept_boxes.push((stroke.clone(), b));
        }
    }
    let mut out: Vec<Stroke> = kept_boxes.into_iter().map(|(s, _)| s).collect();
    weld(&mut out);
    let loose = |stroke: &Stroke| {
        let small = |stroke: &Stroke| stroke.path.length() < SPECK;
        let ends = [stroke.path.at(0.0), stroke.path.at(1.0)];
        let meets = |other: &Stroke| ends.iter().any(|end| within(&other.path, *end, TWIN));
        stroke.ink == Ink::Hidden && small(stroke) && !out.iter().any(|other| !small(other) && meets(other))
    };
    let specks: Vec<bool> = out.iter().map(loose).collect();
    let mut specks = specks.into_iter();
    out.retain(|_| specks.next() != Some(true));
    out
}
