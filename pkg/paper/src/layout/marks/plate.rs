use arc_machine::{Node, Value, bevel, spot};
use arc_kernel::solid::{Body, Box3, Outline, Pose, Shape, V3};

use crate::layout::marks::edge::regular;
use crate::layout::marks::trace::{Pair, twins};
pub(crate) use crate::project::view::camera::Camera;

const THIN: f64 = 0.35;
const SAME: f64 = 1e-3;
const ROUGH: usize = 12;
const SQUARE: f64 = 0.999;

#[derive(Clone, Debug)]
pub(crate) struct Plate {
    pose: Pose,
    pub(crate) length: f64,
    through: bool,
    low: Pair,
    high: Pair,
    skips: Vec<String>,
    across: Pair,
}

struct Seen<'d> {
    node: &'d Node,
    poses: Vec<Pose>,
}

fn solids<'d>(node: &'d Node, poses: &[Pose], out: &mut Vec<Seen<'d>>) {
    if node.solid {
        out.push(Seen {
            node,
            poses: poses.to_vec(),
        });
    }
    for child in &node.nodes {
        let placed: Vec<Pose> = poses
            .iter()
            .flat_map(|pose| child.poses.iter().map(|inner| pose.then(inner)))
            .collect();
        solids(child, &placed, out);
    }
}

pub(crate) fn listed(node: &Node) -> bool {
    matches!(node.fact("outline"), Some(Value::List(items)) if items.iter().all(spot))
}

fn size(node: &Node) -> f64 {
    node.pieces.first().map_or(0.0, |piece| {
        let size = piece.shape.bounds().size();
        size.y * size.z
    })
}

fn plain_bar(shape: &Shape) -> bool {
    matches!(shape, Shape::Turn { outline, sweep }
        if *sweep >= std::f64::consts::TAU && outline.bounds().0.1 < SAME && outline.vertices.len() == 4)
}

fn flush(pose: &Pose, node: &Node, length: f64) -> Option<Box3> {
    let piece = node.pieces.first()?;
    let bounds = piece.shape.bounds().moved(&pose.then(&piece.pose));
    let flat = matches!(piece.shape, Shape::Extrude { .. }) || plain_bar(&piece.shape);
    let level = pose.then(&piece.pose).x.x.abs() > 1.0 - 1e-9;
    let same = bounds.low.x.abs() < SAME && (bounds.high.x - length).abs() < SAME;
    (flat && level && same).then_some(bounds)
}

fn through(seen: &Seen<'_>, back: &Pose, length: f64) -> bool {
    let plain = [
        "start_chamfer",
        "end_chamfer",
        "start_mouth",
        "end_mouth",
        "start_round",
        "end_round",
        "start_fillet",
        "end_fillet",
    ]
    .iter()
    .all(|name| {
        let size = seen.node.fact(name).and_then(Value::number);
        let cut = seen.node.fact(name).and_then(bevel);
        size.is_none_or(|q| q.base < SAME) && cut.is_none_or(|cut| cut.along < SAME)
    });
    plain
        && seen.poses.iter().all(|pose| {
            seen.node.pieces.iter().all(|piece| {
                let pose = back.then(&pose.then(&piece.pose));
                let bounds = piece.shape.bounds().moved(&pose);
                bounds.low.x < SAME && bounds.high.x > length - SAME
            })
        })
}

