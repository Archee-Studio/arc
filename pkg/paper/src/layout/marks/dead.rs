use arc_machine::{Design, Node, Shift, bites};
use arc_kernel::solid::{Body, Leaf, Pose, V3};

use crate::layout::marks::round_the_axis;

pub(crate) const RING: &str = "ring";

type Spot = (String, Pose);

fn beside(one: &Leaf, two: &Leaf) -> bool {
    let off = two.pose.at - one.pose.at;
    one.pose.x.cross(two.pose.x).size() < 1e-6 && off.cross(one.pose.x).size() < 1e-6
}

fn idle(leaf: &Leaf, body: &Body) -> bool {
    let rest: Vec<Leaf> = body
        .leaves
        .iter()
        .filter(|other| !other.cut || !beside(leaf, other))
        .cloned()
        .collect();
    !bites(std::slice::from_ref(leaf), &rest)
}

fn is(spot: &Spot, path: &str, pose: &Pose) -> bool {
    spot.0 == path && spot.1.same(pose, 1e-6)
}

fn gone(node: &Node, pose: &Pose, dead: &[Spot]) -> Option<bool> {
    let pieces = node.pieces.iter().map(|piece| {
        let at = pose.then(&piece.pose);
        Some(dead.iter().any(|spot| is(spot, &node.path, &at)))
    });
    let inner = node.nodes.iter().flat_map(|child| {
        let poses = child.poses.iter();
        poses.map(|inner| gone(child, &pose.then(inner), dead))
    });
    pieces.chain(inner).flatten().reduce(|a, b| a && b)
}

fn slid(shift: &mut Shift, by: V3) {
    let way = (shift.to - shift.from).unit();
    shift.to = shift.to + way * way.dot(by);
    shift.size.base = (shift.to - shift.from).size();
}

fn prune(node: &mut Node, parents: &[Pose], dead: &[Spot]) {
    for child in &mut node.nodes {
        let keep: Vec<bool> = child
            .poses
            .iter()
            .map(|inner| {
                let lost = |pose: &Pose| gone(child, &pose.then(inner), dead) == Some(true);
                !parents.iter().all(lost)
            })
            .collect();
        if keep.contains(&false) {
            let rings: Vec<bool> = child
                .shifts
                .iter()
                .map(|shift| shift.name == "across" && round_the_axis(child, shift))
                .collect();
            let first = child.poses.first().map(|pose| pose.at);
            let mut kept = keep.iter();
            child.poses.retain(|_| kept.next() == Some(&true));
            let now = child.poses.first().map(|pose| pose.at);
            for (shift, ring) in child.shifts.iter_mut().zip(rings) {
                if ring {
                    shift.name = RING;
                } else if let (Some(first), Some(now)) = (first, now) {
                    slid(shift, now - first);
                }
            }
        }
        let placed: Vec<Pose> = parents
            .iter()
            .flat_map(|pose| child.poses.iter().map(|inner| pose.then(inner)))
            .collect();
        prune(child, &placed, dead);
    }
}

pub(crate) fn live(design: &Design, bodies: &[Body]) -> Option<(Design, Vec<Body>)> {
    let mut dead: Vec<Spot> = Vec::new();
    let mut busy: Vec<Spot> = Vec::new();
    let mut out = bodies.to_vec();
    for (body, kept) in bodies.iter().zip(&mut out) {
        let idle: Vec<bool> = body
            .leaves
            .iter()
            .map(|leaf| leaf.cut && idle(leaf, body))
            .collect();
        for (leaf, idle) in body.leaves.iter().zip(&idle).filter(|(leaf, _)| leaf.cut) {
            let list = if *idle { &mut dead } else { &mut busy };
            list.push((leaf.path.clone(), leaf.pose));
        }
        let mut idle = idle.iter();
        kept.leaves.retain(|_| idle.next() != Some(&true));
    }
    if dead.is_empty() {
        return None;
    }
    dead.retain(|(path, pose)| !busy.iter().any(|spot| is(spot, path, pose)));
    let mut design = design.clone();
    prune(&mut design.root, &[Pose::default()], &dead);
    Some((design, out))
}
