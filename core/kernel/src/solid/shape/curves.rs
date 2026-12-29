use std::f64::consts::{FRAC_PI_2, TAU};

use super::Shape;
use crate::solid::curve::Curve;
use crate::solid::kind::{FeatureKind, TaggedCurve};
use crate::solid::outline::{Edge, Point};
use crate::solid::vector::V3;

pub(crate) type Ruling<'a> = Box<dyn Fn(f64) -> Curve + 'a>;

const FINE: i32 = 64;
const EDGE: f64 = 1e-9;

fn resolve_kind(base: FeatureKind, kinds: &[FeatureKind], index: usize) -> FeatureKind {
    kinds
        .get(index)
        .copied()
        .filter(|kind| !kind.is_plain())
        .unwrap_or(base)
}

fn ring_kind(base: FeatureKind, kinds: &[FeatureKind], index: usize, count: usize) -> FeatureKind {
    let outgoing = kinds.get(index).copied().filter(|kind| !kind.is_plain());
    if let Some(kind) = outgoing {
        return kind;
    }
    if count > 0 {
        let prev = (index + count - 1) % count;
        if let Some(kind) = kinds.get(prev).copied().filter(|kind| !kind.is_plain()) {
            return kind;
        }
    }
    base
}

fn tagged(curve: Curve, kind: FeatureKind) -> TaggedCurve {
    TaggedCurve { curve, kind }
}

fn flat(edge: &Edge, place: impl Fn(Point) -> V3) -> Curve {
    let Some(round) = edge.round() else {
        return Curve::Line {
            a: place(edge.a),
            b: place(edge.b),
        };
    };
    let center = place(round.center);
    let spoke = |angle: f64| {
        place((
            round.radius.mul_add(angle.cos(), round.center.0),
            round.radius.mul_add(angle.sin(), round.center.1),
        )) - center
    };
    Curve::Arc {
        center,
        u: spoke(round.from),
        v: spoke(round.from + FRAC_PI_2),
        sweep: round.sweep,
    }
}

fn ring(x: f64, r: f64, sweep: f64) -> Curve {
    Curve::Arc {
        center: V3::new(x, 0.0, 0.0),
        u: V3::Y * r,
        v: V3::Z * r,
        sweep,
    }
}

fn spin(angle: f64) -> impl Fn(Point) -> V3 {
    let (sin, cos) = angle.sin_cos();
    move |(x, r)| V3::new(x, r * cos, r * sin)
}

fn cut(x: f64) -> impl Fn(Point) -> V3 {
    move |(y, z)| V3::new(x, y, z)
}

fn turned(edge: &Edge, way: V3, sweep: f64, edge_kind: FeatureKind, out: &mut Vec<TaggedCurve>) {
    if edge.a.1.max(edge.b.1) < 1e-9 {
        return;
    }
    let across = way.y.hypot(way.z);
    let within = |angle: f64| {
        let turn = angle.rem_euclid(TAU);
        turn < sweep + EDGE || turn > TAU - EDGE
    };
    if across < 1e-9 {
        for s in edge.facing((0.0, 1.0)) {
            let (x, r) = edge.at(s);
            out.push(tagged(ring(x, r, sweep), edge_kind));
        }
        return;
    }
    let toward = way.z.atan2(way.y);
    let angle = |s: f64| {
        let (nx, nr) = edge.normal(s);
        let cos = -nx * way.x / (nr * across);
        (cos.abs() <= 1.0).then(|| cos.acos())
    };
    if edge.round().is_none() || way.x.abs() < 1e-9 {
        if let Some(turn) = angle(0.5) {
            out.extend(
                [toward + turn, toward - turn]
                    .into_iter()
                    .filter(|angle| within(*angle))
                    .map(|angle| tagged(flat(edge, spin(angle)), edge_kind)),
            );
        }
        if way.x.abs() < 1e-9 {
            for s in edge.facing((1.0, 0.0)) {
                let (x, r) = edge.at(s);
                out.push(tagged(ring(x, r, sweep), edge_kind));
            }
        }
        return;
    }
    for side in [1.0_f64, -1.0] {
        let mut run = Vec::new();
        for step in 0..=FINE {
            let s = f64::from(step) / f64::from(FINE);
            let found = angle(s)
                .map(|turn| side.mul_add(turn, toward))
                .filter(|angle| within(*angle));
            match found {
                Some(angle) => run.push(spin(angle)(edge.at(s))),
                None if run.len() > 1 => {
                    out.push(tagged(Curve::Trace(std::mem::take(&mut run)), edge_kind));
                }
                None => run.clear(),
            }
        }
        if run.len() > 1 {
            out.push(tagged(Curve::Trace(run), edge_kind));
        }
    }
}

impl Shape {
    #[must_use]
    pub fn edges(&self) -> Vec<Curve> {
        self.edges_with_kinds(FeatureKind::Plain, &[])
            .into_iter()
            .map(|item| item.curve)
            .collect()
    }

