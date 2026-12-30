use std::f64::consts::FRAC_PI_2;

use arc_kernel::solid::{Edge, FeatureKind, Outline, Pose, Shape, V3, Vertex};

use super::Raw;
use super::bevel::Bevel;
use crate::value::Wrong;

const OVER: f64 = 1.0;

#[derive(Clone, Copy, Debug)]
pub(super) struct Trim {
    pub(super) size: Bevel,
    pub(super) round: bool,
    pub(super) last: bool,
    pub(super) wall: Wall,
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Wall {
    pub(super) inward: f64,
    pub(super) lean: f64,
}

impl Trim {
    fn feature_kind(self) -> FeatureKind {
        if self.round {
            FeatureKind::Round
        } else {
            FeatureKind::Chamfer
        }
    }

    fn reach(self) -> f64 {
        let half = f64::midpoint(FRAC_PI_2, self.wall.lean);
        self.size.along / half.tan()
    }

    fn deep(self) -> f64 {
        let deep = if self.round {
            self.reach()
        } else {
            self.size.deep
        };
        self.wall.inward + deep
    }

    fn profile(self, length: f64, over: f64) -> Vec<(f64, f64, f64)> {
        let (Bevel { along, .. }, Wall { inward, lean }) = (self.size, self.wall);
        let deep = self.deep();
        let points = if self.round {
            let bulge = -((FRAC_PI_2 - lean) / 4.0).tan();
            let (sin, cos) = lean.sin_cos();
            let (beside, low) = (self.reach().mul_add(-sin, inward), self.reach() * cos);
            vec![
                (beside, low, bulge),
                (deep, 0.0, 0.0),
                (deep, -OVER, 0.0),
                (-over, -OVER, 0.0),
                (-over, low, 0.0),
            ]
        } else {
            let slope = along / lean.tan().mul_add(along, self.size.deep);
            vec![
                (-over, slope.mul_add(over + deep, 0.0), 0.0),
                (OVER / slope + deep, -OVER, 0.0),
                (-over, -OVER, 0.0),
            ]
        };
        points
            .into_iter()
            .map(|(inward, depth, bulge)| {
                if self.last {
                    (inward, length - depth, bulge)
                } else {
                    (inward, depth, -bulge)
                }
            })
            .collect()
    }
}

fn profile_kinds(count: usize, kind: FeatureKind) -> Vec<FeatureKind> {
    let mut kinds = vec![FeatureKind::Plain; count];
    if let Some(first) = kinds.first_mut() {
        *first = kind;
    }
    kinds
}

fn along(edge: &Edge, profile: &[(f64, f64, f64)], more: (f64, f64), kind: FeatureKind) -> Raw {
    let way = V3::new(0.0, edge.b.0 - edge.a.0, edge.b.1 - edge.a.1);
    let size = way.size();
    let way = way.unit();
    let inward = V3::X.cross(way);
    let at = V3::new(0.0, edge.a.0, edge.a.1) - way * more.0;
    let vertices = profile.iter().map(|(inward, x, bulge)| Vertex {
        x: *inward,
        y: *x,
        bulge: *bulge,
    });
    Raw {
        shape: Shape::Extrude {
            outline: Outline {
                vertices: vertices.collect(),
            },
            length: size + more.0 + more.1,
        },
        pose: Pose::new(at, way, inward),
        hollow: true,
        trims: Vec::new(),
        kind,
        edge_kinds: profile_kinds(profile.len(), kind),
    }
}

fn around(edge: &Edge, trim: Trim, length: f64) -> Result<Option<Raw>, Wrong> {
    let Some(round) = edge.round() else {
        return Ok(None);
    };
    let outer = round.sweep > 0.0;
    if outer && trim.deep() > round.radius + 1e-9 {
        return Err(Wrong::new(
            "the rounded or chamfered end is larger than the corner radius",
            "make it smaller than the radius of the corners",
        ));
    }
    let over = if outer {
        OVER
    } else {
        OVER.min(round.radius / 2.0)
    };
    let profile = trim.profile(length, over);
    let kind = trim.feature_kind();
    let edge_kinds = profile_kinds(profile.len(), kind);
    let vertices = profile.into_iter().map(|(inward, x, bulge)| {
        let turn = if outer { -1.0 } else { 1.0 };
        Vertex {
            x,
            y: inward.mul_add(turn, round.radius).max(0.0),
            bulge: -bulge * turn,
        }
    });
    let from = if outer {
        round.from
    } else {
        round.from + round.sweep
    };
    let (sin, cos) = from.sin_cos();
    Ok(Some(Raw {
        shape: Shape::Turn {
            outline: Outline {
                vertices: vertices.collect(),
            },
            sweep: round.sweep.abs(),
        },
        pose: Pose::new(
            V3::new(0.0, round.center.0, round.center.1),
            V3::X,
            V3::new(0.0, cos, sin),
        ),
        hollow: true,
        trims: Vec::new(),
        kind,
        edge_kinds,
    }))
}

fn turn(before: &Edge, after: &Edge) -> f64 {
    let way = |edge: &Edge, s: f64| {
        let (y, z) = edge.normal(s);
        let sign = edge.round().map_or(1.0, |round| round.sweep.signum());
        (y * sign, z * sign)
    };
    let (a, b) = (way(before, 1.0), way(after, 0.0));
    a.0.mul_add(b.1, -(a.1 * b.0))
        .atan2(a.0.mul_add(b.0, a.1 * b.1))
}

pub(super) fn trims(outline: &Outline, length: f64, trim: Trim) -> Result<Vec<Raw>, Wrong> {
    let mut edges: Vec<Edge> = outline.edges().collect();
    let area: f64 = outline
        .chords(1e-2)
        .iter()
        .map(|(a, b)| a.0.mul_add(b.1, -(b.0 * a.1)))
        .sum();
    if area < 0.0 {
        edges = edges
            .iter()
            .rev()
            .map(|edge| Edge {
                a: edge.b,
                b: edge.a,
                bulge: -edge.bulge,
                kind: edge.kind,
            })
            .collect();
    }
    let turns: Vec<f64> = edges
        .iter()
        .zip(edges.iter().cycle().skip(1))
        .map(|(a, b)| turn(a, b))
        .collect();
    if turns.iter().any(|turn| *turn < -1e-6) {
        return Err(Wrong::new(
            "an inner corner of this outline is sharp, so its end cannot be rounded or chamfered",
            "give that corner a radius: [10 mm, 20 mm, 2 mm]",
        ));
    }
    let more = |turn: f64| {
        if turn > 1e-6 {
            2.0 * trim.deep() + OVER
        } else {
            0.0
        }
    };
    let before = turns.iter().cycle().skip(turns.len().saturating_sub(1));
    let mut out = Vec::new();
    for ((edge, before), after) in edges.iter().zip(before).zip(&turns) {
        out.push(match around(edge, trim, length)? {
            Some(raw) => raw,
            None => along(
                edge,
                &trim.profile(length, OVER),
                (more(*before), more(*after)),
                trim.feature_kind(),
            ),
        });
    }
    Ok(out)
}
