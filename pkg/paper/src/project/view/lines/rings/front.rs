use arc_kernel::solid::{Body, Box3, V3};

use crate::ink::flat::{Box2, Ink, P2, Path2, Stroke};
use crate::project::view::camera::Camera;
use crate::project::view::detail::sifted;
use crate::project::view::lines::{Center, Clip};
use crate::project::view::open::{Mode, Spot};

const FAR: f64 = 1e4;
const PROUD: f64 = 1.0;
const STEP: f64 = 2.0;
const LEAST: f64 = 1.0;
const SIDE_TOL: f64 = 0.5;

pub(crate) fn side_visible(
    strokes: &[Stroke],
    camera: &Camera,
    ends: (V3, V3),
    radii: &[f64],
) -> bool {
    let a = camera.flat(ends.0);
    let b = camera.flat(ends.1);
    let len = a.to(b);
    if len <= SIDE_TOL {
        return false;
    }
    let min_overlap = (len * 0.15).max(5.0).min(len * 0.5);
    let way = a.way(b);
    let normal = way.left();
    strokes.iter().any(|stroke| {
        if stroke.ink != Ink::Outline {
            return false;
        }
        let Path2::Line(p, q) = stroke.path else {
            return false;
        };
        let dp = P2::new(p.x - a.x, p.y - a.y);
        let dq = P2::new(q.x - a.x, q.y - a.y);
        let n_p = dp.dot(normal);
        let n_q = dq.dot(normal);
        if (n_p - n_q).abs() > 0.1 {
            return false;
        }
        let dist = n_p.abs();
        let (t0, t1) = (dp.dot(way), dq.dot(way));
        let overlap = t0.max(t1).min(len) - t0.min(t1).max(0.0);
        overlap > min_overlap && radii.iter().any(|r| (dist - r).abs() <= SIDE_TOL)
    })
}

pub(crate) fn unseen(clip: Option<&Clip>, bodies: &[Body], body_idx: usize) -> bool {
    clip.zip(bodies.get(body_idx))
        .and_then(|(clip, body)| clip.drawn_of(body_idx, body))
        .is_some_and(|drawn| drawn.is_empty())
}

pub(crate) fn coaxial_seen(
    clip: Option<&Clip>,
    bodies: &[Body],
    camera: &Camera,
    center: P2,
    tol: (f64, f64),
    turns: impl Iterator<Item = (usize, V3, V3)>,
) -> bool {
    let Some(clip) = clip else {
        return true;
    };
    let (end_on, dedup_tol) = tol;
    let mut any_drawn = false;
    let mut checked = false;
    for (body_idx, origin, axis) in turns {
        if axis.dot(camera.toward).abs() <= end_on || camera.flat(origin).to(center) >= dedup_tol {
            continue;
        }
        let Some(body) = bodies.get(body_idx) else {
            continue;
        };
        if let Some(drawn) = clip.drawn_of(body_idx, body) {
            checked = true;
            if !drawn.is_empty() {
                any_drawn = true;
                break;
            }
        }
    }
    !checked || any_drawn
}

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

pub(crate) fn clip_root(
    spots: &[Spot],
    camera: &Camera,
    body_path: &str,
    items: Vec<Center>,
) -> Vec<Center> {
    let same_cam = |name: &str| {
        Camera::named(name).is_some_and(|other| {
            other.toward.dot(camera.toward) > 0.999
                && other.right.dot(camera.right) > 0.999
                && other.up.dot(camera.up) > 0.999
        })
    };
    let windows: Vec<_> = spots
        .iter()
        .filter(|spot| {
            spot.mode() == Mode::Section
                && spot.excludes(body_path)
                && spot
                    .view
                    .as_deref()
                    .map_or_else(|| same_cam("front"), same_cam)
        })
        .map(|spot| spot.piece(camera, 0.0))
        .collect();
    if windows.is_empty() {
        return items;
    }
    let inside = |p: P2| windows.iter().any(|piece| piece.holds(p));
    let kept = |path: &Path2| {
        let steps = (path.length() / STEP).ceil().clamp(24.0, 720.0);
        let steps = (24..=720).step_by(8).find(|own| f64::from(*own) >= steps);
        sifted(path, steps.unwrap_or(720), &inside)
            .into_iter()
            .filter(|part| part.length() > LEAST)
            .collect::<Vec<_>>()
    };
    items
        .into_iter()
        .flat_map(|center| match center {
            Center::Hidden(path) => kept(&path).into_iter().map(Center::Hidden).collect(),
            other => vec![other],
        })
        .collect()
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
