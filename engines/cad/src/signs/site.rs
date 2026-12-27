use arc_design::{Node, Value, edge};
use arc_solid::{Pose, Shape, V3};

use crate::camera::Camera;

const SIDES: [f64; 7] = [0.5, 0.3, 0.7, 0.15, 0.85, 0.05, 0.95];
const TURNS: [f64; 8] = [45.0, 135.0, 225.0, 315.0, 90.0, 0.0, 180.0, 270.0];

#[derive(Clone, Debug)]
pub(crate) enum Site {
    Ring {
        pose: Pose,
        a: (f64, f64),
        b: (f64, f64),
        out: (f64, f64),
    },
    Flat {
        corners: Vec<V3>,
        normal: V3,
    },
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Spot {
    pub(crate) at: V3,
    pub(crate) normal: Option<V3>,
}

type Pair = ((f64, f64), (f64, f64));

fn numbered(node: &Node, face: &str) -> Option<Pair> {
    match node.fact("outline") {
        Some(Value::List(items)) => edge(items, face),
        _ => None,
    }
}

fn ring(node: &Node, pose: Pose, shape: &Shape, face: &str) -> Option<Site> {
    let edges: Vec<Pair> = shape
        .outline()
        .edges()
        .filter(|edge| edge.round().is_none() && edge.length() > 1e-6)
        .map(|edge| (edge.a, edge.b))
        .filter(|(a, b)| a.1.max(b.1) > 1e-6)
        .collect();
    let (low, high) = shape.outline().bounds();
    let flat = |(a, b): &&Pair| (a.0 - b.0).abs() > 1e-6;
    let upright = |x: f64| {
        edges
            .iter()
            .filter(|(a, b)| (a.0 - x).abs() < 1e-6 && (b.0 - x).abs() < 1e-6)
            .max_by(|p, q| (p.0.1 - p.1.1).abs().total_cmp(&(q.0.1 - q.1.1).abs()))
            .copied()
    };
    let level = |pair: &Pair| f64::midpoint(pair.0.1, pair.1.1);
    let long = |pair: &Pair| (pair.0.0 - pair.1.0).abs();
    let (a, b) = match face {
        "start" => upright(low.0)?,
        "end" => upright(high.0)?,
        "side" => *edges
            .iter()
            .filter(flat)
            .filter(|pair| long(pair) > 0.3 * (high.0 - low.0))
            .max_by(|p, q| level(p).total_cmp(&level(q)))?,
        "bore" => *edges
            .iter()
            .filter(flat)
            .filter(|pair| level(pair) > 1e-6)
            .min_by(|p, q| level(p).total_cmp(&level(q)))?,
        _ => numbered(node, face)?,
    };
    let (dx, dr) = (b.0 - a.0, b.1 - a.1);
    let size = dx.hypot(dr);
    let way = (-dr / size, dx / size);
    let middle = (f64::midpoint(a.0, b.0), f64::midpoint(a.1, b.1));
    let test = (way.0.mul_add(1e-4, middle.0), way.1.mul_add(1e-4, middle.1));
    let sign = if shape.outline().contains(test.0, test.1) {
        -1.0
    } else {
        1.0
    };
    let sign = if node.cut { -sign } else { sign };
    Some(Site::Ring {
        pose,
        a,
        b,
        out: (sign * way.0, sign * way.1),
    })
}

fn flat(node: &Node, pose: Pose, shape: &Shape, length: f64, face: &str) -> Option<Site> {
    let (low, high) = shape.outline().bounds();
    let corners: Vec<(f64, f64)> = shape
        .outline()
        .vertices
        .iter()
        .map(|vertex| (vertex.x, vertex.y))
        .collect();
    let end = |x: f64| corners.iter().map(move |(y, z)| V3::new(x, *y, *z));
    let wall = |(a, b): Pair, normal: V3| {
        let spots = [(0.0, a), (0.0, b), (length, a), (length, b)];
        (
            spots.map(|(x, (y, z))| V3::new(x, y, z)).to_vec(),
            normal.unit(),
        )
    };
    let (found, normal) = match face {
        "start" => (end(0.0).collect(), -V3::X),
        "end" => (end(length).collect(), V3::X),
        "front" => wall((low, (low.0, high.1)), -V3::Y),
        "back" => wall(((high.0, low.1), high), V3::Y),
        "bottom" => wall((low, (high.0, low.1)), -V3::Z),
        "top" => wall(((low.0, high.1), high), V3::Z),
        _ => {
            let (a, b) = numbered(node, face)?;
            let way = V3::new(0.0, b.1 - a.1, a.0 - b.0).unit();
            let test = V3::new(
                length / 2.0,
                f64::midpoint(a.0, b.0),
                f64::midpoint(a.1, b.1),
            ) + way * 1e-4;
            wall((a, b), if shape.contains(test) { -way } else { way })
        }
    };
    let normal = pose.turn(normal);
    Some(Site::Flat {
        corners: found.into_iter().map(|p| pose.apply(p)).collect(),
        normal: if node.cut { -normal } else { normal },
    })
}

fn way(face: &str) -> Option<V3> {
    match face {
        "left" => Some(-V3::X),
        "right" => Some(V3::X),
        "front" => Some(-V3::Y),
        "back" => Some(V3::Y),
        "bottom" => Some(-V3::Z),
        "top" => Some(V3::Z),
        _ => None,
    }
}

fn turned<'f>(node: &Node, piece: &Pose, face: &'f str) -> &'f str {
    let Some(way) = way(face).filter(|_| node.of == "block") else {
        return face;
    };
    let names = [
        ("start", -V3::X),
        ("end", V3::X),
        ("front", -V3::Y),
        ("back", V3::Y),
        ("bottom", -V3::Z),
        ("top", V3::Z),
    ];
    let own = names
        .into_iter()
        .find(|(_, local)| piece.turn(*local).dot(way) > 1.0 - 1e-6);
    own.map_or(face, |(name, _)| name)
}

