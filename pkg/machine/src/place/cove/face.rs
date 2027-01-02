use std::f64::consts::{FRAC_PI_2, PI, TAU};

use arc_kernel::solid::{Edge, Outline, Pose, Shape, V3};

const SAME: f64 = 1e-9;
const PEEK: f64 = 1e-6;
const FLAT: f64 = 0.05;
const NICK: f64 = 0.01;

#[derive(Clone, Copy, Debug)]
pub(super) struct Rim {
    pub(super) face: Pose,
    pub(super) edge: Edge,
    pub(super) lean: Option<f64>,
    pub(super) turn: f64,
    pub(super) still: bool,
}

impl Rim {
    pub(super) fn at(&self, s: f64) -> V3 {
        let (y, z) = self.edge.at(s);
        self.face.apply(V3::new(0.0, y, z))
    }

    pub(super) fn out(&self, s: f64) -> V3 {
        let (y, z) = self.edge.normal(s);
        let sign = if self.edge.bulge < -SAME { -1.0 } else { 1.0 };
        self.face.turn(V3::new(0.0, y, z)) * sign
    }

    pub(super) fn up(&self) -> V3 {
        -self.face.x
    }

    pub(super) fn inset(&self, far: f64) -> Self {
        let (y, z) = self.edge.normal(0.5);
        let moved = |p: (f64, f64)| (y.mul_add(-far, p.0), z.mul_add(-far, p.1));
        Self {
            edge: Edge {
                a: moved(self.edge.a),
                b: moved(self.edge.b),
                ..self.edge
            },
            ..*self
        }
    }

    pub(super) fn length(&self) -> f64 {
        self.edge.length()
    }

    pub(super) fn upright(&self) -> bool {
        self.lean
            .is_some_and(|lean| (lean - FRAC_PI_2).abs() < 1e-6)
    }
}

pub(super) fn turned(before: &Edge, after: &Edge) -> f64 {
    let way = |edge: &Edge, s: f64| {
        let (y, z) = edge.normal(s);
        let sign = if edge.bulge < -SAME { -1.0 } else { 1.0 };
        (y * sign, z * sign)
    };
    let (a, b) = (way(before, 1.0), way(after, 0.0));
    a.0.mul_add(b.1, -(a.1 * b.0))
        .atan2(a.0.mul_add(b.0, a.1 * b.1))
}

fn back(edges: &[Edge], place: impl Fn((f64, f64)) -> (f64, f64)) -> Vec<Edge> {
    let edge = |edge: &Edge| Edge {
        a: place(edge.b),
        b: place(edge.a),
        bulge: -edge.bulge,
        kind: edge.kind,
    };
    edges.iter().rev().map(edge).collect()
}

fn round(outline: &Outline) -> Vec<Edge> {
    let edges: Vec<Edge> = outline
        .edges()
        .filter(|edge| edge.length() > SAME)
        .collect();
    let area: f64 = outline
        .chords(1e-2)
        .iter()
        .map(|(a, b)| a.0.mul_add(b.1, -(b.0 * a.1)))
        .sum();
    if area < 0.0 {
        back(&edges, |p| p)
    } else {
        edges
    }
}

fn mirrored(edges: &[Edge]) -> Vec<Edge> {
    let flip = back(edges, |(y, z)| (y, -z)).into_iter();
    flip.map(|edge| Edge {
        bulge: -edge.bulge,
        ..edge
    })
    .collect()
}

fn loops(face: Pose, edges: &[Edge], leans: impl Fn(usize) -> Option<f64>) -> Vec<Rim> {
    let next = edges.iter().cycle().skip(1);
    let each = edges.iter().zip(next).enumerate();
    each.map(|(index, (edge, next))| Rim {
        face,
        edge: *edge,
        lean: leans(index),
        turn: turned(edge, next),
        still: false,
    })
    .collect()
}

#[derive(Clone, Copy, Debug)]
struct Side {
    at: f64,
    lean: Option<f64>,
}

#[derive(Clone, Copy, Debug)]
struct Hit {
    at: f64,
    drift: Option<f64>,
}

impl Hit {
    fn side(self, out: f64) -> Side {
        let Some(drift) = self.drift else {
            return Side {
                at: self.at,
                lean: None,
            };
        };
        let lean = 1.0_f64.atan2(drift * out);
        Side {
            at: drift.mul_add(-PEEK, self.at),
            lean: (FLAT..PI - FLAT).contains(&lean).then_some(lean),
        }
    }
}

fn dot(a: (f64, f64), b: (f64, f64)) -> f64 {
    a.0.mul_add(b.0, a.1 * b.1)
}

