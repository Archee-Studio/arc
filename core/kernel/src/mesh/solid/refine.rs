use crate::solid::V3;

use crate::mesh::solid::surface::Surface;

fn radial(p: V3, at: V3, axis: V3) -> (f64, V3, f64) {
    let from = p - at;
    let along = from.dot(axis);
    let out = from - axis * along;
    (along, out.unit(), out.size())
}

impl Surface {
    #[must_use]
    pub fn off(&self, p: V3) -> (f64, V3) {
        match *self {
            Self::Plane { at, normal } => ((p - at).dot(normal), normal),
            Self::Cylinder { at, axis, radius } => {
                let (_, out, size) = radial(p, at, axis);
                (size - radius, out)
            }
            Self::Cone {
                at,
                axis,
                radius,
                slope,
            } => {
                let (along, out, size) = radial(p, at, axis);
                let tilt = slope.hypot(1.0);
                let gap = size - slope.mul_add(along, radius);
                (gap / tilt, (out - axis * slope) * (1.0 / tilt))
            }
            Self::Sphere { at, radius } => {
                let from = p - at;
                (from.size() - radius, from.unit())
            }
            Self::Torus {
                at,
                axis,
                major,
                minor,
            } => {
                let (_, out, _) = radial(p, at, axis);
                let from = p - (at + out * major);
                (from.size() - minor, from.unit())
            }
        }
    }
}

#[must_use]
pub(crate) fn settle(start: V3, on: &[Surface]) -> V3 {
    let mut p = start;
    for _ in 0..400 {
        let mut worst = 0.0_f64;
        for surface in on {
            let (gap, way) = surface.off(p);
            worst = worst.max(gap.abs());
            p = p - way * gap;
        }
        if worst < 1e-10 {
            break;
        }
    }
    if (p - start).size() < 0.5 { p } else { start }
}
