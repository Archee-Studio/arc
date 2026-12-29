mod past;

use std::f64::consts::TAU;

use crate::solid::body::Leaf;
use crate::solid::curve::Curve;
use crate::solid::shape::Hull;
use crate::solid::vector::{Pose, V3};

pub(crate) use past::Past;

const FAMILY: i32 = 72;
const ROUND: i32 = 48;
const HALVES: i32 = 30;
const FIT: f64 = 2e-5;
const SKIN: f64 = 1e-7;
const BESIDE: f64 = 1e-4;

fn firm(shape: &Hull, p: V3) -> Option<bool> {
    let inside = shape.contains(p);
    [V3::X, V3::Y, V3::Z]
        .into_iter()
        .flat_map(|way| [p + way * SKIN, p - way * SKIN])
        .all(|q| shape.contains(q) == inside)
        .then_some(inside)
}

fn through(curve: &Curve, shape: &Hull, t: f64) -> bool {
    match (
        firm(shape, curve.at(t - BESIDE)),
        firm(shape, curve.at(t + BESIDE)),
    ) {
        (Some(before), Some(after)) => before != after,
        _ => false,
    }
}

fn crossings(curve: &Curve, shape: &Hull) -> Vec<V3> {
    if let Curve::Line { a, b } = curve {
        let way = *b - *a;
        return shape
            .spans(*a, way)
            .into_iter()
            .flat_map(|(from, to)| [from, to])
            .filter(|t| (-1e-9..=1.0 + 1e-9).contains(t) && through(curve, shape, *t))
            .map(|t| *a + way * t)
            .collect();
    }
    let inside = |t: f64| shape.contains(curve.at(t));
    let mut out = Vec::new();
    let mut before = (0.0, inside(0.0));
    for step in 1..=ROUND {
        let t = f64::from(step) / f64::from(ROUND);
        let now = inside(t);
        if now != before.1 {
            let (mut low, mut high) = (before.0, t);
            for _ in 0..40 {
                let middle = f64::midpoint(low, high);
                if inside(middle) == before.1 {
                    low = middle;
                } else {
                    high = middle;
                }
            }
            if through(curve, shape, high) {
                out.push(curve.at(high));
            }
        }
        before = (t, now);
    }
    out
}

#[must_use]
pub fn fit(points: Vec<V3>) -> Option<Curve> {
    let (first, last) = (*points.first()?, *points.last()?);
    let reach = points
        .iter()
        .map(|p| (*p - first).size())
        .fold(0.0, f64::max);
    if reach < 1e-5 {
        return None;
    }
    let way = last - first;
    if way.size() > 0.5 * reach {
        let along = way.unit();
        let off = |p: &V3| {
            let d = *p - first;
            (d - along * d.dot(along)).size()
        };
        if points.iter().all(|p| off(p) < FIT) {
            return Some(Curve::Line { a: first, b: last });
        }
    }
    round(&points).or(Some(Curve::Trace(points)))
}

fn round(points: &[V3]) -> Option<Curve> {
    let third = points.len() / 3;
    let (a, b, c) = (
        *points.first()?,
        *points.get(third)?,
        *points.get(2 * third)?,
    );
    let (ab, ac) = (b - a, c - a);
    let normal = ab.cross(ac);
    let size = normal.dot(normal);
    if size < 1e-12 {
        return None;
    }
    let center = a + (normal.cross(ab) * ac.dot(ac) + ac.cross(normal) * ab.dot(ab)) * (0.5 / size);
    let radius = (a - center).size();
    let axis = normal.unit();
    let fits = |p: &V3| {
        let d = *p - center;
        (d.size() - radius).abs() < FIT && d.dot(axis).abs() < FIT
    };
    if !points.iter().all(fits) {
        return None;
    }
    let u = a - center;
    let v = axis.cross(u);
    let mut sweep = 0.0_f64;
    let mut before = 0.0_f64;
    for p in points.iter().skip(1) {
        let d = *p - center;
        let angle = d.dot(v).atan2(d.dot(u));
        let step = (angle - before + TAU / 2.0).rem_euclid(TAU) - TAU / 2.0;
        sweep += step;
        before = angle;
    }
    if sweep.abs() > TAU + 1e-3 || sweep.abs() < 1e-6 {
        return None;
    }
    Some(Curve::Arc {
        center,
        u,
        v,
        sweep,
    })
}

