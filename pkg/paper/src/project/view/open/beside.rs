use arc_kernel::solid::Body;

use crate::project::view::camera::Camera;
use crate::project::view::detail::flowing;
use crate::project::view::open::border::Stop;
use crate::project::view::open::edge::Steps;
use crate::project::view::open::{Box2, P2, Path2, Piece, Spot, solid_at, within};

const NEAR: f64 = 4.0;
const LEVEL: f64 = 0.5;
const SPOTS: usize = 240;
const HIDDEN: f64 = 0.2;
const PAST: f64 = 0.05;

fn deep(piece: &Piece, camera: &Camera) -> Option<f64> {
    piece.plane.map(|plane| camera.toward.dot(plane.at))
}

fn level(a: &Piece, b: &Piece, camera: &Camera) -> bool {
    let depths = deep(a, camera).zip(deep(b, camera));
    depths.is_some_and(|(a, b)| (a - b).abs() < LEVEL)
}

fn apart(p: P2, ring: &[P2]) -> f64 {
    if within(ring, None, p) {
        return 0.0;
    }
    let next = ring.iter().cycle().skip(1);
    let side = |(a, b): (&P2, &P2)| {
        let long = a.to(*b);
        if long < 1e-9 {
            return a.to(p);
        }
        let along = P2::new(p.x - a.x, p.y - a.y).dot(a.way(*b)).clamp(0.0, long);
        a.along(a.way(*b), along).to(p)
    };
    ring.iter().zip(next).map(side).fold(f64::MAX, f64::min)
}

fn touching(a: &[P2], b: &[P2], solid: &dyn Fn(P2) -> bool, scale: f64) -> bool {
    let near = |from: &[P2], to: &[P2]| {
        let stride = from.len().div_ceil(SPOTS).max(1);
        from.iter()
            .step_by(stride)
            .any(|p| apart(*p, to) * scale < NEAR && solid(*p))
    };
    near(a, b) || near(b, a)
}

pub(crate) fn stops(
    pieces: &[Piece],
    refined: &[Piece],
    camera: &Camera,
    solid: &dyn Fn(usize, P2) -> bool,
    scale: f64,
) -> Vec<Vec<Stop>> {
    let mut out: Vec<Vec<Stop>> = vec![Vec::new(); pieces.len()];
    for (i, a) in refined.iter().enumerate() {
        for (j, b) in refined.iter().enumerate().skip(i + 1) {
            if a.names.is_empty() || b.names.is_empty() || level(a, b, camera) {
                continue;
            }
            let both = |p: P2| solid(i, p) && solid(j, p);
            if !touching(&a.ring, &b.ring, &both, scale) {
                continue;
            }
            let Some((own, other)) = Stop::between(&a.marks, &b.marks) else {
                continue;
            };
            out.get_mut(i).into_iter().for_each(|stops| stops.push(own));
            out.get_mut(j).into_iter().for_each(|stops| stops.push(other));
        }
    }
    out
}

pub(crate) fn ends(pieces: &mut [Piece], stops: &[Vec<Stop>]) {
    let rings: Vec<Vec<P2>> = pieces.iter().map(|piece| piece.ring.clone()).collect();
    for (index, (piece, stops)) in pieces.iter_mut().zip(stops).enumerate() {
        for stop in stops {
            let (low, high) = stop.line();
            let out = low.way(high).left();
            let out = P2::new(-out.x, -out.y);
            let next = piece.corners.iter().cycle().skip(1);
            let on = |p: &P2| (p.dot(out) - stop.at).abs() < PAST;
            let sides = piece.corners.iter().zip(next).filter(|(a, b)| on(a) && on(b));
            let free = |p: P2| {
                let past = p.along(out, PAST);
                let mut others = rings.iter().enumerate().filter(|(other, _)| *other != index);
                !others.any(|(_, ring)| within(ring, None, past))
            };
            let lines: Vec<Path2> = sides
                .flat_map(|(a, b)| crate::project::view::detail::clipped(&Path2::Line(*a, *b), &free))
                .collect();
            piece.breaks.extend(lines);
        }
    }
}

