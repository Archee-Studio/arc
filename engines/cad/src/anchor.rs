use std::f64::consts::{FRAC_PI_2, TAU};

use crate::flat::{Box2, Ink, P2, Path2, Stroke};
use crate::paper::{Dim, Item};

const ALONG: f64 = 2e-3;
const REACH: f64 = 10.0;
const SPAN_REACH: f64 = 20.0;
const BAND_PAD: f64 = 1.0;

fn ends(path: &Path2, out: &mut Vec<P2>) {
    match path {
        Path2::Arc {
            center,
            radius,
            from,
            sweep,
        } => {
            out.push(*center);
            if !path.closed() {
                out.extend([path.at(0.0), path.at(1.0)]);
            }
            let start = if *sweep < 0.0 { from + sweep } else { *from };
            for (quarter, x, y) in [
                (0.0, 1.0, 0.0),
                (1.0, 0.0, 1.0),
                (2.0, -1.0, 0.0),
                (3.0, 0.0, -1.0),
            ] {
                if (quarter * FRAC_PI_2 - start).rem_euclid(TAU) <= sweep.abs() {
                    out.push(center.shift(radius * x, radius * y));
                }
            }
        }
        _ => out.extend([path.at(0.0), path.at(1.0)]),
    }
}

fn closest(dim: &Dim, spots: &[P2], p: P2) -> Option<(f64, P2)> {
    let way = P2::new(dim.turn.cos(), dim.turn.sin());
    let across = way.left();
    let less = |a: P2, b: P2| P2::new(a.x - b.x, a.y - b.y);
    spots
        .iter()
        .filter(|spot| less(**spot, p).dot(way).abs() < ALONG)
        .map(|spot| {
            let by = less(*spot, p);
            (
                by.dot(across).abs(),
                less(dim.line, *spot).dot(across).abs(),
                *spot,
            )
        })
        .reduce(|a, b| {
            if b.0 < a.0 - ALONG || ((b.0 - a.0).abs() <= ALONG && b.1 < a.1) {
                b
            } else {
                a
            }
        })
        .map(|(away, _, spot)| (away, spot))
}

pub(crate) fn hold(dim: &Dim, spots: &[P2], p: P2) -> P2 {
    closest(dim, spots, p)
        .filter(|(away, _)| *away <= REACH)
        .map_or(p, |(_, spot)| spot)
}

pub(crate) fn nearest_in(dim: &Dim, spots: &[P2], p: P2, around: Box2, orig: P2) -> P2 {
    let way = P2::new(dim.turn.cos(), dim.turn.sin());
    let across = way.left();
    let less = |a: P2, b: P2| P2::new(a.x - b.x, a.y - b.y);
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for corner in [
        around.low,
        P2::new(around.high.x, around.low.y),
        around.high,
        P2::new(around.low.x, around.high.y),
    ] {
        let v = corner.dot(across);
        lo = lo.min(v);
        hi = hi.max(v);
    }
    let best = spots
        .iter()
        .filter(|spot| {
            let s = spot.dot(across);
            less(**spot, p).dot(way).abs() < ALONG && s >= lo - BAND_PAD && s <= hi + BAND_PAD
        })
        .map(|spot| {
            (
                less(dim.line, *spot).dot(across).abs(),
                less(*spot, orig).dot(across).abs(),
                *spot,
            )
        })
        .reduce(|a, b| {
            if b.0 < a.0 - ALONG || ((b.0 - a.0).abs() <= ALONG && b.1 < a.1) {
                b
            } else {
                a
            }
        });
    best.map(|(_, _, spot)| spot)
        .or_else(|| {
            closest(dim, spots, p)
                .filter(|(away, _)| *away <= SPAN_REACH)
                .map(|(_, spot)| spot)
        })
        .or_else(|| {
            closest(dim, spots, orig)
                .filter(|(away, _)| *away <= SPAN_REACH)
                .map(|(_, spot)| spot)
        })
        .unwrap_or(orig)
}

pub(crate) fn pin_dim(dim: &mut Dim, spots: &[P2], around: Box2, (a, b): (P2, P2)) {
    let (orig_a, orig_b) = if dim.turn.abs() < 1e-6 {
        if a.x <= b.x { (a, b) } else { (b, a) }
    } else if (dim.turn - FRAC_PI_2).abs() < 1e-6 {
        if a.y <= b.y { (a, b) } else { (b, a) }
    } else {
        (a, b)
    };
    dim.a = nearest_in(dim, spots, dim.a, around, orig_a);
    dim.b = nearest_in(dim, spots, dim.b, around, orig_b);
}

pub(crate) fn stroke_spots(strokes: &[Stroke]) -> Vec<P2> {
    let mut found = Vec::new();
    for stroke in strokes {
        if matches!(stroke.ink, Ink::Outline | Ink::Hidden) {
            ends(&stroke.path, &mut found);
        }
    }
    found
}

pub(crate) fn spots(items: &[Item]) -> Vec<P2> {
    let mut found = Vec::new();
    for item in items {
        if let Item::Stroke(stroke) = item
            && matches!(stroke.ink, Ink::Outline | Ink::Hidden)
        {
            ends(&stroke.path, &mut found);
        }
    }
    found
}

pub(crate) fn anchor(items: &mut [Item]) {
    let found = spots(items);
    for item in items {
        if let Item::Dim(dim) = item {
            if !dim.bare {
                dim.a = hold(dim, &found, dim.a);
                dim.b = hold(dim, &found, dim.b);
            } else if let (Some((da, sa)), Some((db, sb))) =
                (closest(dim, &found, dim.a), closest(dim, &found, dim.b))
                && da > 1e-6
                && da <= 1.0
                && db <= 1.0
                && (sa.x - dim.a.x - (sb.x - dim.b.x)).abs() < ALONG
                && (sa.y - dim.a.y - (sb.y - dim.b.y)).abs() < ALONG
            {
                let (dx, dy) = (sa.x - dim.a.x, sa.y - dim.a.y);
                dim.a = sa;
                dim.b = sb;
                dim.line = dim.line.shift(dx, dy);
            }
        }
    }
}

#[cfg(test)]
#[path = "anchor.test.rs"]
mod tests;