fn across(all: &[Seen<'_>], back: &Pose) -> Pair {
    let ways = all.iter().filter(|seen| seen.node.cut).flat_map(|seen| {
        let pieces = seen.node.pieces.iter();
        pieces.flat_map(|piece| {
            let poses = seen.poses.iter();
            poses.map(|pose| back.then(&pose.then(&piece.pose)).x)
        })
    });
    ways.fold((0.0, 0.0), |(y, z): Pair, way| {
        (y.max(way.y.abs()), z.max(way.z.abs()))
    })
}

fn copies(all: &[Seen<'_>]) -> Vec<String> {
    let mut kept: Vec<(&str, &Outline)> = Vec::new();
    let mut skips = Vec::new();
    for seen in all.iter().filter(|seen| seen.node.cut) {
        let Some(Shape::Extrude { outline, .. }) =
            seen.node.pieces.first().map(|piece| &piece.shape)
        else {
            continue;
        };
        let path = seen.node.path.as_str();
        match kept.iter_mut().find(|known| twins(known.1, outline)) {
            Some(known) if !upright(known.1) && upright(outline) => {
                skips.push(known.0.to_owned());
                *known = (path, outline);
            }
            Some(_) => skips.push(path.to_owned()),
            None => kept.push((path, outline)),
        }
    }
    skips
}

impl Plate {
    pub(crate) fn new(root: &Node, bodies: &[Body]) -> Option<Self> {
        if bodies.len() != 1 {
            return None;
        }
        let mut all = Vec::new();
        solids(root, &[Pose::default()], &mut all);
        let stands: Vec<&Seen<'_>> = all.iter().filter(|seen| !seen.node.cut).collect();
        let main = stands
            .iter()
            .copied()
            .reduce(|a, b| if size(b.node) > size(a.node) { b } else { a })?;
        let (node, first) = (main.node, main.poses.first()?);
        if stands.len() == 1 && main.poses.len() > 1 {
            return None;
        }
        let piece = node.pieces.first()?;
        let pose = first.then(&piece.pose);
        let (outline, length) = match &piece.shape {
            Shape::Extrude { outline, length } => (outline.clone(), *length),
            Shape::Turn { outline, .. } if stands.len() > 1 && plain_bar(&piece.shape) => {
                let (low, high) = outline.bounds();
                (Outline::circle(0.0, 0.0, high.1), high.0 - low.0)
            }
            Shape::Turn { .. } | Shape::Loft { .. } | Shape::Sweep { .. } | Shape::Shell { .. } => {
                return None;
            }
        };
        let (mut low, mut high) = outline.bounds();
        let length = node
            .fact("length")
            .and_then(Value::number)
            .map_or(length, |q| q.base);
        if stands.len() > 1 {
            let back = pose.inverse();
            for seen in &stands {
                for other in &seen.poses {
                    let bounds = flush(&back.then(other), seen.node, length)?;
                    low = (low.0.min(bounds.low.y), low.1.min(bounds.low.z));
                    high = (high.0.max(bounds.high.y), high.1.max(bounds.high.z));
                }
            }
        }
        if length > THIN * (high.0 - low.0).min(high.1 - low.1) {
            return None;
        }
        Some(Self {
            pose,
            length,
            through: all
                .iter()
                .all(|seen| through(seen, &pose.inverse(), length)),
            low,
            high,
            skips: copies(&all),
            across: across(&all, &pose.inverse()),
        })
    }

    pub(crate) fn skips(&self, path: &str) -> bool {
        self.skips.iter().any(|known| known == path)
    }

    pub(crate) fn camera(&self, name: &str) -> Option<Camera> {
        let Pose { x, y, z, .. } = self.pose;
        let back = V3::default() - y;
        Some(match name {
            "end" => Camera {
                right: y,
                up: z,
                toward: x,
            },
            "edge" => Camera {
                right: x,
                up: z,
                toward: back,
            },
            "edge below" => Camera {
                right: y,
                up: V3::default() - x,
                toward: z,
            },
            _ => return None,
        })
    }

    pub(crate) fn names(&self) -> Vec<&'static str> {
        if self.through {
            return vec!["end"];
        }
        let wide = (self.high.0 - self.low.0) / (self.high.1 - self.low.1);
        let below = wide > 1.7 || self.across.1 > SQUARE;
        let side = wide <= 1.7 || self.across.0 > SQUARE;
        let edges = [(side, "edge"), (below, "edge below")];
        let edges = edges
            .iter()
            .filter(|(wanted, _)| *wanted)
            .map(|(_, name)| *name);
        std::iter::once("end").chain(edges).collect()
    }

    pub(crate) fn faces(&self, camera: &Camera) -> bool {
        self.pose.x.dot(camera.toward).abs() > 1.0 - 1e-9
    }
}

fn upright(outline: &Outline) -> bool {
    let points: Vec<Pair> = outline.vertices.iter().map(|v| (v.x, v.y)).collect();
    let level = |edge: arc_kernel::solid::Edge| {
        edge.round().is_none()
            && ((edge.a.0 - edge.b.0).abs() < SAME || (edge.a.1 - edge.b.1).abs() < SAME)
    };
    points.len() <= ROUGH && (regular(&points) || outline.edges().any(level))
}