fn hits(outline: &Outline, level: f64, (along, up): ((f64, f64), (f64, f64))) -> Vec<Hit> {
    let mut out = Vec::new();
    for edge in outline.edges() {
        let Some(round) = edge.round() else {
            let (a, b) = (dot(edge.a, up), dot(edge.b, up));
            if (a > level) != (b > level) {
                let from = dot(edge.a, along);
                let drift = (dot(edge.b, along) - from) / (b - a);
                out.push(Hit {
                    at: drift.mul_add(level - a, from),
                    drift: Some(drift),
                });
            }
            continue;
        };
        let high = level - dot(round.center, up);
        let wide = round.radius.mul_add(round.radius, -(high * high));
        if wide <= 0.0 {
            continue;
        }
        let middle = dot(round.center, along);
        for side in [-wide.sqrt(), wide.sqrt()] {
            let way = (
                along.0.mul_add(side, up.0 * high),
                along.1.mul_add(side, up.1 * high),
            );
            let on = |s: &f64| {
                let p = edge.at(*s);
                let (x, y) = (p.0 - round.center.0 - way.0, p.1 - round.center.1 - way.1);
                x.hypot(y) < 1e-6
            };
            if edge.facing(way).iter().any(on) {
                out.push(Hit {
                    at: middle + side,
                    drift: None,
                });
            }
        }
    }
    out.sort_by(|a, b| a.at.total_cmp(&b.at));
    out
}

fn prism(outline: &Outline, length: f64, plane: &Pose, out: &mut Vec<Vec<Rim>>) {
    let (at, up) = (plane.at, plane.x);
    if up.x.abs() > 1.0 - 1e-9 {
        let x = up.x.signum().mul_add(PEEK, at.x);
        if x > 0.0 && x < length {
            let edges = round(outline);
            let edges = if up.x > 0.0 { mirrored(&edges) } else { edges };
            let face = Pose::new(V3::X * at.x, V3::X * -up.x.signum(), V3::Y);
            out.push(loops(face, &edges, |_| Some(FRAC_PI_2)));
        }
        return;
    }
    if up.x.abs() > 1e-9 {
        return;
    }
    let mut face = Pose::new(V3::default(), -up, V3::X);
    let level = up.dot(at);
    face.at = up * level;
    let frame = ((face.z.y, face.z.z), (up.y, up.z));
    for [low, high] in hits(outline, level + PEEK, frame).as_chunks::<2>().0 {
        let (low, high) = (low.side(-1.0), high.side(1.0));
        let corners = [
            (0.0, low.at),
            (length, low.at),
            (length, high.at),
            (0.0, high.at),
        ];
        let sides: Vec<Edge> = Outline::polygon(&corners).edges().collect();
        out.push(loops(face, &sides, |index| match index {
            0 => low.lean,
            2 => high.lean,
            _ => Some(FRAC_PI_2),
        }));
    }
}

fn spun(outline: &Outline, plane: &Pose, out: &mut Vec<Vec<Rim>>) {
    let sign = plane.x.x.signum();
    if plane.x.x.abs() < 1.0 - 1e-9 {
        return;
    }
    let frame = ((0.0, 1.0), (sign, 0.0));
    let found = hits(outline, sign.mul_add(plane.at.x, PEEK), frame);
    let Some(side) = found.last().map(|hit| hit.side(1.0)) else {
        return;
    };
    if side.at < PEEK {
        return;
    }
    let face = Pose::new(V3::X * plane.at.x, V3::X * -sign, V3::Y);
    let circle: Vec<Edge> = Outline::circle(0.0, 0.0, side.at).edges().collect();
    out.push(loops(face, &circle, |_| side.lean));
}

pub(super) fn sections(shape: &Shape, plane: &Pose) -> Vec<Vec<Rim>> {
    let mut out = Vec::new();
    match shape {
        Shape::Extrude { outline, length } => prism(outline, *length, plane, &mut out),
        Shape::Turn { outline, sweep } if *sweep >= TAU => spun(outline, plane, &mut out),
        Shape::Turn { .. } | Shape::Loft { .. } | Shape::Sweep { .. } | Shape::Shell { .. } => {}
    }
    out
}

pub(super) fn planes(shape: &Shape) -> Vec<Pose> {
    let face = |at: V3, out: V3| Pose::new(at, out, out.normal());
    match shape {
        Shape::Extrude { outline, length } => {
            let edges = round(outline);
            let beside = edges.first().map_or((0.0, 0.0), |edge| {
                let ((y, z), (across, up)) = (edge.at(0.5), edge.normal(0.5));
                let sign = if edge.bulge < -SAME { -NICK } else { NICK };
                (across.mul_add(-sign, y), up.mul_add(-sign, z))
            });
            let end = |x: f64| V3::new(x, beside.0, beside.1);
            let ends = [face(end(0.0), -V3::X), face(end(*length), V3::X)];
            let flat = edges.into_iter().filter(|edge| edge.bulge.abs() < SAME);
            let sides = flat.map(|edge| {
                let ((y, z), (across, up)) = (edge.at(0.5), edge.normal(0.5));
                face(V3::new(length / 2.0, y, z), V3::new(0.0, across, up))
            });
            ends.into_iter().chain(sides).collect()
        }
        Shape::Turn { outline, .. } => {
            let level = |edge: &Edge| {
                edge.bulge.abs() < SAME
                    && (edge.a.0 - edge.b.0).abs() < SAME
                    && edge.length() > SAME
            };
            let edges = outline.edges().filter(level);
            edges
                .flat_map(|edge| {
                    let at = V3::X * edge.a.0;
                    [face(at, V3::X), face(at, -V3::X)]
                })
                .collect()
        }
        Shape::Loft { .. } | Shape::Sweep { .. } | Shape::Shell { .. } => Vec::new(),
    }
}
