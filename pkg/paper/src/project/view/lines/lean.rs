use arc_kernel::solid::{Body, Shape};

use crate::ink::flat::{P2, Path2, Stroke};
use crate::project::view::camera::Camera;
use crate::project::view::lines::{Center, NEAR, SCREW};

const LONG: f64 = 3.0;
const STEPS: u8 = 16;

fn bar(body: &Body) -> bool {
    let mut solid = body.leaves.iter().filter(|leaf| !leaf.cut);
    let Some(first) = solid.next() else {
        return false;
    };
    let mut reach = first.shape.bounds();
    let mut thin = f64::INFINITY;
    for leaf in body.leaves.iter().filter(|leaf| !leaf.cut) {
        let pose = first.back.then(&leaf.pose);
        let on = pose.x.x.abs() > 1.0 - 1e-6 && pose.at.y.hypot(pose.at.z) < 1e-6;
        if !on || !matches!(leaf.shape, Shape::Turn { .. }) {
            return false;
        }
        reach = reach.joined(&leaf.shape.bounds().moved(&pose));
        thin = thin.min(leaf.shape.outline().bounds().1.1);
    }
    thin < SCREW && reach.size().x > LONG * 2.0 * thin
}

pub(super) fn seen(body: &Body, camera: &Camera, own: &[Stroke]) -> Option<Center> {
    let leaf = body.leaves.iter().find(|leaf| !leaf.cut)?;
    let tilt = leaf.pose.x.dot(camera.toward).abs();
    if !(1e-3..1.0 - 1e-3).contains(&tilt) || !bar(body) {
        return None;
    }
    let heart = camera.flat(leaf.pose.at);
    let way = heart.way(camera.flat(leaf.pose.at + leaf.pose.x));
    let off = |p: P2| P2::new(p.x - heart.x, p.y - heart.y);
    let sides = body
        .leaves
        .iter()
        .filter(|leaf| !leaf.cut)
        .map(|leaf| leaf.shape.outline().bounds().1.1);
    let sides: Vec<f64> = sides.collect();
    let along = own.iter().any(|stroke| {
        let Path2::Line(a, b) = stroke.path else {
            return false;
        };
        let (s, t) = (off(a).dot(way.left()), off(b).dot(way.left()));
        (s - t).abs() < 1e-3 && sides.iter().any(|r| (s.abs() - r).abs() < NEAR)
    });
    if !along {
        return None;
    }
    let spots = own.iter().flat_map(|stroke| {
        (0..=STEPS).map(|step| off(stroke.path.at(f64::from(step) / f64::from(STEPS))).dot(way))
    });
    let (low, high) = spots.fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), at| {
        (low.min(at), high.max(at))
    });
    (high - low > NEAR)
        .then(|| Center::Path(Path2::Line(heart.along(way, low), heart.along(way, high))))
}
