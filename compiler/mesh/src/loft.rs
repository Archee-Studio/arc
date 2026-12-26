use std::f64::consts::TAU;

use arc_solid::{Body, Edge, Leaf, LoftError, LoftSpec, Outline, Point, Shape, V3, Vertex};

use crate::skin::{Detail, Skin, area, caps, steps};
use crate::surface::{BsplinePatch, RingWrap, Surface};

const PAD: f64 = 1.0;
const STRETCH: f64 = 0.05;
const GROW: f64 = 1e-3;
const JOG: f64 = 1e-5;

#[derive(Clone, Debug, PartialEq)]
pub struct Loft {
    pub section: Vec<Point>,
    pub rate: f64,
    pub at: f64,
    pub apex: Option<f64>,
    pub turn: f64,
}

fn stretched(section: &[Point]) -> Vec<Point> {
    let size = |p: &Point| p.0.hypot(p.1);
    let high = section.iter().map(size).fold(0.0, f64::max);
    let low = section.iter().map(size).fold(f64::MAX, f64::min);
    let more = STRETCH * (high - low);
    let count = section.len();
    let outer = |p: &Point| size(p) > high - 1e-6 * high;
    section
        .iter()
        .enumerate()
        .map(|(index, p)| {
            let own = size(p);
            let scaled = |size: f64| {
                if own < 1e-12 {
                    *p
                } else {
                    (p.0 * size / own, p.1 * size / own)
                }
            };
            if more < 1e-6 * high {
                *p
            } else if own < low + 1e-6 * high {
                scaled(low - more)
            } else if outer(p) {
                let beside = [(index + count - 1) % count, (index + 1) % count];
                let inner = beside
                    .into_iter()
                    .filter_map(|index| section.get(index))
                    .find(|other| !outer(other));
                inner.map_or_else(
                    || scaled(high + more),
                    |inner| {
                        let span = own - size(inner);
                        if span.abs() < 1e-12 {
                            return scaled(high + more);
                        }
                        let part = more / span;
                        (
                            (p.0 - inner.0).mul_add(part, p.0),
                            (p.1 - inner.1).mul_add(part, p.1),
                        )
                    },
                )
            } else {
                *p
            }
        })
        .collect()
}

fn held(body: &Body, leaf: &Leaf, (x, r): Point) -> bool {
    (0..8).all(|turn| {
        let (sin, cos) = (TAU * f64::from(turn) / 8.0).sin_cos();
        let p = leaf.pose.apply(V3::new(x, r * cos, r * sin));
        let mut others = body
            .leaves
            .iter()
            .filter(|other| !other.cut && *other != leaf);
        others.any(|other| other.contains(p))
    })
}

fn beyond(p: Point, way: Point, size: f64) -> Point {
    (way.0.mul_add(size, p.0), way.1.mul_add(size, p.1))
}

fn buried(body: &Body, leaf: &Leaf, edge: &Edge, normal: Point) -> bool {
    (1..8).all(|step| {
        let p = edge.at(f64::from(step) / 8.0);
        held(body, leaf, beyond(p, normal, GROW))
    })
}

pub(crate) fn grown(body: &Body, leaf: &Leaf) -> Option<Leaf> {
    let Shape::Turn { outline, sweep } = &leaf.shape else {
        return None;
    };
    let corners: Vec<Point> = outline.vertices.iter().map(|v| (v.x, v.y)).collect();
    let side = area(&corners).signum();
    let sides: Vec<(Point, bool)> = outline
        .edges()
        .map(|edge| {
            let (dx, dy) = (edge.b.0 - edge.a.0, edge.b.1 - edge.a.1);
            let size = dx.hypot(dy) * side;
            let normal = if size.abs() < 1e-12 {
                (0.0, 0.0)
            } else {
                (dy / size, -dx / size)
            };
            (normal, buried(body, leaf, &edge, normal))
        })
        .collect();
    let before = sides.iter().cycle().skip(sides.len().saturating_sub(1));
    let vertices = outline.vertices.iter().zip(before.zip(&sides));
    let vertices = vertices.map(|(vertex, ((m, first), (n, last)))| {
        if *first || *last {
            let (deep, free) = if *first { (m, n) } else { (n, m) };
            let along = (-deep.1, deep.0);
            let lean = along.0.mul_add(free.0, along.1 * free.1);
            let (x, y) = if (*first && *last) || lean.abs() < 0.1 {
                (vertex.x, vertex.y)
            } else {
                let next = beyond((vertex.x, vertex.y), along, GROW / lean);
                if held(body, leaf, beyond(next, *deep, GROW)) {
                    (vertex.x, vertex.y)
                } else {
                    next
                }
            };
            return Vertex { x, y, ..*vertex };
        }
        let share = GROW / (1.0 + m.0.mul_add(n.0, m.1 * n.1)).max(0.1);
        Vertex {
            x: (m.0 + n.0).mul_add(share, vertex.x),
            y: (m.1 + n.1).mul_add(share, vertex.y),
            bulge: vertex.bulge,
        }
    });
    let outline = Outline {
        vertices: vertices.collect(),
    };
    let shape = Shape::Turn {
        outline,
        sweep: *sweep,
    };
    Some(Leaf::new(leaf.path.clone(), shape, leaf.pose))
}

