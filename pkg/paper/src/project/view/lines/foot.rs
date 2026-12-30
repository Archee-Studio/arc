use arc_kernel::solid::V3;

use crate::ink::flat::{Ink, P2, Path2, Stroke};
use crate::ink::merge::near;
use crate::project::view::camera::Camera;

const SQUARE: f64 = 1e-3;
const WITHIN: f64 = 0.05;

pub(super) fn held(camera: &Camera, (a, b): (V3, V3), strokes: &[Stroke]) -> (V3, V3) {
    if b.z < a.z {
        let (b, a) = held(camera, (b, a), strokes);
        return (a, b);
    }
    let (low, high) = (camera.flat(a), camera.flat(b));
    let over = |p: P2, q: P2| {
        let level = (p.y - q.y).abs() < SQUARE;
        let across = p.x.min(q.x) < low.x - WITHIN && p.x.max(q.x) > low.x + WITHIN;
        let between = p.y > low.y + WITHIN && p.y < high.y - WITHIN;
        (level && across && between).then_some(p.y)
    };
    let tops = strokes.iter().filter_map(|stroke| match stroke.path {
        Path2::Line(p, q) if matches!(stroke.ink, Ink::Outline | Ink::Hidden) => over(p, q),
        _ => None,
    });
    let long = high.y - low.y;
    match tops.reduce(f64::max) {
        Some(top) if long > WITHIN && (high.x - low.x).abs() < WITHIN => {
            (a, a + (b - a) * ((top - low.y) / long))
        }
        _ => (a, b),
    }
}

pub(super) fn reach(at: P2, r: f64, strokes: &[Stroke]) -> [f64; 4] {
    let rings = strokes.iter().filter_map(|stroke| match stroke.path {
        Path2::Arc { center, radius, .. } if stroke.ink == Ink::Outline && center.to(at) < WITHIN => {
            Some((&stroke.path, radius))
        }
        _ => None,
    });
    let rings: Vec<(&Path2, f64)> = rings.collect();
    [P2::new(1.0, 0.0), P2::new(0.0, 1.0), P2::new(-1.0, 0.0), P2::new(0.0, -1.0)].map(|way| {
        let met = rings.iter().filter(|(path, own)| near(path, at.along(way, *own)));
        met.map(|(_, own)| *own).fold(r, f64::max)
    })
}

#[cfg(test)]
mod tests {
    use super::{Ink, P2, Path2, Stroke, reach};

    #[test]
    fn the_arm_of_a_covered_hole_runs_on_to_the_ring_that_is_seen() {
        let ring = Stroke {
            ink: Ink::Outline,
            path: Path2::Arc {
                center: P2::new(5.0, 5.0),
                radius: 20.0,
                from: -2.2,
                sweep: 1.2,
            },
        };
        let arms = reach(P2::new(5.0, 5.0), 8.0, &[ring]);
        assert!(arms.iter().zip([8.0, 8.0, 8.0, 20.0]).all(|(own, want)| (own - want).abs() < 1e-9));
    }
}
