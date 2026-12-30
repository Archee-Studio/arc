use arc_kernel::solid::V3;

use crate::ink::flat::{Ink, P2, Path2, Stroke};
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