pub(crate) fn lofted(loft: &Loft, leaf: &Leaf, detail: Detail) -> Skin {
    let mut section = stretched(&loft.section);
    if area(&section) < 0.0 {
        section.reverse();
    }
    let bounds = leaf.shape.bounds();
    let (low, high) = (bounds.low.x, bounds.high.x);
    let room = loft.apex.map_or(f64::MAX, |apex| {
        (low - apex).abs().min((high - apex).abs()) / 2.0
    });
    let pad = PAD.min(room);
    let (low, high) = (low - pad, high + pad);
    let reach = section
        .iter()
        .map(|p| p.0.hypot(p.1))
        .fold(detail.sag, f64::max);
    let twisted = loft.rate.abs() > 1e-12;
    let bands = if twisted {
        steps(reach, loft.rate * (high - low), detail.sag, 1)
    } else {
        1
    };
    let mut out = Skin::default();
    let mut rings: Vec<Vec<usize>> = Vec::new();
    for band in 0..=bands {
        let x = (high - low).mul_add(f64::from(band) / f64::from(bands), low);
        let size = loft.apex.map_or(1.0, |apex| {
            let span = loft.at - apex;
            if span.abs() < 1e-12 {
                1.0
            } else {
                (x - apex) / span
            }
        });
        let (sin, cos) = loft.rate.mul_add(x - loft.at, loft.turn + JOG).sin_cos();
        let ring = section.iter().map(|(y, z)| {
            let (y, z) = (y * size, z * size);
            let p = V3::new(x, y.mul_add(cos, -(z * sin)), y.mul_add(sin, z * cos));
            out.add(leaf.pose.apply(p))
        });
        rings.push(ring.collect());
    }
    let flat = |out: &mut Skin, three: [usize; 3], known: Option<usize>| {
        let [a, b, c] = three.map(|index| out.points.get(index).copied().unwrap_or_default());
        let on = known.unwrap_or_else(|| {
            out.surface(Surface::Plane {
                at: a,
                normal: (b - a).cross(c - a).unit(),
            })
        });
        out.face(three, on);
        on
    };
    for pair in rings.windows(2) {
        let [here, there] = pair else { continue };
        let sides = here.iter().zip(there);
        let next = sides.clone().cycle().skip(1);
        for ((a, up), (b, over)) in sides.zip(next) {
            let on = flat(&mut out, [*a, *b, *over], None);
            flat(&mut out, [*a, *over, *up], (!twisted).then_some(on));
        }
    }
    if let (Some(first), Some(last)) = (rings.first(), rings.last()) {
        let (mut bottom, mut top) = (None, None);
        for [a, b, c] in caps(&section) {
            let pick = |ring: &[usize], index: usize| ring.get(index).copied().unwrap_or(0);
            let low = [pick(first, a), pick(first, c), pick(first, b)];
            let high = [pick(last, a), pick(last, b), pick(last, c)];
            bottom = Some(flat(&mut out, low, bottom));
            top = Some(flat(&mut out, high, top));
        }
    }
    out
}

fn add_plane_tri(out: &mut Skin, three: [usize; 3]) {
    let at = |idx: usize| out.points.get(idx).copied().unwrap_or_default();
    let [a, b, c] = three.map(at);
    let normal = (b - a).cross(c - a).unit();
    let on = out.surface(Surface::Plane { at: a, normal });
    out.face(three, on);
}

#[derive(Clone, Copy)]
enum CapSide {
    Start,
    End,
}

#[derive(Clone, Copy)]
enum LoftWall {
    Outer,
    Inner,
}

#[derive(Clone, Copy)]
enum LoftLoop {
    Open,
    Closed,
}

fn cap_ring(out: &mut Skin, ring: &[usize], profile: &[V3], pose_x: V3, pose_y: V3, side: CapSide) {
    let pts2: Vec<Point> = profile
        .iter()
        .map(|p| (p.dot(pose_x), p.dot(pose_y)))
        .collect();
    let tris = caps(&pts2);
    let pick = |idx: usize| ring.get(idx).copied().unwrap_or(0);
    for [a, b, c] in tris {
        match side {
            CapSide::Start => add_plane_tri(out, [pick(a), pick(c), pick(b)]),
            CapSide::End => add_plane_tri(out, [pick(a), pick(b), pick(c)]),
        }
    }
}

fn add_rings(out: &mut Skin, rings: &[Vec<V3>]) -> Vec<Vec<usize>> {
    rings
        .iter()
        .map(|ring| ring.iter().map(|&p| out.add(p)).collect())
        .collect()
}

