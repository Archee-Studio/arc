use std::f64::consts::{PI, TAU};

use arc_geom::Point;

use super::flat::{Flat, Shape};

const SLACK: f64 = 0.02;
const FEWEST: usize = 5;

struct Bow {
    at: usize,
    centre: Point,
    radius: f64,
    span: [f64; 2],
}

fn centred(a: Point, b: Point, c: Point) -> Option<(Point, f64)> {
    let (bx, by) = (b.x - a.x, b.y - a.y);
    let (cx, cy) = (c.x - a.x, c.y - a.y);
    let turn = 2.0 * bx.mul_add(cy, -(by * cx));
    let (far, wide) = (bx.mul_add(bx, by * by), cx.mul_add(cx, cy * cy));
    let x = far.mul_add(cy, -(wide * by)) / turn;
    let y = wide.mul_add(bx, -(far * cx)) / turn;
    let radius = x.hypot(y);
    radius
        .is_finite()
        .then(|| (Point::new(a.x + x, a.y + y), radius))
}

fn bow(at: usize, own: &Flat) -> Option<Bow> {
    if !matches!(own.shape, Shape::Other) || own.points.len() < FEWEST {
        return None;
    }
    let (first, last) = (own.points.first()?, own.points.last()?);
    let middle = own.points.get(own.points.len() / 2)?;
    let (centre, radius) = centred(*first, *middle, *last)?;
    let even = |p: &Point| {
        let gap = (p.x - centre.x).hypot(p.y - centre.y);
        (gap - radius).abs() <= radius * SLACK
    };
    if !own.points.iter().all(even) {
        return None;
    }
    let angle = |p: &Point| (p.y - centre.y).atan2(p.x - centre.x);
    let steps = own.points.iter().zip(own.points.iter().skip(1));
    let sweep: f64 = steps
        .map(|(a, b)| (angle(b) - angle(a) + PI).rem_euclid(TAU) - PI)
        .sum();
    let from = angle(if sweep < 0.0 { last } else { first }).rem_euclid(TAU);
    Some(Bow {
        at,
        centre,
        radius,
        span: [from, from + sweep.abs()],
    })
}

fn closed(bows: &[&Bow]) -> bool {
    let mut spans: Vec<[f64; 2]> = bows
        .iter()
        .flat_map(|own| [own.span, own.span.map(|end| end - TAU)])
        .collect();
    spans.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let reached = spans.into_iter().fold(0.0, |held: f64, [from, to]| {
        if from <= held + SLACK {
            held.max(to)
        } else {
            held
        }
    });
    reached >= TAU - SLACK
}

pub(super) fn balls(all: &[Flat]) -> Vec<(usize, Point, f64)> {
    let whole = all.iter().enumerate();
    let mut out: Vec<(usize, Point, f64)> = whole
        .filter_map(|(at, own)| own.round().map(|(centre, radius)| (at, centre, radius)))
        .collect();
    let mut bows: Vec<Bow> = all
        .iter()
        .enumerate()
        .filter(|(_, own)| !own.nested)
        .filter_map(|(at, own)| bow(at, own))
        .collect();
    while let Some(first) = bows.first() {
        let (centre, radius) = (first.centre, first.radius);
        let slack = radius * SLACK;
        let same = |own: &Bow| {
            let gap = (own.centre.x - centre.x).hypot(own.centre.y - centre.y);
            gap <= slack && (own.radius - radius).abs() <= slack
        };
        let mates: Vec<&Bow> = bows.iter().filter(|own| same(own)).collect();
        let known = out.iter().any(|(_, at, size)| {
            (at.x - centre.x).hypot(at.y - centre.y) <= slack && (size - radius).abs() <= slack
        });
        if !known && closed(&mates) {
            out.push((first.at, centre, radius));
        }
        bows.retain(|own| !same(own));
    }
    out.sort_by_key(|own| own.0);
    out
}

#[cfg(test)]
#[path = "ball.test.rs"]
mod tests;
