use std::collections::BTreeMap;

use arc_design::{Design, Node};
use arc_solid::{Body, Shape, V3};

use crate::ask::note::{Note, node_map, note};

const POSE_TOL: f64 = 0.05;
const SIZE_QUANT: f64 = 0.1;

struct LeafSig {
    cut: bool,
    kind: u8,
    size: [f64; 3],
}

struct BodyEntry<'a> {
    path: &'a str,
    center: V3,
    size: [f64; 3],
    sig: Vec<LeafSig>,
}

pub(super) fn sorted3(mut vals: [f64; 3]) -> [f64; 3] {
    vals.sort_by(f64::total_cmp);
    vals
}

fn shape_tag(shape: &Shape) -> u8 {
    match shape {
        Shape::Extrude { .. } => 0,
        Shape::Turn { .. } => 1,
    }
}

fn same_triple(a: [f64; 3], b: [f64; 3], tol: f64) -> bool {
    a.iter().zip(b.iter()).all(|(x, y)| (x - y).abs() <= tol)
}

fn same_sig(a: &[LeafSig], b: &[LeafSig]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b.iter()).all(|(x, y)| {
            x.cut == y.cut && x.kind == y.kind && same_triple(x.size, y.size, SIZE_QUANT)
        })
}

fn body_signature(body: &Body) -> Vec<LeafSig> {
    let mut sig: Vec<LeafSig> = body
        .leaves
        .iter()
        .map(|leaf| {
            let s = leaf.shape.bounds().size();
            LeafSig {
                cut: leaf.cut,
                kind: shape_tag(&leaf.shape),
                size: sorted3([s.x, s.y, s.z]),
            }
        })
        .collect();
    sig.sort_by(|a, b| {
        a.cut
            .cmp(&b.cut)
            .then_with(|| a.kind.cmp(&b.kind))
            .then_with(|| a.size[0].total_cmp(&b.size[0]))
            .then_with(|| a.size[1].total_cmp(&b.size[1]))
            .then_with(|| a.size[2].total_cmp(&b.size[2]))
    });
    sig
}

fn is_declared_overlap(nodes: &BTreeMap<&str, &Node>, path: &str) -> bool {
    nodes
        .get(path)
        .is_some_and(|node| node.hint("cad", "overlap").is_some())
}

pub(crate) fn check(design: &Design, bodies: &[Body]) -> Vec<Note> {
    let nodes = node_map(&design.root);
    let mut entries: Vec<BodyEntry<'_>> = bodies
        .iter()
        .filter_map(|body| {
            if body.leaves.is_empty() || is_declared_overlap(&nodes, &body.path) {
                return None;
            }
            let bounds = body.bounds()?;
            let size = bounds.size();
            Some(BodyEntry {
                path: &body.path,
                center: bounds.middle(),
                size: sorted3([size.x, size.y, size.z]),
                sig: body_signature(body),
            })
        })
        .collect();
    entries.sort_by(|a, b| a.center.x.total_cmp(&b.center.x));
    let mut out = Vec::new();
    for (i, a) in entries.iter().enumerate() {
        for b in entries.iter().skip(i + 1) {
            if b.center.x - a.center.x > POSE_TOL {
                break;
            }
            if (b.center - a.center).size() > POSE_TOL {
                continue;
            }
            if same_triple(a.size, b.size, POSE_TOL) && same_sig(&a.sig, &b.sig) {
                out.push(note(
                    design,
                    b.path,
                    format!(
                        "duplicate placement: `{}` matches `{}` within {POSE_TOL:.2} mm",
                        b.path, a.path
                    ),
                    "remove the duplicate part or offset its join position",
                ));
            }
        }
    }
    out
}

#[cfg(test)]
#[path = "dupe.test.rs"]
mod tests;
