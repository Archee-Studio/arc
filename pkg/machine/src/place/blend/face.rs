use std::f64::consts::TAU;

use arc_kernel::solid::{Edge, Leaf, Pose, Shape, V3};

use super::elem::{Elem, P, unit};

const SAME: f64 = 1e-9;

#[derive(Clone, Copy, Debug)]
pub(super) enum Skin {
    Flat { at: V3, out: V3 },
    Spun { at: V3, axis: V3, line: Elem },
}

impl Skin {
    fn spot(p: V3, at: V3, axis: V3) -> P {
        let x = (p - at).dot(axis);
        (x, (p - at - axis * x).size())
    }

    pub(super) fn off(&self, p: V3) -> f64 {
        match self {
            Self::Flat { at, out } => out.dot(p - *at).abs(),
            Self::Spun { at, axis, line } => line.off(Self::spot(p, *at, *axis)),
        }
    }

    pub(super) fn normal(&self, p: V3) -> V3 {
        match self {
            Self::Flat { out, .. } => *out,
            Self::Spun { at, axis, line } => {
                let spot = Self::spot(p, *at, *axis);
                let radial = (p - *at - *axis * spot.0).unit();
                let way = line.way(line.foot(spot));
                (*axis * -way.1 + radial * way.0).unit()
            }
        }
    }

    pub(super) fn lies(&self, face: &Pose) -> bool {
        self.off(face.at) < 1e-6 && self.normal(face.at).dot(face.x).abs() > 1.0 - 1e-6
    }
}

fn profile(edge: &Edge) -> Elem {
    edge.round().map_or_else(
        || Elem::Line {
            at: edge.a,
            way: unit((edge.b.0 - edge.a.0, edge.b.1 - edge.a.1)),
        },
        |round| Elem::Arc {
            center: round.center,
            r: round.radius,
        },
    )
}

fn prism(leaf: &Leaf, edge: &Edge) -> Skin {
    let pose = &leaf.pose;
    edge.round().map_or_else(
        || {
            let (y, z) = edge.normal(0.5);
            Skin::Flat {
                at: pose.apply(V3::new(0.0, edge.a.0, edge.a.1)),
                out: pose.turn(V3::new(0.0, y, z)),
            }
        },
        |round| Skin::Spun {
            at: pose.apply(V3::new(0.0, round.center.0, round.center.1)),
            axis: pose.x,
            line: Elem::Line {
                at: (0.0, round.radius),
                way: (1.0, 0.0),
            },
        },
    )
}

fn turned(leaf: &Leaf, edge: &Edge) -> Option<Skin> {
    if edge.a.1.max(edge.b.1) < SAME {
        return None;
    }
    let level = edge.round().is_none() && (edge.a.0 - edge.b.0).abs() < SAME;
    Some(if level {
        Skin::Flat {
            at: leaf.pose.apply(V3::X * edge.a.0),
            out: leaf.pose.x,
        }
    } else {
        Skin::Spun {
            at: leaf.pose.at,
            axis: leaf.pose.x,
            line: profile(edge),
        }
    })
}

pub(super) fn skins(leaf: &Leaf) -> Vec<Skin> {
    let shells: Vec<Leaf> = leaf.shells().collect();
    let own = std::iter::once(leaf).chain(&shells);
    own.flat_map(bare).collect()
}

fn bare(leaf: &Leaf) -> Vec<Skin> {
    let pose = &leaf.pose;
    let edges = leaf.shape.outline().edges();
    let edges = edges.filter(|edge| edge.length() > SAME);
    match &leaf.shape {
        Shape::Extrude { length, .. } => {
            let end = |x: f64| Skin::Flat {
                at: pose.apply(V3::X * x),
                out: pose.x,
            };
            let sides = edges.map(|edge| prism(leaf, &edge));
            [end(0.0), end(*length)].into_iter().chain(sides).collect()
        }
        Shape::Turn { sweep, .. } => {
            let mut out: Vec<Skin> = edges.filter_map(|edge| turned(leaf, &edge)).collect();
            if *sweep < TAU {
                out.extend([0.0, *sweep].map(|angle| {
                    let (sin, cos) = angle.sin_cos();
                    Skin::Flat {
                        at: pose.at,
                        out: pose.turn(V3::new(0.0, -sin, cos)),
                    }
                }));
            }
            out
        }
        Shape::Loft { .. } | Shape::Sweep { .. } | Shape::Shell { .. } => Vec::new(),
    }
}
