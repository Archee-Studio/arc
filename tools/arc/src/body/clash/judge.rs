use arc_design::{Design, Value};
use arc_solid::{Body, Leaf, Shape, overlap};

use super::excused;
use super::under;
use crate::body::mate::Threads;

const FIRST: f64 = 0.05;
const MOST: f64 = 400.0;
const STEPS: usize = 12;
const PRESS: f64 = 0.002;
const SLACK: f64 = 0.02;
const COAXIAL: f64 = 0.01;

struct Wheel {
    path: String,
    pitch: f64,
}

pub(super) struct Judge {
    wheels: Vec<Wheel>,
    mated: Vec<Vec<String>>,
}

fn largest(value: &Value) -> Option<f64> {
    match value {
        Value::Number(size) => Some(size.base),
        Value::List(items) => items.iter().filter_map(largest).reduce(f64::max),
        _ => None,
    }
}

fn reach(body: &Body, path: &str) -> f64 {
    let own = |leaf: &&Leaf| !leaf.cut && (under(&leaf.path, path) || under(&body.path, path));
    let far = |leaf: &Leaf| {
        let bounds = leaf.shape.bounds();
        bounds.high.y.max(-bounds.low.y)
    };
    body.leaves.iter().filter(own).map(far).fold(0.0, f64::max)
}

pub(super) fn deep(a: &Body, b: &Body) -> f64 {
    let meets = |size: f64| overlap(a, b, size).is_some();
    let (mut low, mut high) = (FIRST, FIRST * 2.0);
    while high < MOST && meets(high) {
        low = high;
        high *= 2.0;
    }
    for _ in 0..STEPS {
        let middle = f64::midpoint(low, high);
        if meets(middle) {
            low = middle;
        } else {
            high = middle;
        }
    }
    low
}

fn pressed(rods: &Body, bores: &Body, depth: f64) -> bool {
    let turned = |leaf: &Leaf| match &leaf.shape {
        Shape::Turn { outline, .. } => outline.band().map(|(from, _)| from.1),
        _ => None,
    };
    let open = |leaf: &Leaf| match &leaf.shape {
        Shape::Turn { .. } if leaf.cut => turned(leaf),
        Shape::Turn { outline, .. } => {
            let ((_, inner), _) = outline.bounds();
            (inner > COAXIAL).then_some(inner)
        }
        _ => None,
    };
    let rods = rods.leaves.iter().filter(|leaf| !leaf.cut);
    rods.filter_map(|rod| Some((rod, turned(rod)?)))
        .any(|(rod, outer)| {
            let limit = (2.0 * outer).mul_add(PRESS, SLACK);
            bores.leaves.iter().any(|bore| {
                let away = rod.pose.undo(bore.pose.at);
                let aligned =
                    rod.pose.x.cross(bore.pose.x).size() < 1e-6 && away.y.hypot(away.z) < COAXIAL;
                let tight = open(bore).is_some_and(|inner| outer > inner && outer - inner <= limit);
                aligned && tight && depth <= limit
            })
        })
}

impl Judge {
    pub(super) fn new(design: &Design, mated: Vec<Vec<String>>) -> Self {
        let wheels = design.root.walk().filter_map(|node| {
            let pitch = largest(node.hint("cad", "circles")?)?;
            Some(Wheel {
                path: node.path.clone(),
                pitch: pitch / 2.0,
            })
        });
        Self {
            wheels: wheels.collect(),
            mated,
        }
    }

    pub(super) fn mesh(&self, a: &Body, b: &Body, threads: &Threads) -> bool {
        if excused(a, b, &self.mated, threads) {
            return true;
        }
        let of = |body: &Body| -> Vec<&Wheel> {
            let wheels = self.wheels.iter();
            wheels
                .filter(|wheel| reach(body, &wheel.path) > wheel.pitch)
                .collect()
        };
        let (ours, theirs) = (of(a), of(b));
        ours.iter().any(|one| {
            theirs.iter().any(|two| {
                let teeth = (reach(a, &one.path) - one.pitch) + (reach(b, &two.path) - two.pitch);
                let group = vec![one.path.clone(), two.path.clone()];
                deep(a, b) <= teeth * 1.1 + FIRST && excused(a, b, &[group], threads)
            })
        })
    }

    pub(super) fn fits(&self, a: &Body, b: &Body, (depth, threads): (f64, &Threads)) -> bool {
        pressed(a, b, depth) || pressed(b, a, depth) || self.mesh(a, b, threads)
    }
}