    #[must_use]
    pub(crate) fn edges_with_kinds(
        &self,
        base: FeatureKind,
        kinds: &[FeatureKind],
    ) -> Vec<TaggedCurve> {
        let mut out = Vec::new();
        match self {
            Self::Extrude { outline, length } => {
                let count = outline.vertices.len();
                for (index, edge) in outline.edges().enumerate() {
                    let line_kind = ring_kind(base, kinds, index, count);
                    let edge_kind = resolve_kind(base, kinds, index);
                    out.push(tagged(
                        Curve::Line {
                            a: cut(0.0)(edge.a),
                            b: cut(*length)(edge.a),
                        },
                        line_kind,
                    ));
                    out.push(tagged(flat(&edge, cut(0.0)), edge_kind));
                    out.push(tagged(flat(&edge, cut(*length)), edge_kind));
                }
            }
            Self::Turn { outline, sweep } => {
                let count = outline.vertices.len();
                for (index, edge) in outline.edges().enumerate() {
                    let (x, r) = edge.a;
                    if r > 1e-9 {
                        out.push(tagged(
                            ring(x, r, *sweep),
                            ring_kind(base, kinds, index, count),
                        ));
                    }
                    if *sweep < TAU {
                        let edge_kind = resolve_kind(base, kinds, index);
                        out.push(tagged(flat(&edge, spin(0.0)), edge_kind));
                        out.push(tagged(flat(&edge, spin(*sweep)), edge_kind));
                    }
                }
            }
        }
        out
    }

    #[must_use]
    pub fn profile(&self, way: V3) -> Vec<Curve> {
        self.profile_with_kinds(way, FeatureKind::Plain, &[])
            .into_iter()
            .map(|item| item.curve)
            .collect()
    }

    #[must_use]
    pub(crate) fn profile_with_kinds(
        &self,
        way: V3,
        base: FeatureKind,
        kinds: &[FeatureKind],
    ) -> Vec<TaggedCurve> {
        let Self::Extrude { outline, length } = self else {
            return Vec::new();
        };
        if way.y.hypot(way.z) > 1e-9 {
            return Vec::new();
        }
        outline
            .edges()
            .enumerate()
            .filter(|(_, edge)| edge.round().is_some())
            .map(|(index, edge)| {
                tagged(
                    flat(&edge, cut(0.5 * length)),
                    resolve_kind(base, kinds, index),
                )
            })
            .collect()
    }

    #[must_use]
    pub fn silhouettes(&self, way: V3) -> Vec<Curve> {
        self.silhouettes_with_kinds(way, FeatureKind::Plain, &[])
            .into_iter()
            .map(|item| item.curve)
            .collect()
    }

    #[must_use]
    pub(crate) fn silhouettes_with_kinds(
        &self,
        way: V3,
        base: FeatureKind,
        kinds: &[FeatureKind],
    ) -> Vec<TaggedCurve> {
        let mut out = Vec::new();
        match self {
            Self::Extrude { outline, length } => {
                if way.y.hypot(way.z) < 1e-9 {
                    return out;
                }
                for (index, edge) in outline.edges().enumerate() {
                    let edge_kind = resolve_kind(base, kinds, index);
                    for s in edge.facing((-way.z, way.y)) {
                        let p = edge.at(s);
                        out.push(tagged(
                            Curve::Line {
                                a: cut(0.0)(p),
                                b: cut(*length)(p),
                            },
                            edge_kind,
                        ));
                    }
                }
            }
            Self::Turn { outline, sweep } => {
                for (index, edge) in outline.edges().enumerate() {
                    let edge_kind = resolve_kind(base, kinds, index);
                    turned(&edge, way, *sweep, edge_kind, &mut out);
                }
            }
        }
        out
    }

    pub(crate) fn rulings(&self) -> Vec<Ruling<'_>> {
        let mut out: Vec<Ruling<'_>> = Vec::new();
        match self {
            Self::Extrude { outline, length } => {
                for edge in outline.edges() {
                    out.push(Box::new(move |s| {
                        let p = edge.at(s);
                        Curve::Line {
                            a: cut(0.0)(p),
                            b: cut(*length)(p),
                        }
                    }));
                    out.push(Box::new(move |s| flat(&edge, cut(s * length))));
                }
                let (low, high) = outline.bounds();
                for x in [0.0, *length] {
                    out.push(Box::new(move |s| {
                        let z = (high.1 - low.1).mul_add(s, low.1);
                        Curve::Line {
                            a: V3::new(x, low.0, z),
                            b: V3::new(x, high.0, z),
                        }
                    }));
                    out.push(Box::new(move |s| {
                        let y = (high.0 - low.0).mul_add(s, low.0);
                        Curve::Line {
                            a: V3::new(x, y, low.1),
                            b: V3::new(x, y, high.1),
                        }
                    }));
                }
            }
            Self::Turn { outline, sweep } => {
                for edge in outline.edges().filter(|edge| edge.a.1.max(edge.b.1) > 1e-9) {
                    out.push(Box::new(move |s| flat(&edge, spin(s * sweep))));
                    out.push(Box::new(move |s| {
                        let (x, r) = edge.at(s);
                        ring(x, r, *sweep)
                    }));
                }
            }
        }
        out
    }
}