fn window(found: &dyn Fn(f64) -> Vec<V3>, from: f64, to: f64, out: &mut Vec<Curve>) {
    if to - from < 1e-12 {
        return;
    }
    let mut runs: Vec<Vec<V3>> = Vec::new();
    for step in 0..=FAMILY {
        let wave = (std::f64::consts::PI * f64::from(step) / f64::from(FAMILY)).cos();
        let points = found((to - from).mul_add(wave.mul_add(-0.5, 0.5), from));
        if runs.len() != points.len() {
            out.extend(runs.drain(..).filter_map(fit));
            runs = vec![Vec::new(); points.len()];
        }
        for (run, p) in runs.iter_mut().zip(points) {
            run.push(p);
        }
    }
    out.extend(runs.into_iter().filter_map(fit));
}

fn gap(a: &[V3], b: &[V3]) -> f64 {
    if a.len() == b.len() {
        a.iter()
            .zip(b)
            .map(|(p, q)| (*p - *q).size())
            .fold(0.0, f64::max)
    } else {
        f64::INFINITY
    }
}

fn breaks(found: &dyn Fn(f64) -> Vec<V3>, from: f64, to: f64) -> Option<(f64, f64)> {
    let (mut low, mut high) = ((from, found(from)), (to, found(to)));
    let first = gap(&low.1, &high.1);
    for _ in 0..HALVES {
        let s = f64::midpoint(low.0, high.0);
        let middle = (s, found(s));
        if gap(&low.1, &middle.1) >= gap(&middle.1, &high.1) {
            high = middle;
        } else {
            low = middle;
        }
    }
    let last = gap(&low.1, &high.1);
    (last.is_infinite() || last > 0.1 * first).then_some((low.0, high.0))
}

fn follow(ruling: &dyn Fn(f64) -> Curve, pose: &Pose, other: &Hull, out: &mut Vec<Curve>) {
    let found = |s: f64| crossings(&ruling(s).moved(pose), other);
    let moved = |from: f64, to: f64| {
        let (a, b) = (ruling(from), ruling(to));
        [0.0, 0.5, 1.0]
            .into_iter()
            .map(|t| (a.at(t) - b.at(t)).size())
            .fold(0.0, f64::max)
    };
    let mut start = 1e-9;
    let mut before = (start, found(start));
    for step in 1..=FAMILY {
        let s = (f64::from(step) / f64::from(FAMILY)).min(1.0 - 1e-9);
        let now = found(s);
        let wide = gap(&before.1, &now);
        if (wide.is_infinite() || wide > 2.0 * moved(before.0, s) + 1e-6)
            && let Some((low, high)) = breaks(&found, before.0, s)
        {
            if !before.1.is_empty() {
                window(&found, start, low, out);
            }
            start = high;
        }
        before = (s, now);
    }
    if !before.1.is_empty() {
        window(&found, start, before.0, out);
    }
}

#[must_use]
pub fn seams(a: &Leaf, b: &Leaf) -> Vec<Curve> {
    if a.bounds.meets(&b.bounds, 1e-6) {
        a.hull.past.recall(a, b, traced)
    } else {
        Vec::new()
    }
}

fn traced(a: &Leaf, b: &Leaf) -> Vec<Curve> {
    let mut out = Vec::new();
    for (one, two) in [(a, b), (b, a)] {
        let pose = two.back.then(&one.pose);
        let mut local = Vec::new();
        for ruling in one.shape.rulings() {
            follow(&ruling, &pose, &two.hull, &mut local);
        }
        out.extend(local.iter().map(|curve| curve.moved(&two.pose)));
    }
    out
}