fn stitch_rings(out: &mut Skin, rings: &[Vec<usize>], loop_kind: LoftLoop, wall: LoftWall) {
    let count = rings.len();
    let spans = match loop_kind {
        LoftLoop::Closed => count,
        LoftLoop::Open => count.saturating_sub(1),
    };
    for s in 0..spans {
        let (Some(here), Some(there)) = (rings.get(s), rings.get((s + 1) % count)) else {
            continue;
        };
        let m = here.len();
        for j in 0..m {
            let j1 = (j + 1) % m;
            let (Some(&a), Some(&b), Some(&c), Some(&d)) =
                (here.get(j), here.get(j1), there.get(j1), there.get(j))
            else {
                continue;
            };
            match wall {
                LoftWall::Inner => {
                    add_plane_tri(out, [a, c, b]);
                    add_plane_tri(out, [a, d, c]);
                }
                LoftWall::Outer => {
                    add_plane_tri(out, [a, b, c]);
                    add_plane_tri(out, [a, c, d]);
                }
            }
        }
    }
}

fn stitch_annular_cap(out: &mut Skin, outer: &[usize], inner: &[usize], side: CapSide) {
    let m = outer.len().min(inner.len());
    for j in 0..m {
        let j1 = (j + 1) % m;
        let (Some(&o0), Some(&o1), Some(&i0), Some(&i1)) =
            (outer.get(j), outer.get(j1), inner.get(j), inner.get(j1))
        else {
            continue;
        };
        match side {
            CapSide::Start => {
                add_plane_tri(out, [o0, i1, o1]);
                add_plane_tri(out, [o0, i0, i1]);
            }
            CapSide::End => {
                add_plane_tri(out, [o0, o1, i1]);
                add_plane_tri(out, [o0, i1, i0]);
            }
        }
    }
}

pub fn multi_loft_skin(spec: &LoftSpec, chord_tol: f64) -> Result<Skin, LoftError> {
    let rings_3d = spec.rings_3d(chord_tol)?;
    let mut out = Skin::default();
    let rings = add_rings(&mut out, &rings_3d);
    let loop_kind = if spec.closed {
        LoftLoop::Closed
    } else {
        LoftLoop::Open
    };
    stitch_rings(&mut out, &rings, loop_kind, LoftWall::Outer);
    if !spec.closed
        && let (Some(first_ids), Some(last_ids), Some(first_3d), Some(last_3d)) = (
            rings.first(),
            rings.last(),
            rings_3d.first(),
            rings_3d.last(),
        )
        && let (Some(s0), Some(s1)) = (spec.sections.first(), spec.sections.last())
    {
        cap_ring(
            &mut out,
            first_ids,
            first_3d,
            s0.pose.x,
            s0.pose.y,
            CapSide::Start,
        );
        cap_ring(
            &mut out,
            last_ids,
            last_3d,
            s1.pose.x,
            s1.pose.y,
            CapSide::End,
        );
    }
    Ok(out)
}

pub fn multi_loft_patch(spec: &LoftSpec, chord_tol: f64) -> Result<BsplinePatch, LoftError> {
    let rings_3d = spec.rings_3d(chord_tol)?;
    BsplinePatch::from_rings(&rings_3d, RingWrap::Closed).ok_or(LoftError::InvalidSection)
}

pub fn shell_loft_skin(
    spec: &LoftSpec,
    thickness: f64,
    open_ends: (bool, bool),
    chord_tol: f64,
) -> Result<Skin, LoftError> {
    let (outer_spec, inner_spec) = arc_solid::shell_loft_spec(spec, thickness, open_ends)?;
    let outer_3d = outer_spec.rings_3d(chord_tol)?;
    let inner_3d = inner_spec.rings_3d(chord_tol)?;
    let mut out = Skin::default();
    let outer_rings = add_rings(&mut out, &outer_3d);
    let inner_rings = add_rings(&mut out, &inner_3d);
    let loop_kind = if spec.closed {
        LoftLoop::Closed
    } else {
        LoftLoop::Open
    };
    stitch_rings(&mut out, &outer_rings, loop_kind, LoftWall::Outer);
    stitch_rings(&mut out, &inner_rings, loop_kind, LoftWall::Inner);
    if !spec.closed
        && let (Some(o0), Some(o1), Some(i0), Some(i1)) = (
            outer_rings.first(),
            outer_rings.last(),
            inner_rings.first(),
            inner_rings.last(),
        )
        && let (Some(o0_3d), Some(o1_3d), Some(i0_3d), Some(i1_3d)) = (
            outer_3d.first(),
            outer_3d.last(),
            inner_3d.first(),
            inner_3d.last(),
        )
        && let (Some(s0), Some(s1)) = (spec.sections.first(), spec.sections.last())
    {
        if open_ends.0 {
            stitch_annular_cap(&mut out, o0, i0, CapSide::Start);
        } else {
            cap_ring(&mut out, o0, o0_3d, s0.pose.x, s0.pose.y, CapSide::Start);
            cap_ring(&mut out, i0, i0_3d, s0.pose.x, s0.pose.y, CapSide::End);
        }
        if open_ends.1 {
            stitch_annular_cap(&mut out, o1, i1, CapSide::End);
        } else {
            cap_ring(&mut out, o1, o1_3d, s1.pose.x, s1.pose.y, CapSide::End);
            cap_ring(&mut out, i1, i1_3d, s1.pose.x, s1.pose.y, CapSide::Start);
        }
    }
    Ok(out)
}

#[cfg(test)]
#[path = "loft.test.rs"]
mod tests;
