use std::f64::consts::TAU;

use arc_kernel::solid::{Box3, Edge, Leaf, Pose, Shape, V3};

const FLAT: f64 = 1e-9;
const STEPS: usize = 20;

#[derive(Clone, Copy, Debug)]
enum Form {
    Plane { at: V3, way: V3 },
    Push { at: (f64, f64), r: f64 },
    Spin { at: (f64, f64), r: f64 },
    Slope { at: (f64, f64), way: (f64, f64) },
}

#[derive(Clone, Debug)]
pub(crate) struct Surface {
    pub path: String,
    pub bounds: Box3,
    pub radius: Option<f64>,
    pub axis: V3,
    form: Form,
    pose: Pose,
    back: Pose,
}

impl Surface {
    pub(crate) const fn plane(&self) -> Option<(V3, V3)> {
        match self.form {
            Form::Plane { at, way } => Some((at, way)),
            _ => None,
        }
    }

    pub(crate) fn read(&self, p: V3) -> (f64, V3) {
        let q = self.back.apply(p);
        let ring = q.y.hypot(q.z).max(FLAT);
        let out = V3::new(0.0, q.y / ring, q.z / ring);
        let round = |a: f64, b: f64, at: (f64, f64), r: f64| {
            let (da, db) = (a - at.0, b - at.1);
            let size = da.hypot(db).max(FLAT);
            (size - r, da / size, db / size)
        };
        match self.form {
            Form::Plane { at, way } => ((p - at).dot(way), way),
            Form::Push { at, r } => {
                let (far, a, b) = round(q.y, q.z, at, r);
                (far, self.pose.turn(V3::new(0.0, a, b)))
            }
            Form::Spin { at, r } => {
                let (far, a, b) = round(q.x, ring, at, r);
                (far, self.pose.turn(V3::X * a + out * b))
            }
            Form::Slope { at, way } => {
                let far = (q.x - at.0).mul_add(way.0, (ring - at.1) * way.1);
                (far, self.pose.turn(V3::X * way.0 + out * way.1))
            }
        }
    }
}

fn spread(edge: &Edge) -> ((f64, f64), (f64, f64)) {
    let mut low = (f64::INFINITY, f64::INFINITY);
    let mut high = (f64::NEG_INFINITY, f64::NEG_INFINITY);
    for step in 0..=32_u32 {
        let (x, y) = edge.at(f64::from(step) / 32.0);
        low = (low.0.min(x), low.1.min(y));
        high = (high.0.max(x), high.1.max(y));
    }
    (low, high)
}

fn pushed(edge: &Edge, length: f64) -> Option<(Form, Box3, Option<f64>)> {
    let (low, high) = spread(edge);
    let area = Box3 {
        low: V3::new(0.0, low.0, low.1),
        high: V3::new(length, high.0, high.1),
    };
    if let Some(round) = edge.round() {
        let form = Form::Push { at: round.center, r: round.radius };
        return Some((form, area, Some(round.radius)));
    }
    let (dy, dz) = (edge.b.0 - edge.a.0, edge.b.1 - edge.a.1);
    let size = dy.hypot(dz);
    (size > FLAT).then(|| {
        let at = V3::new(0.0, edge.a.0, edge.a.1);
        let way = V3::new(0.0, dz / size, -dy / size);
        (Form::Plane { at, way }, area, None)
    })
}

fn spun(edge: &Edge) -> Option<(Form, Box3, Option<f64>)> {
    let (low, high) = spread(edge);
    if high.1 < FLAT {
        return None;
    }
    let area = Box3 {
        low: V3::new(low.0, -high.1, -high.1),
        high: V3::new(high.0, high.1, high.1),
    };
    if let Some(round) = edge.round() {
        let form = Form::Spin { at: round.center, r: round.radius };
        return Some((form, area, Some(round.radius.min(high.1))));
    }
    let (dx, dr) = (edge.b.0 - edge.a.0, edge.b.1 - edge.a.1);
    let size = dx.hypot(dr);
    if size <= FLAT {
        return None;
    }
    if dx.abs() < FLAT {
        let at = V3::new(edge.a.0, 0.0, 0.0);
        return Some((Form::Plane { at, way: V3::X }, area, None));
    }
    let way = (-dr / size, dx / size);
    Some((Form::Slope { at: edge.a, way }, area, Some(high.1)))
}

fn placed(leaf: &Leaf, (form, area, radius): (Form, Box3, Option<f64>)) -> Surface {
    let form = match form {
        Form::Plane { at, way } => Form::Plane {
            at: leaf.pose.apply(at),
            way: leaf.pose.turn(way),
        },
        other => other,
    };
    Surface {
        path: leaf.path.clone(),
        bounds: area.moved(&leaf.pose),
        radius,
        axis: leaf.pose.x,
        form,
        pose: leaf.pose,
        back: leaf.back,
    }
}

fn own(leaf: &Leaf, out: &mut Vec<Surface>) {
    let whole = leaf.shape.bounds();
    let flat = |at: V3, way: V3| (Form::Plane { at, way }, whole, None);
    let wall = |x: f64| {
        let (low, high) = (
            V3::new(x, whole.low.y, whole.low.z),
            V3::new(x, whole.high.y, whole.high.z),
        );
        (Form::Plane { at: V3::X * x, way: V3::X }, Box3 { low, high }, None)
    };
    match &leaf.shape {
        Shape::Extrude { outline, length } => {
            out.extend([0.0, *length].map(|x| placed(leaf, wall(x))));
            let found = outline.edges().filter_map(|edge| pushed(&edge, *length));
            out.extend(found.map(|found| placed(leaf, found)));
        }
        Shape::Turn { outline, sweep } => {
            let found = outline.edges().filter_map(|edge| spun(&edge));
            out.extend(found.map(|found| placed(leaf, found)));
            if *sweep < TAU {
                for angle in [0.0, *sweep] {
                    let way = V3::new(0.0, -angle.sin(), angle.cos());
                    out.push(placed(leaf, flat(V3::default(), way)));
                }
            }
        }
        Shape::Loft { .. } | Shape::Sweep { .. } | Shape::Shell { .. } => {}
    }
}

pub(crate) fn surfaces(leaves: &[Leaf]) -> Vec<Surface> {
    let mut out = Vec::new();
    for leaf in leaves {
        own(leaf, &mut out);
        for shell in leaf.shells() {
            own(&shell, &mut out);
        }
    }
    let square = |way: V3| [way.x, way.y, way.z].iter().any(|part| part.abs() > 1.0 - 1e-12);
    out.sort_by_key(|surface| match surface.plane() {
        Some((_, way)) if square(way) => 0,
        Some(_) => 1,
        None => 2,
    });
    out
}

pub(crate) fn settle(all: &[Surface], on: &[usize], from: V3, near: f64) -> Option<V3> {
    let mut p = from;
    for _ in 0..STEPS {
        let mut worst = 0.0_f64;
        let mut step = V3::default();
        let mut basis: [Option<V3>; 3] = [None; 3];
        for surface in on.iter().filter_map(|index| all.get(*index)) {
            let (far, way) = surface.read(p);
            worst = worst.max(far.abs());
            let mut free = way;
            for known in basis.iter().flatten() {
                free = free - *known * free.dot(*known);
            }
            let size = free.size();
            let left = -far - way.dot(step);
            if size > 1e-3
                && let Some(slot) = basis.iter_mut().find(|slot| slot.is_none())
            {
                let unit = free * (1.0 / size);
                step = step + unit * (left / size);
                *slot = Some(unit);
            }
        }
        if worst < near {
            return Some(p);
        }
        p = p + step;
    }
    None
}
