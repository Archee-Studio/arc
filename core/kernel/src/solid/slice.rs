use std::f64::consts::TAU;

use crate::solid::body::Leaf;
use crate::solid::curve::Curve;
use crate::solid::outline::{Edge, Outline};
use crate::solid::shape::Shape;
use crate::solid::vector::V3;

const FLAT: f64 = 1e-9;
const FINE: i32 = 48;
const HALVES: i32 = 50;

struct Cut {
    way: V3,
    off: f64,
}

fn chord(cut: &Cut, x: f64, outline: &Outline) -> Option<Curve> {
    let side = cut.way.y.hypot(cut.way.z);
    if side < FLAT {
        return None;
    }
    let (y, z) = (cut.way.y / side, cut.way.z / side);
    let off = cut.way.x.mul_add(-x, cut.off) / side;
    let (low, high) = outline.bounds();
    let reach = [low.0, low.1, high.0, high.1]
        .iter()
        .fold(1.0, |sum, v| sum + v.abs());
    let at = V3::new(x, y * off, z * off);
    let along = V3::new(0.0, -z, y) * reach;
    Some(Curve::Line {
        a: at - along,
        b: at + along,
    })
}

fn meets(edge: &Edge, (y, z, off): (f64, f64, f64)) -> Vec<(f64, f64)> {
    if let Some(round) = edge.round() {
        let size = y.hypot(z);
        let deep = (off - y.mul_add(round.center.0, z * round.center.1)) / (size * round.radius);
        if deep.abs() > 1.0 {
            return Vec::new();
        }
        let (middle, half) = (z.atan2(y), deep.acos());
        return [middle - half, middle + half]
            .into_iter()
            .map(|angle| {
                (
                    round.radius.mul_add(angle.cos(), round.center.0),
                    round.radius.mul_add(angle.sin(), round.center.1),
                )
            })
            .collect();
    }
    let (from, to) = (
        y.mul_add(edge.a.0, z * edge.a.1) - off,
        y.mul_add(edge.b.0, z * edge.b.1) - off,
    );
    if (from - to).abs() < FLAT || from * to > FLAT {
        return Vec::new();
    }
    vec![edge.at((from / (from - to)).clamp(0.0, 1.0))]
}

fn prism(cut: &Cut, outline: &Outline, length: f64, out: &mut Vec<Curve>) {
    if cut.way.y == 0.0 && cut.way.z == 0.0 && cut.way.x.abs() >= FLAT {
        let x = cut.off / cut.way.x;
        if x < -FLAT || x > length + FLAT {
            return;
        }
    }
    let Cut { way, off } = cut;
    if way.x.abs() < FLAT {
        let places = outline
            .edges()
            .flat_map(|edge| meets(&edge, (way.y, way.z, *off)));
        out.extend(places.map(|(y, z)| Curve::Line {
            a: V3::new(0.0, y, z),
            b: V3::new(length, y, z),
        }));
    } else {
        let lift = |y: f64, z: f64| {
            let x = (off - way.y.mul_add(y, way.z * z)) / way.x;
            V3::new(x, y, z)
        };
        let lean = |y: f64, z: f64| V3::new(-way.y.mul_add(y, way.z * z) / way.x, y, z);
        out.extend(outline.edges().map(|edge| {
            edge.round().map_or_else(
                || Curve::Line {
                    a: lift(edge.a.0, edge.a.1),
                    b: lift(edge.b.0, edge.b.1),
                },
                |round| {
                    let (sin, cos) = round.from.sin_cos();
                    Curve::Arc {
                        center: lift(round.center.0, round.center.1),
                        u: lean(round.radius * cos, round.radius * sin),
                        v: lean(-round.radius * sin, round.radius * cos),
                        sweep: round.sweep,
                    }
                },
            )
        }));
    }
    out.extend([0.0, length].iter().filter_map(|x| chord(cut, *x, outline)));
}

