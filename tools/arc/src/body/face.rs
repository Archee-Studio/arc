use std::f64::consts::TAU;

use arc_solid::{Body, Edge, Leaf, Outline, Shape, V3};

const LEAST: f64 = 0.05;
const RIM: u32 = 16;
const ACROSS: [f64; 3] = [0.2, 0.5, 0.8];
const GRID: u32 = 9;
const SIDE: u32 = 5;
const FLUSH: f64 = 0.01;
const STEP: f64 = 0.02;
const ENOUGH: usize = 3;

#[derive(Clone, Debug)]
pub(crate) struct Face {
    pub(crate) way: V3,
    pub(crate) at: f64,
    pub(crate) round: bool,
    pub(crate) points: Vec<V3>,
}

fn part(index: u32, count: u32) -> f64 {
    (f64::from(index) + 0.5) / f64::from(count)
}

fn sense(outline: &Outline, edge: &Edge) -> Option<(f64, f64)> {
    let (x, y) = edge.normal(0.5);
    let (a, b) = edge.at(0.5);
    let inside =
        |sign: f64| outline.contains((sign * 1e-4).mul_add(x, a), (sign * 1e-4).mul_add(y, b));
    match (inside(1.0), inside(-1.0)) {
        (false, true) => Some((x, y)),
        (true, false) => Some((-x, -y)),
        _ => None,
    }
}

fn turned(outline: &Outline, sweep: f64) -> Vec<(V3, Vec<V3>)> {
    let flat = |edge: &Edge| {
        edge.bulge.abs() < 1e-9
            && (edge.a.0 - edge.b.0).abs() < 1e-9
            && (edge.a.1 - edge.b.1).abs() > LEAST
    };
    let each = outline.edges().filter(flat).filter_map(|edge| {
        let (way, _) = sense(outline, &edge)?;
        let points = (0..RIM).flat_map(|step| {
            let (sin, cos) = (sweep.min(TAU) * part(step, RIM)).sin_cos();
            ACROSS.map(|s| {
                let (x, r) = edge.at(s);
                V3::new(x, r * cos, r * sin)
            })
        });
        Some((V3::X * way.signum(), points.collect()))
    });
    each.collect()
}

fn pulled(outline: &Outline, length: f64) -> Vec<(V3, Vec<V3>)> {
    let ((y0, z0), (y1, z1)) = outline.bounds();
    let inner: Vec<(f64, f64)> = (0..GRID)
        .flat_map(|i| (0..GRID).map(move |j| (part(i, GRID), part(j, GRID))))
        .map(|(s, t)| ((y1 - y0).mul_add(s, y0), (z1 - z0).mul_add(t, z0)))
        .filter(|(y, z)| outline.contains(*y, *z))
        .collect();
    let end = |x: f64| inner.iter().map(|(y, z)| V3::new(x, *y, *z)).collect();
    let mut out = vec![(-V3::X, end(0.0)), (V3::X, end(length))];
    let straight = |edge: &Edge| edge.bulge.abs() < 1e-9 && edge.length() > LEAST;
    out.extend(outline.edges().filter(straight).filter_map(|edge| {
        let (y, z) = sense(outline, &edge)?;
        let points = (0..SIDE).flat_map(|i| {
            let (a, b) = edge.at(part(i, SIDE));
            (0..SIDE).map(move |j| V3::new(length * part(j, SIDE), a, b))
        });
        Some((V3::new(0.0, y, z), points.collect()))
    }));
    out
}

fn flat(leaf: &Leaf) -> Vec<Face> {
    let found = match &leaf.shape {
        Shape::Turn { outline, sweep } => turned(outline, *sweep),
        Shape::Extrude { outline, length } => pulled(outline, *length),
    };
    let each = found.into_iter().filter_map(|(way, points)| {
        let way = leaf.pose.turn(if leaf.cut { -way } else { way });
        let points: Vec<V3> = points.into_iter().map(|p| leaf.pose.apply(p)).collect();
        let at = points.first()?.dot(way);
        Some(Face {
            way,
            at,
            round: matches!(leaf.shape, Shape::Turn { .. }),
            points,
        })
    });
    each.collect()
}

pub(crate) fn faces(body: &Body) -> Vec<Face> {
    body.leaves.iter().flat_map(flat).collect()
}

pub(crate) fn meet(one: (&Body, &Face), two: (&Body, &Face)) -> Option<V3> {
    let ((a, ours), (b, theirs)) = (one, two);
    if ours.way.dot(theirs.way) > 1e-7 - 1.0 || (ours.at + theirs.at).abs() > FLUSH {
        return None;
    }
    let step = ours.way * STEP;
    let held = |p: &&V3| {
        let (inside, beyond) = (**p - step, **p + step);
        a.contains(inside) && b.contains(beyond) && !a.contains(beyond) && !b.contains(inside)
    };
    let points = ours.points.iter().chain(&theirs.points);
    let met: Vec<&V3> = points.filter(held).take(ENOUGH).collect();
    (met.len() == ENOUGH).then(|| met.first().map(|p| **p))?
}
