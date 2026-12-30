use arc_kernel::solid::{Body, Box3};

use crate::ink::flat::{Box2, P2, Path2};
use crate::project::view::camera::Camera;
use crate::project::view::detail::sifted;
use crate::project::view::lines::Center;

const FAR: f64 = 1e4;
const PROUD: f64 = 1.0;
const STEP: f64 = 2.0;
const LEAST: f64 = 1.0;

struct Seen<'a> {
    body: &'a Body,
    area: Box2,
    holds: bool,
}

fn deep(bounds: &Box3, camera: &Camera) -> (f64, f64) {
    let spots = bounds.corners().map(|p| camera.toward.dot(p));
    let low = spots.iter().copied().fold(f64::INFINITY, f64::min);
    let high = spots.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    (low, high)
}

pub(crate) fn clear(
    bodies: &[Body],
    camera: &Camera,
    gear: &Box3,
    made: Vec<Center>,
) -> Vec<Center> {
    let flat = |bounds: &Box3| Box2::around(bounds.corners().map(|p| camera.flat(p)));
    let Some(own) = flat(gear) else {
        return made;
    };
    let (low, high) = deep(gear, camera);
    let ahead: Vec<Seen<'_>> = bodies
        .iter()
        .filter_map(|body| {
            let bounds = body.bounds()?;
            let area = flat(&bounds)?;
            let (from, to) = deep(&bounds, camera);
            let around = area.low.x < own.low.x && area.high.x > own.high.x;
            (to > high + PROUD).then_some(Seen {
                body,
                area,
                holds: around && from < low,
            })
        })
        .collect();
    let open = |p: P2| {
        let from = camera.right * p.x + camera.up * p.y - camera.toward * FAR;
        let mut nearest = (high + PROUD, true);
        for seen in ahead.iter().filter(|seen| seen.area.holds(p)) {
            let spans = seen.body.spans(from, camera.toward);
            let front = spans.iter().map(|(_, to)| to - FAR).fold(f64::NEG_INFINITY, f64::max);
            if front > nearest.0 {
                nearest = (front, seen.holds);
            }
        }
        nearest.1
    };
    let kept = |path: &Path2| {
        let steps = (path.length() / STEP).ceil().clamp(24.0, 720.0);
        let steps = (24..=720).step_by(8).find(|own| f64::from(*own) >= steps);
        sifted(path, steps.unwrap_or(720), &open)
            .into_iter()
            .filter(|part| part.length() > LEAST)
            .collect::<Vec<_>>()
    };
    made.into_iter()
        .flat_map(|center| match center {
            Center::Path(path) => kept(&path).into_iter().map(Center::Path).collect(),
            Center::Hidden(path) => kept(&path).into_iter().map(Center::Hidden).collect(),
            Center::Thin(a, b) => kept(&Path2::Line(a, b))
                .iter()
                .map(|part| Center::Thin(part.at(0.0), part.at(1.0)))
                .collect(),
            other => vec![other],
        })
        .collect()
}
