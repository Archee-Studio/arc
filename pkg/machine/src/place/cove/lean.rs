use std::f64::consts::FRAC_PI_2;

use arc_kernel::solid::{Edge, FeatureKind, Leaf, V3};

use super::face::{Rim, turned};

const LOW: f64 = 1e-5;
const TALL: f64 = 0.05;
const EVEN: f64 = 1e-7;
const DEEPEST: f64 = 64.0;
const HALVES: i32 = 60;

#[derive(Clone, Copy, Debug)]
struct Shift {
    deep: f64,
    lean: f64,
}

pub(super) fn leans(leaf: &Leaf) -> bool {
    leaf.trims
        .iter()
        .any(|trim| trim.kind == FeatureKind::Draft)
}

fn entry(leaf: &Leaf, from: V3, inward: V3) -> Option<f64> {
    let holds = |t: f64| leaf.contains(from + inward * t);
    let mut high = 1e-3;
    while !holds(high) {
        high *= 2.0;
        if high > DEEPEST {
            return None;
        }
    }
    let mut low = -1e-3;
    for _ in 0..HALVES {
        let middle = f64::midpoint(low, high);
        if holds(middle) {
            high = middle;
        } else {
            low = middle;
        }
    }
    Some(high)
}

fn shift(leaf: &Leaf, rim: &Rim) -> Option<Shift> {
    let (at, inward, up) = (rim.at(0.5), -rim.out(0.5), rim.up());
    let low = entry(leaf, at + up * LOW, inward)?;
    let high = entry(leaf, at + up * (LOW + TALL), inward)?;
    let drift = (high - low) / TALL;
    if drift.abs() < EVEN {
        return Some(Shift {
            deep: if low.abs() < EVEN { 0.0 } else { low },
            lean: FRAC_PI_2,
        });
    }
    Some(Shift {
        deep: drift.mul_add(-LOW, low),
        lean: 1.0_f64.atan2(-drift),
    })
}

fn moved(edge: &Edge, end: f64, deep: f64) -> (f64, f64) {
    let ((x, y), (across, up)) = (edge.at(end), edge.normal(end));
    let sign = if edge.bulge < 0.0 { -1.0 } else { 1.0 };
    (
        (across * sign).mul_add(-deep, x),
        (up * sign).mul_add(-deep, y),
    )
}

fn corner(one: (&Edge, f64), two: (&Edge, f64)) -> Option<(f64, f64)> {
    let (a, b) = (moved(one.0, 1.0, one.1), moved(two.0, 0.0, two.1));
    if turned(one.0, two.0).abs() < 1e-6 {
        return ((one.1 - two.1).abs() < 1e-6).then_some(a);
    }
    if one.0.round().is_some() || two.0.round().is_some() {
        return ((a.0 - b.0).hypot(a.1 - b.1) < 1e-9).then_some(a);
    }
    let along = |edge: &Edge| (edge.b.0 - edge.a.0, edge.b.1 - edge.a.1);
    let (u, v) = (along(one.0), along(two.0));
    let cross = u.0.mul_add(v.1, -(u.1 * v.0));
    let t = (b.0 - a.0).mul_add(v.1, -((b.1 - a.1) * v.0)) / cross;
    Some((u.0.mul_add(t, a.0), u.1.mul_add(t, a.1)))
}

pub(super) fn leant(leaf: &Leaf, rims: Vec<Rim>) -> Vec<Rim> {
    if !leans(leaf) {
        return rims;
    }
    let found: Option<Vec<Shift>> = rims.iter().map(|rim| shift(leaf, rim)).collect();
    let Some(shifts) = found else {
        return Vec::new();
    };
    let each: Vec<(Edge, f64)> = rims
        .iter()
        .zip(&shifts)
        .map(|(rim, shift)| (rim.edge, shift.deep))
        .collect();
    let next = each.iter().cycle().skip(1);
    let corners: Option<Vec<(f64, f64)>> = each
        .iter()
        .zip(next)
        .map(|(one, two)| corner((&one.0, one.1), (&two.0, two.1)))
        .collect();
    let Some(ends) = corners else {
        return Vec::new();
    };
    let starts = ends.iter().cycle().skip(ends.len().saturating_sub(1));
    let sides = rims.iter().zip(&shifts).zip(starts.zip(&ends));
    sides
        .map(|((rim, shift), (a, b))| Rim {
            edge: Edge {
                a: *a,
                b: *b,
                ..rim.edge
            },
            lean: rim.lean.map(|_| shift.lean),
            ..*rim
        })
        .collect()
}