fn turn(cut: &Cut, edge: &Edge, outline: &Outline, out: &mut Vec<Curve>) {
    let Cut { way, off } = cut;
    let side = way.y.hypot(way.z);
    let straight = edge.round().is_none();
    if straight && (edge.a.0 - edge.b.0).abs() < FLAT {
        let spun = Outline::circle(0.0, 0.0, outline.bounds().1.1);
        out.extend(chord(cut, edge.a.0, &spun));
        return;
    }
    if side < FLAT {
        if way.x.abs() < FLAT {
            return;
        }
        let x = off / way.x;
        for (_, r) in meets(edge, (1.0, 0.0, x)) {
            out.push(Curve::Arc {
                center: V3::X * x,
                u: V3::Y * r,
                v: V3::Z * r,
                sweep: TAU,
            });
        }
        return;
    }
    let middle = way.z.atan2(way.y);
    let even = straight && (edge.a.1 - edge.b.1).abs() < FLAT;
    if even && way.x.abs() > FLAT {
        let (r, (sin, cos)) = (edge.a.1, middle.sin_cos());
        out.push(Curve::Arc {
            center: V3::X * (off / way.x),
            u: V3::new(-side * r / way.x, r * cos, r * sin),
            v: V3::new(0.0, -r * sin, r * cos),
            sweep: TAU,
        });
        return;
    }
    let deep = |s: f64| {
        let (x, r) = edge.at(s);
        way.x.mul_add(-x, *off) / (side * r.max(1e-12))
    };
    let held = |s: f64| deep(s).abs() <= 1.0;
    let place = |s: f64, hand: f64| {
        let (x, r) = edge.at(s);
        let angle = hand.mul_add(deep(s).clamp(-1.0, 1.0).acos(), middle);
        V3::new(x, r * angle.cos(), r * angle.sin())
    };
    let stop = |mut inside: f64, mut outside: f64| {
        for _ in 0..HALVES {
            let s = f64::midpoint(inside, outside);
            if held(s) {
                inside = s;
            } else {
                outside = s;
            }
        }
        inside
    };
    let mut runs: Vec<(f64, f64)> = Vec::new();
    let mut start = held(0.0).then_some(0.0);
    for step in 1..=FINE {
        let before = f64::from(step - 1) / f64::from(FINE);
        let s = f64::from(step) / f64::from(FINE);
        match (start, held(s)) {
            (None, true) => start = Some(stop(s, before)),
            (Some(from), false) => {
                runs.push((from, stop(before, s)));
                start = None;
            }
            _ => {}
        }
    }
    runs.extend(start.map(|from| (from, 1.0)));
    for (from, to) in runs {
        for hand in [1.0, -1.0] {
            let points = (0..=FINE).map(|step| {
                let wave = (std::f64::consts::PI * f64::from(step) / f64::from(FINE)).cos();
                place((to - from).mul_add(wave.mul_add(-0.5, 0.5), from), hand)
            });
            out.extend(crate::solid::trace::fit(points.collect()));
        }
    }
}

#[must_use]
pub fn slice(leaf: &Leaf, at: V3, toward: V3) -> Vec<Curve> {
    let way = leaf.back.turn(toward);
    let cut = Cut {
        way,
        off: way.dot(leaf.back.apply(at)),
    };
    let mut out = Vec::new();
    match &leaf.shape {
        Shape::Extrude { outline, length } => prism(&cut, outline, *length, &mut out),
        Shape::Turn { outline, sweep } => {
            for edge in outline.edges().filter(|edge| edge.a.1.max(edge.b.1) > FLAT) {
                turn(&cut, &edge, outline, &mut out);
            }
            if *sweep < TAU {
                out.extend(ends(&cut, outline, *sweep));
            }
        }
        Shape::Loft { .. } | Shape::Sweep { .. } | Shape::Shell { .. } => {
            if let Some(mesh) = leaf.hull.mesh() {
                out.extend(mesh.slice_plane(leaf.back.apply(at), way));
            }
        }
    }
    out.iter().map(|curve| curve.moved(&leaf.pose)).collect()
}

fn ends(cut: &Cut, outline: &Outline, sweep: f64) -> Vec<Curve> {
    let (low, high) = outline.bounds();
    let reach = (high.0 - low.0) + high.1 + 1.0;
    let mut out = Vec::new();
    for angle in [0.0_f64, sweep] {
        let (sin, cos) = angle.sin_cos();
        let up = cut.way.y.mul_add(cos, cut.way.z * sin);
        let size = cut.way.x.hypot(up);
        if size < FLAT {
            out.extend(outline.edges().map(|edge| Curve::Line {
                a: V3::new(edge.a.0, edge.a.1 * cos, edge.a.1 * sin),
                b: V3::new(edge.b.0, edge.b.1 * cos, edge.b.1 * sin),
            }));
            continue;
        }
        let (x, r) = (cut.way.x / size, up / size);
        let off = cut.off / size;
        let spot = |s: f64| {
            let (x, r) = (x.mul_add(off, -(r * s)), r.mul_add(off, x * s));
            V3::new(x, r * cos, r * sin)
        };
        out.push(Curve::Line {
            a: spot(-reach),
            b: spot(reach),
        });
    }
    out
}