fn hides(front: &Piece, back: &Piece, camera: &Camera) -> bool {
    let boxed = |piece: &Piece| Box2::around(piece.marks.iter().copied());
    let Some((a, b)) = boxed(front).zip(boxed(back)) else {
        return false;
    };
    let across = |low: f64, high: f64| (high - low).max(0.0);
    let shared = across(a.low.x.max(b.low.x), a.high.x.min(b.high.x))
        * across(a.low.y.max(b.low.y), a.high.y.min(b.high.y));
    let own = across(b.low.x, b.high.x) * across(b.low.y, b.high.y);
    let depths = deep(front, camera).zip(deep(back, camera));
    shared > HIDDEN * own && depths.is_some_and(|(a, b)| a > b + LEVEL)
}

pub(crate) fn joined(
    spots: Vec<Spot>,
    bodies: &[Body],
    fixed: &[bool],
    views: &[String],
    scale: f64,
) -> (Vec<Spot>, Vec<String>) {
    let active: Vec<bool> = fixed.iter().map(|fixed| !fixed).collect();
    let seen = |spot: &Spot| {
        let view = spot.view.as_deref()?;
        let whole = !view.starts_with("section") && views.iter().any(|name| name == view);
        (whole && spot.alike(spot)).then(|| Camera::named(view)).flatten()
    };
    let refine = |spot: &Spot, camera: &Camera| {
        let piece = spot.piece(camera, 0.0).scaled(scale);
        let solid = |p: P2| solid_at(&piece, camera, (bodies, &active), p);
        let steps = Steps::default();
        piece.refined(bodies, camera, (&solid, &active), &steps, scale)
    };
    let shaped: Vec<(Spot, Option<Piece>)> = spots
        .into_iter()
        .map(|spot| {
            let piece = seen(&spot).map(|camera| refine(&spot, &camera));
            (spot, piece)
        })
        .collect();
    let mut notes = Vec::new();
    let hid: Vec<bool> = shaped
        .iter()
        .map(|(spot, piece)| {
            let (Some(piece), Some(camera)) = (piece, seen(spot)) else {
                return false;
            };
            let front = shaped.iter().find(|(other, ahead)| {
                let ahead = ahead.as_ref();
                other.alike(spot) && ahead.is_some_and(|ahead| hides(ahead, piece, &camera))
            });
            if let Some((front, _)) = front {
                let own = |spot: &Spot| {
                    let path = spot.path.as_str();
                    path.split_once('.').map_or(path, |(_, rest)| rest).to_owned()
                };
                let (name, front) = (own(spot), own(front));
                notes.push(format!(
                    "`{name}` stands behind `{front}` in the view {}, so only `{front}` is laid open; name another copy of it, such as `{name}#2`, or another view",
                    spot.view.as_deref().unwrap_or("front"),
                ));
            }
            front.is_some()
        })
        .collect();
    let mut out: Vec<Spot> = Vec::with_capacity(shaped.len());
    let mut rings: Vec<Option<Piece>> = Vec::new();
    for (spot, own) in shaped.into_iter().zip(hid).filter(|(_, hid)| !hid).map(|(own, _)| own) {
        let (Some(piece), Some(camera)) = (own.as_ref(), seen(&spot)) else {
            out.push(spot);
            rings.push(own);
            continue;
        };
        let solid = |p: P2| solid_at(piece, &camera, (bodies, &active), p);
        let beside = out.iter().zip(&rings).position(|(known, ring)| {
            known.alike(&spot)
                && ring.as_ref().is_some_and(|ring| {
                    level(ring, piece, &camera)
                        && touching(&flowing(&ring.corners), &flowing(&piece.corners), &solid, scale)
                })
        });
        if let Some(index) = beside
            && let Some((known, ring)) = out.get_mut(index).zip(rings.get_mut(index))
        {
            known.takes(&spot);
            *ring = Some(refine(known, &camera));
            continue;
        }
        out.push(spot);
        rings.push(own);
    }
    (out, notes)
}
