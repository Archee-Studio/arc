use crate::lower::{Design, Node, Shift};
use arc_kernel::solid::{Body, Leaf, Pose, Shape, V3};

use crate::layout::marks::round_the_axis;

const GRID: i32 = 7;
const RIM: f64 = 0.002;
const RINGS: [f64; 4] = [0.1, 0.5, 0.85, 0.98];
const THIN: f64 = 1e-3;
pub(crate) const RING: &str = "ring";

type Spot = (String, Pose);

fn spots(shape: &Shape) -> Vec<(f64, f64)> {
    let (low, high) = shape.outline().bounds();
    let step = |index: i32| (f64::from(index) + 0.5) / f64::from(GRID);
    match shape {
        Shape::Turn { sweep, .. } => (0..2 * GRID)
            .flat_map(|index| {
                let (sin, cos) = (sweep * step(index) / 2.0).sin_cos();
                RINGS.map(|r| (high.1 * r * cos, high.1 * r * sin))
            })
            .collect(),
        Shape::Extrude { .. } => {
            let steps: Vec<f64> = [RIM, 1.0 - RIM]
                .into_iter()
                .chain((0..GRID).map(step))
                .collect();
            let mix = |a: f64, b: f64, t: f64| (b - a).mul_add(t, a);
            let row = |u: &f64| {
                let u = mix(low.0, high.0, *u);
                steps.iter().map(move |v| (u, mix(low.1, high.1, *v)))
            };
            steps.iter().flat_map(row).collect()
        }
    }
}

fn beside(one: &Leaf, two: &Leaf) -> bool {
    let off = two.pose.at - one.pose.at;
    one.pose.x.cross(two.pose.x).size() < 1e-6 && off.cross(one.pose.x).size() < 1e-6
}

fn idle(leaf: &Leaf, body: &Body) -> bool {
    let mut own = leaf.clone();
    own.cut = false;
    let own = Body {
        path: String::new(),
        leaves: vec![own],
    };
    let rest = body.leaves.iter();
    let rest = Body {
        path: String::new(),
        leaves: rest
            .filter(|other| !other.cut || !beside(leaf, other))
            .cloned()
            .collect(),
    };
    let start = leaf.shape.bounds().low.x - 1.0;
    let mut met = false;
    for (y, z) in spots(&leaf.shape) {
        let from = leaf.pose.apply(V3::new(start, y, z));
        let room = own.spans(from, leaf.pose.x);
        met |= !room.is_empty();
        let held = rest.spans(from, leaf.pose.x);
        let meets = |(a, b): &(f64, f64)| {
            let mut held = held.iter();
            held.any(|(c, d)| b.min(*d) - a.max(*c) > THIN)
        };
        if room.iter().any(meets) {
            return false;
        }
    }
    met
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
