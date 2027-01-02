use std::f64::consts::TAU;

use arc_kernel::solid::{Body, Edge, FeatureKind, Leaf, Shape, V3};
use arc_machine::{Node, Value};

use crate::project::view::sight::ring::NEAR;

const ASIDE: f64 = 0.02;
const DEEP: i32 = 20;

pub(crate) fn castings(root: &Node, bodies: &[Body]) -> Vec<String> {
    let kind = |node: &Node| node.hint("cad", "kind").and_then(Value::text).map(|kind| kind == "cast");
    let cast = |body: &&Body| root.inherited(&body.path, kind) == Some(true);
    bodies.iter().filter(cast).map(|body| body.path.clone()).collect()
}

pub(super) fn crossed(body: &Body, owners: [Option<usize>; 2], p: V3) -> bool {
    let own = owners.iter().flatten().filter_map(|index| body.leaves.get(*index));
    own.map(|leaf| rounds(leaf, p)).sum::<usize>() > 1
}

pub(super) fn contour(body: &Body, p: V3, side: V3, toward: V3) -> bool {
    let held = |sign: f64| {
        let from = p + side * (sign * ASIDE);
        (-DEEP..=DEEP).any(|step| body.contains(from + toward * (f64::from(step) * ASIDE)))
    };
    held(1.0) != held(-1.0)
}

fn rounds(leaf: &Leaf, p: V3) -> usize {
    if !leaf.bounds.holds(p, NEAR) {
        return 0;
    }
    let p = leaf.back.apply(p);
    faces(leaf, p) + leaf.trims.iter().map(|trim| rounds(trim, p)).sum::<usize>()
}

fn faces(leaf: &Leaf, p: V3) -> usize {
    let (outline, (x, y)) = match &leaf.shape {
        Shape::Extrude { outline, .. } => (outline, (p.y, p.z)),
        Shape::Turn { outline, .. } => (outline, (p.x, p.y.hypot(p.z))),
        Shape::Loft { .. } | Shape::Sweep { .. } | Shape::Shell { .. } => return 0,
    };
    let soft = |index: usize, edge: &Edge| {
        matches!(leaf.edge_kind(index), FeatureKind::Round | FeatureKind::Fillet)
            || (!leaf.cut && edge.bulge < -1e-9)
    };
    let arcs = outline
        .edges()
        .enumerate()
        .filter(|(index, edge)| soft(*index, edge));
    let on = arcs.filter_map(|(_, edge)| edge.round()).filter(|round| {
        let (dx, dy) = (x - round.center.0, y - round.center.1);
        let slack = NEAR / round.radius;
        let turn = (dy.atan2(dx) - round.from) * round.sweep.signum();
        (dx.hypot(dy) - round.radius).abs() < NEAR && (turn + slack).rem_euclid(TAU) < round.sweep.abs() + 2.0 * slack
    });
    on.count()
}
