mod runs;

use arc_kernel::solid::V3;

use super::elem::{Elem, P, Wedge, unit};
use super::face::Skin;

#[derive(Clone, Copy, Debug)]
pub(super) enum Track {
    Line { at: V3, way: V3 },
    Ring { at: V3, axis: V3, r: f64 },
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Edge {
    pub(super) track: Track,
    side: V3,
    pub(super) a: Elem,
    pub(super) b: Elem,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Corner {
    pub(super) wedge: Wedge,
    pub(super) hollow: bool,
}

#[derive(Clone, Copy, Debug)]
pub(super) enum End {
    First,
    Last,
}

impl End {
    pub(super) const BOTH: [Self; 2] = [Self::First, Self::Last];
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Run {
    pub(super) edge: Edge,
    pub(super) corner: Corner,
    pub(super) from: f64,
    pub(super) to: f64,
    pub(super) full: bool,
}

pub(super) enum Met {
    Edges(Vec<Edge>),
    Curved,
}

fn flats((at, out): (V3, V3), (b, other): (V3, V3)) -> Vec<Edge> {
    let way = out.cross(other);
    let size = way.dot(way);
    if size < 1e-12 {
        return Vec::new();
    }
    let (one, two) = (out.dot(at), other.dot(b));
    let spot = (other.cross(way) * one + way.cross(out) * two) * (1.0 / size);
    let way = way.unit();
    let side = out;
    let up = way.cross(side);
    let flat = |n: V3| Elem::Line {
        at: (0.0, 0.0),
        way: unit((-n.dot(up), n.dot(side))),
    };
    vec![Edge {
        track: Track::Line { at: spot, way },
        side,
        a: flat(out),
        b: flat(other),
    }]
}

fn ring(at: V3, axis: V3, (x, r): P, a: &Elem, b: &Elem) -> Option<Edge> {
    (r > 1e-6).then(|| Edge {
        track: Track::Ring {
            at: at + axis * x,
            axis,
            r,
        },
        side: axis.normal(),
        a: a.shifted((-x, 0.0)),
        b: b.shifted((-x, 0.0)),
    })
}

const fn bar(line: &Elem) -> Option<f64> {
    match line {
        Elem::Line { at, way } if way.1.abs() < 1e-9 => Some(at.1),
        _ => None,
    }
}

fn along(at: V3, axis: V3, side: V3, centers: [(Elem, V3); 2]) -> Edge {
    let up = axis.cross(side);
    let place = |(elem, center): (Elem, V3)| {
        let by = (center - at).dot(side);
        elem.shifted((by, (center - at).dot(up)))
    };
    let [a, b] = centers.map(place);
    Edge {
        track: Track::Line { at, way: axis },
        side,
        a,
        b,
    }
}

fn mixed((flat, out): (V3, V3), (at, axis, line): (V3, V3, Elem)) -> Met {
    let lean = out.dot(axis);
    if lean.abs() > 1.0 - 1e-9 {
        let x = (flat - at).dot(axis);
        let plane = Elem::Line {
            at: (x, 0.0),
            way: (0.0, 1.0),
        };
        let spots = plane.meets(&line).into_iter();
        return Met::Edges(
            spots
                .filter_map(|p| ring(at, axis, p, &plane, &line))
                .collect(),
        );
    }
    let Some(r) = bar(&line).filter(|_| lean.abs() < 1e-9) else {
        return Met::Curved;
    };
    let deep = out.dot(flat - at);
    let wide = r.mul_add(r, -(deep * deep));
    if wide < 1e-9 {
        return Met::Edges(Vec::new());
    }
    let across = out.cross(axis).unit();
    let round = Elem::Arc {
        center: (0.0, 0.0),
        r,
    };
    let plane = Elem::Line {
        at: (0.0, 0.0),
        way: (0.0, 1.0),
    };
    let spots = [wide.sqrt(), -wide.sqrt()].map(|half| at + out * deep + across * half);
    Met::Edges(
        spots
            .map(|spot| along(spot, axis, out, [(plane, spot), (round, at)]))
            .to_vec(),
    )
}

fn spun((at, axis, one): (V3, V3, Elem), (b, other, two): (V3, V3, Elem)) -> Met {
    if axis.cross(other).size() > 1e-9 {
        return Met::Curved;
    }
    let gap = b - at;
    let x = gap.dot(axis);
    let side = gap - axis * x;
    if side.size() < 1e-6 {
        let two = if axis.dot(other) < 0.0 {
            two.flipped()
        } else {
            two
        };
        let two = two.shifted((x, 0.0));
        let spots = one.meets(&two).into_iter();
        return Met::Edges(
            spots
                .filter_map(|p| ring(at, axis, p, &one, &two))
                .collect(),
        );
    }
    let (Some(r), Some(s)) = (bar(&one), bar(&two)) else {
        return Met::Curved;
    };
    let (way, up) = (side.unit(), axis.cross(side.unit()));
    let disc = |x: f64, r: f64| Elem::Arc {
        center: (x, 0.0),
        r,
    };
    let spots = disc(0.0, r).meets(&disc(side.size(), s)).into_iter();
    Met::Edges(
        spots
            .map(|p| {
                let spot = at + way * p.0 + up * p.1;
                let rings = [(disc(0.0, r), at), (disc(0.0, s), b)];
                along(spot, axis, way, rings)
            })
            .collect(),
    )
}

pub(super) fn meet(one: &Skin, two: &Skin) -> Met {
    match (*one, *two) {
        (Skin::Flat { at, out }, Skin::Flat { at: b, out: other }) => {
            Met::Edges(flats((at, out), (b, other)))
        }
        (Skin::Flat { at, out }, Skin::Spun { at: b, axis, line }) => {
            mixed((at, out), (b, axis, line))
        }
        (Skin::Spun { at: b, axis, line }, Skin::Flat { at, out }) => {
            match mixed((at, out), (b, axis, line)) {
                Met::Edges(edges) => Met::Edges(
                    edges
                        .into_iter()
                        .map(|edge| Edge {
                            a: edge.b,
                            b: edge.a,
                            ..edge
                        })
                        .collect(),
                ),
                Met::Curved => Met::Curved,
            }
        }
        (
            Skin::Spun { at, axis, line },
            Skin::Spun {
                at: b,
                axis: other,
                line: next,
            },
        ) => spun((at, axis, line), (b, other, next)),
    }
}
