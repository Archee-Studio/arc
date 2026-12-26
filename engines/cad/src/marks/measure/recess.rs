use arc_design::{Node, Value};
use arc_solid::{Pose, Shape, V3};

use super::{CLOSE, bevel};
use crate::marks::steps;

pub(super) struct Recess {
    origin: V3,
    dir: V3,
    outer_r: f64,
    stations: Vec<f64>,
}

fn wants_outline(node: &Node, only: &Option<Vec<&str>>) -> bool {
    let local = match node.hint("cad", "dims") {
        Some(Value::List(items)) if node.solid => {
            Some(items.iter().filter_map(Value::text).collect::<Vec<_>>())
        }
        _ => None,
    };
    let in_only = only.as_ref().is_none_or(|list| list.contains(&"outline"));
    let in_local = local.as_ref().is_none_or(|list| list.contains(&"outline"));
    in_only && in_local
}

fn walk(node: &Node, poses: &[Pose], only: &Option<Vec<&str>>, out: &mut Vec<Recess>) {
    if node.hint("cad", "dims").and_then(Value::flag) == Some(false) {
        return;
    }
    if node.solid
        && wants_outline(node, only)
        && let Some(piece) = node.pieces.first()
        && matches!(piece.shape, Shape::Turn { .. })
    {
        let corners: Vec<(f64, f64)> = match node.fact("outline") {
            Some(Value::List(items)) => items.iter().filter_map(bevel::spot).collect(),
            _ => Vec::new(),
        };
        if let Some(spans) = steps::recess_spans(&corners) {
            let mut stations: Vec<f64> = spans.into_iter().flat_map(|(a, b)| [a, b]).collect();
            stations.sort_by(f64::total_cmp);
            stations.dedup_by(|a, b| (*a - *b).abs() < CLOSE);
            let outer_r = corners.iter().fold(0.0_f64, |hi, c| hi.max(c.1));
            if let Some((last, rest)) = poses.split_last() {
                for pose in rest {
                    out.push(Recess {
                        origin: pose.at,
                        dir: pose.x.unit(),
                        outer_r,
                        stations: stations.clone(),
                    });
                }
                out.push(Recess {
                    origin: last.at,
                    dir: last.x.unit(),
                    outer_r,
                    stations,
                });
            }
        }
    }
    for child in &node.nodes {
        let placed: Vec<Pose> = poses
            .iter()
            .flat_map(|pose| child.poses.iter().map(|inner| pose.then(inner)))
            .collect();
        walk(child, &placed, only, out);
    }
}

pub(super) fn collect(root: &Node, only: &Option<Vec<&str>>) -> Vec<Recess> {
    let mut out = Vec::new();
    walk(root, &[Pose::default()], only, &mut out);
    out
}

pub(super) fn covers(chains: &[Recess], a: V3, b: V3) -> bool {
    let delta = b - a;
    let len = delta.size();
    if len < CLOSE {
        return false;
    }
    let unit = delta * (1.0 / len);
    chains.iter().any(|chain| {
        if chain.dir.cross(unit).size() >= 1e-3 {
            return false;
        }
        let off = a - chain.origin;
        let perp = (off - chain.dir * off.dot(chain.dir)).size();
        if perp > chain.outer_r + CLOSE {
            return false;
        }
        let ta = (a - chain.origin).dot(chain.dir);
        let tb = (b - chain.origin).dot(chain.dir);
        let has = |t: f64| chain.stations.iter().any(|s| (*s - t).abs() < CLOSE);
        has(ta) && has(tb)
    })
}

#[cfg(test)]
#[path = "recess.test.rs"]
mod tests;
