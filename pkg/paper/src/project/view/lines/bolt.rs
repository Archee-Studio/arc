use arc_kernel::solid::{Body, Leaf, V3};

use crate::ink::flat::{Ink, P2, Path2, Stroke};
use crate::ink::paper::Item;
use crate::layout::marks::Frame;

const HEAD: f64 = 1.65;
const HEAD_PASS: f64 = 2.0;

pub(super) fn draw(p: P2, hub: P2, r: f64, frame: &Frame, items: &mut Vec<Item>) {
    let ring = hub.to(p);
    let radial = if ring < 1e-6 { P2::new(1.0, 0.0) } else { hub.way(p) };
    let reach = HEAD * r + HEAD_PASS / frame.scale.max(1e-9);
    items.push(Item::Stroke(Stroke {
        ink: Ink::Thin,
        path: frame.path(&Path2::Line(p.along(radial, -reach), p.along(radial, reach))),
    }));
    if ring > 1e-6 {
        let half = (reach / ring).min(std::f64::consts::FRAC_PI_2);
        let mid = (p.y - hub.y).atan2(p.x - hub.x);
        items.push(Item::Stroke(Stroke {
            ink: Ink::Center,
            path: frame.path(&Path2::Arc {
                center: hub,
                radius: ring,
                from: mid - half,
                sweep: 2.0 * half,
            }),
        }));
    }
}

pub(super) fn stem(body: &Body, leaf: &Leaf, (a, b): (V3, V3)) -> (V3, V3) {
    let way = (b - a).unit();
    let reach = |pick: fn(f64, f64) -> f64, from: f64| {
        body.leaves
            .iter()
            .filter(|other| !other.cut && other.bounds.meets(&leaf.bounds, 1e-3))
            .flat_map(|other| other.bounds.corners())
            .map(|p| (p - a).dot(way))
            .fold(from, pick)
    };
    let (low, high) = (reach(f64::min, 0.0), reach(f64::max, (b - a).size()));
    (a + way * low, a + way * high)
}