impl Site {
    pub(crate) fn new(node: &Node, pose: &Pose, face: &str) -> Option<Self> {
        let [piece] = node.pieces.as_slice() else {
            return None;
        };
        let face = turned(node, &piece.pose, face);
        let pose = pose.then(&piece.pose);
        match &piece.shape {
            Shape::Turn { .. } => ring(node, pose, &piece.shape, face),
            Shape::Extrude { length, .. } => flat(node, pose, &piece.shape, *length, face),
        }
    }

    pub(crate) fn crosses(&self, x: f64) -> bool {
        let spots: Vec<f64> = match self {
            Self::Ring { pose, a, b, .. } => {
                let aside = pose.x.x.mul_add(-pose.x.x, 1.0).max(0.0).sqrt();
                let ends = [a, b].into_iter();
                ends.flat_map(|(along, r)| {
                    let middle = pose.apply(V3::X * *along).x;
                    [middle - r * aside, middle + r * aside]
                })
                .collect()
            }
            Self::Flat { corners, .. } => corners.iter().map(|corner| corner.x).collect(),
        };
        spots.iter().any(|spot| *spot < x) && spots.iter().any(|spot| *spot > x)
    }

    pub(super) const fn round(&self) -> bool {
        matches!(self, Self::Ring { .. })
    }

    pub(super) fn core(&self) -> Option<Spot> {
        match self {
            Self::Ring { pose, a, b, out } if (a.0 - b.0).abs() < 1e-6 => Some(Spot {
                at: pose.apply(V3::X * a.0),
                normal: Some(pose.x * out.0.signum()),
            }),
            _ => None,
        }
    }

    pub(super) fn spots(&self, camera: &Camera) -> Vec<Spot> {
        match self {
            Self::Ring { pose, a, b, out } => {
                let along = pose.x.dot(camera.toward).abs();
                let at = |t: f64| ((b.0 - a.0).mul_add(t, a.0), (b.1 - a.1).mul_add(t, a.1));
                if along < 1e-6 {
                    let side = pose.x.cross(camera.toward).unit();
                    let spot = |t: f64, side: V3| {
                        let (x, r) = at(t);
                        Spot {
                            at: pose.apply(V3::X * x) + side * r,
                            normal: Some((pose.x * out.0 + side * out.1).unit()),
                        }
                    };
                    return SIDES
                        .iter()
                        .flat_map(|t| [spot(*t, -side), spot(*t, side)])
                        .collect();
                }
                if along > 1.0 - 1e-6 && out.1.abs() > 0.5 {
                    let (x, r) = at(0.5);
                    let spot = |turn: &f64| {
                        let (sin, cos) = turn.to_radians().sin_cos();
                        let way = camera.right * cos + camera.up * sin;
                        Spot {
                            at: pose.apply(V3::X * x) + way * r,
                            normal: Some(way * out.1.signum()),
                        }
                    };
                    return TURNS.iter().map(spot).collect();
                }
                Vec::new()
            }
            Self::Flat { corners, normal } => {
                let facing = normal.dot(camera.toward);
                let count = corners.iter().fold(0.0, |sum, _| sum + 1.0);
                let middle = corners.iter().fold(V3::default(), |sum, p| sum + *p) * (1.0 / count);
                if facing.abs() < 1e-6 {
                    let way = normal.cross(camera.toward).unit();
                    let reach = corners.iter().map(|p| way.dot(*p - middle));
                    let low = reach.clone().fold(f64::MAX, f64::min);
                    let high = reach.fold(f64::MIN, f64::max);
                    return SIDES
                        .iter()
                        .map(|t| Spot {
                            at: middle + way * (high - low).mul_add(*t, low),
                            normal: Some(*normal),
                        })
                        .collect();
                }
                if facing > 1.0 - 1e-6 {
                    return vec![Spot {
                        at: middle,
                        normal: None,
                    }];
                }
                Vec::new()
            }
        }
    }
}
