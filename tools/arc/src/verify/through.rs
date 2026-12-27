use std::f64::consts::TAU;

use arc_design::{Design, Node, Value};
use arc_solid::{Body, Leaf, V3};

use super::junction::turned_span;
use crate::ask::note::{base_path, note};
use crate::folder::record::{Cause, Problem};

const PAST: f64 = 0.02;
const SKIN: f64 = 0.05;
const INNER: f64 = 0.6;
const WAYS: u32 = 4;
const FIX: &str =
    "make the hole as deep as the wall it stands in, or start it at that wall, or leave out `thru`";

fn asked(node: &Node) -> bool {
    node.hint("cad", "thru").and_then(Value::flag) == Some(true)
}

fn left(hole: &Leaf, body: &Body) -> Option<f64> {
    let (lo, hi, _, r) = turned_span(hole)?;
    let spots = (0..WAYS).map(|way| {
        let (sin, cos) = (TAU * f64::from(way) / f64::from(WAYS)).sin_cos();
        (INNER * r * cos, INNER * r * sin)
    });
    let spots: Vec<(f64, f64)> = spots.chain([(0.0, 0.0)]).collect();
    let ends = [(lo - PAST, -hole.pose.x), (hi + PAST, hole.pose.x)];
    let mut most: Option<f64> = None;
    for (at, way) in ends {
        for (y, z) in &spots {
            let from = hole.pose.apply(V3::new(at, *y, *z));
            let met = body.spans(from, way).into_iter();
            let rest = met
                .filter(|(near, far)| *near < SKIN && *far > SKIN)
                .map(|(near, far)| far - near.max(0.0))
                .fold(0.0, f64::max);
            if rest > SKIN {
                most = Some(most.map_or(rest, |known| known.max(rest)));
            }
        }
    }
    most
}

pub(super) fn blind(design: &Design, bodies: &[Body]) -> Vec<Problem> {
    let mut out: Vec<Problem> = Vec::new();
    for node in design.root.walk().filter(|node| asked(node)) {
        let found = bodies.iter().find_map(|body| {
            let own = |leaf: &&Leaf| leaf.cut && base_path(&leaf.path) == node.path;
            body.leaves
                .iter()
                .filter(own)
                .find_map(|leaf| left(leaf, body))
        });
        let Some(rest) = found else {
            continue;
        };
        let told = note(
            design,
            &node.path,
            format!(
                "{} is a hole right through, but {rest:.1} mm are left at its end",
                node.path
            ),
            FIX,
        );
        out.push(Problem {
            cause: Cause::Check,
            file: told.file,
            line: told.line,
            at: told.at,
            message: told.message,
            fix: told.fix.to_owned(),
        });
    }
    out
}

#[cfg(test)]
#[path = "through.test.rs"]
mod tests;
