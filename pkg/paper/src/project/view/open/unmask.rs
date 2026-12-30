use std::f64::consts::TAU;

use arc_kernel::solid::Body;

pub(crate) use crate::ink::flat::{Box2, Ink, P2, Path2, Stroke, bows};
use crate::project::view::camera::Camera;
use crate::project::view::open::edge;
use crate::project::view::open::edge::AxisRule;
use crate::project::view::open::{Made, Piece, mask, spot};
use crate::project::view::section::Loop;
use crate::project::view::sight::Plane;

const DEEP: f64 = 1e-3;
const FAR: f64 = 1e4;
const SHAVED: f64 = 0.02;

fn seg_dist(p: P2, a: P2, b: P2) -> f64 {
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    let len_sq = dx.mul_add(dx, dy * dy);
    if len_sq <= 1e-12 {
        return p.to(a);
    }
    let t = ((p.x - a.x).mul_add(dx, (p.y - a.y) * dy) / len_sq).clamp(0.0, 1.0);
    p.to(P2::new(t.mul_add(dx, a.x), t.mul_add(dy, a.y)))
}

fn wrap_angle(a: f64) -> f64 {
    if a.is_finite() {
        a.rem_euclid(TAU)
    } else {
        0.0
    }
}

fn arc_dist(p: P2, center: P2, radius: f64, from: f64, sweep: f64) -> f64 {
    let ang = (p.y - center.y).atan2(p.x - center.x);
    let (start, span) = if sweep >= 0.0 {
        (from, sweep)
    } else {
        (from + sweep, -sweep)
    };
    let rel = wrap_angle(ang - start);
    if span >= TAU - 1e-9 || rel <= span {
        return (p.to(center) - radius).abs();
    }
    let a = center.polar(radius, start);
    let b = center.polar(radius, start + span);
    p.to(a).min(p.to(b))
}

fn path_bounds(path: &Path2) -> Option<Box2> {
    let box2 = match path {
        Path2::Line(a, b) => Box2::around([*a, *b])?,
        Path2::Poly(pts) => Box2::around(pts.iter().copied())?,
        Path2::Arc { center, radius, .. } => Box2 {
            low: center.shift(-*radius, -*radius),
            high: center.shift(*radius, *radius),
        },
        Path2::Ellipse { .. } | Path2::Bend(_) => {
            Box2::around((0..=24).map(|i| path.at(f64::from(i) / 24.0)))?
        }
    };
    Some(Box2 {
        low: box2.low.shift(-SHAVED, -SHAVED),
        high: box2.high.shift(SHAVED, SHAVED),
    })
}

fn path_near(path: &Path2, p: P2, tol: f64) -> bool {
    match path {
        Path2::Line(a, b) => seg_dist(p, *a, *b) <= tol,
        Path2::Poly(pts) => pts
            .windows(2)
            .any(|pair| matches!(pair, [a, b] if seg_dist(p, *a, *b) <= tol)),
        Path2::Arc {
            center,
            radius,
            from,
            sweep,
        } => arc_dist(p, *center, *radius, *from, *sweep) <= tol,
        Path2::Ellipse { .. } | Path2::Bend(_) => {
            let pts: Vec<P2> = (0..=24).map(|i| path.at(f64::from(i) / 24.0)).collect();
            pts.windows(2)
                .any(|pair| matches!(pair, [a, b] if seg_dist(p, *a, *b) <= tol))
        }
    }
}

fn box_has(b: Box2, p: P2) -> bool {
    p.x >= b.low.x && p.x <= b.high.x && p.y >= b.low.y && p.y <= b.high.y
}

fn body_paths(
    plain: &Made,
    bodies: &[Body],
    keep: impl Fn(usize, &Body) -> bool,
) -> Vec<(Box2, Path2)> {
    let names: Vec<&str> = bodies
        .iter()
        .enumerate()
        .filter(|(idx, body)| keep(*idx, body))
        .map(|(_, body)| body.path.as_str())
        .collect();
    if names.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for (owner, path) in &plain.traces {
        let mine = names
            .iter()
            .any(|name| *name == owner.as_ref() || spot::matches_prefix(owner, name));
        if mine && let Some(b) = path_bounds(path) {
            out.push((b, path.clone()));
        }
    }
    for (idx, rings) in &plain.cut {
        let Some(body) = bodies.get(*idx) else {
            continue;
        };
        if !keep(*idx, body) {
            continue;
        }
        for ring in rings {
            let mut closed = ring.clone();
            closed.extend(ring.first().copied());
            for bow in bows(&closed) {
                if let Some(b) = path_bounds(&bow) {
                    out.push((b, bow));
                }
            }
        }
    }
    out
}

fn on_paths(paths: &[(Box2, Path2)], p: P2) -> bool {
    paths
        .iter()
        .any(|(b, path)| box_has(*b, p) && path_near(path, p, SHAVED))
}

fn stroke_excluded(path: &Path2, owned: &[(Box2, Path2)], excluded: &[(Box2, Path2)]) -> bool {
    if excluded.is_empty() {
        return false;
    }
    const SPOTS: [f64; 7] = [0.07, 0.23, 0.38, 0.5, 0.61, 0.79, 0.94];
    let ex_hits = SPOTS
        .iter()
        .filter(|t| on_paths(excluded, path.at(**t)))
        .count();
    if ex_hits == 0 {
        return false;
    }
    let ow_hits = SPOTS
        .iter()
        .filter(|t| on_paths(owned, path.at(**t)))
        .count();
    ex_hits >= ow_hits
}

pub(crate) fn in_front(
    bodies: &[Body],
    active: &[bool],
    camera: &Camera,
    plane: Plane,
    p: P2,
) -> bool {
    let from = camera.right * p.x + camera.up * p.y - camera.toward * FAR;
    let cut_d = camera.toward.dot(plane.at) + FAR;
    bodies.iter().zip(active).any(|(body, flag)| {
        *flag
            && body
                .spans(from, camera.toward)
                .iter()
                .any(|(_, end)| *end > cut_d + SHAVED)
    })
}

pub(crate) fn changes(
    piece: &Piece,
    active: &[bool],
    others: &[(&Piece, &Vec<bool>)],
    camera: &Camera,
    (bodies, areas): (&[Body], &[Option<Box2>]),
    p: P2,
) -> bool {
    if piece.veiled(p) {
        return false;
    }
    let from = camera.right * p.x + camera.up * p.y - camera.toward * FAR;
    let depth = |plane: Plane| camera.toward.dot(plane.at) + FAR;
    let around: Vec<&(&Piece, &Vec<bool>)> =
        others.iter().filter(|(other, _)| other.holds(p)).collect();
    let mut nearest: Option<(f64, usize, bool)> = None;
    for (index, (body, area)) in bodies.iter().zip(areas).enumerate() {
        if !area.is_some_and(|area| area.holds(p)) {
            continue;
        }
        let limit = around
            .iter()
            .filter(|(_, open)| open.get(index) == Some(&true))
            .filter_map(|(other, _)| other.plane.map(depth))
            .fold(f64::INFINITY, f64::min);
        let front = body
            .spans(from, camera.toward)
            .into_iter()
            .filter(|(low, _)| *low < limit)
            .map(|(_, high)| high.min(limit))
            .fold(f64::NEG_INFINITY, f64::max);
        if front.is_finite() && nearest.is_none_or(|(known, ..)| front > known) {
            nearest = Some((front, index, front >= limit));
        }
    }
    let Some((front, index, already)) = nearest else {
        return false;
    };
    let own = active.get(index) == Some(&true);
    piece.plane.map_or(own, |plane| {
        let cut = depth(plane);
        own && (front > cut + SHAVED || (!already && front > cut - SHAVED))
    })
}

pub(crate) fn on_plane_solid(
    bodies: &[Body],
    active: &[bool],
    camera: &Camera,
    plane: Plane,
    p: P2,
) -> bool {
    let deep = camera.toward.dot(plane.at) - DEEP;
    let at = camera.right * p.x + camera.up * p.y + camera.toward * deep;
    bodies
        .iter()
        .zip(active)
        .any(|(body, flag)| *flag && body.contains(at))
}

fn clip_strokes(out: &mut Vec<Stroke>, path: &Path2, ink: Ink, held: &dyn Fn(P2) -> bool) {
    let parts = crate::project::view::detail::clipped(path, held).into_iter();
    out.extend(parts.map(|path| Stroke { ink, path }));
}

pub(crate) fn unmask(
    plain: Made,
    piece: &Piece,
    (bodies, unmasked): (&[Body], &[bool]),
    (camera, plane): (&Camera, Plane),
    exterior: &Made,
    scale: f64,
) -> Made {
    let break_solid = |p: P2| {
        in_front(bodies, unmasked, camera, plane, p)
            || on_plane_solid(bodies, unmasked, camera, plane, p)
    };
    let mut piece = if piece.is_wanted() {
        piece.clone().scaled(scale).shaped(&break_solid, scale)
    } else {
        piece.clone()
    };
    if piece.corners.len() >= 3 {
        let shaped = edge::shape_with(
            &piece.corners,
            &piece.target,
            bodies,
            camera,
            &break_solid,
            (AxisRule::WaveSolid, &edge::Steps::default()),
            scale,
        );
        let reach = Box2::around(shaped.ring.iter().copied());
        piece.ring = shaped.ring;
        piece.breaks = shaped.breaks;
        piece.reach = reach;
    }
    let all_unmasked = unmasked.iter().all(|flag| *flag);
    let owned = if all_unmasked {
        Vec::new()
    } else {
        body_paths(&plain, bodies, |idx, _| unmasked.get(idx) == Some(&true))
    };
    let excluded = if all_unmasked {
        Vec::new()
    } else {
        body_paths(&plain, bodies, |idx, body| {
            unmasked.get(idx) == Some(&false) && piece.excludes(&body.path)
        })
    };
    let ring_mask = [piece.ring.clone()];
    let mut cut: Vec<(usize, Vec<Loop>)> = Vec::new();
    for (body, found) in &plain.cut {
        if unmasked.get(*body) == Some(&true) {
            let held = mask::subtract(found, &ring_mask);
            if !held.is_empty() {
                cut.push((*body, held));
            }
        } else {
            cut.push((*body, found.clone()));
        }
    }
    let mut out = Made {
        cut,
        tips: plain.tips,
        strokes: Vec::new(),
        traces: [exterior.traces.as_slice(), &plain.traces].concat(),
        windows: plain.windows,
    };
    piece.patch(&mut out.tips, &exterior.tips);
    let keep_plain = |p: P2| {
        !piece.holds(p)
            || (!all_unmasked
                && !in_front(bodies, unmasked, camera, plane, p)
                && !on_paths(&owned, p))
    };
    let inside = |p: P2| piece.holds(p);
    for stroke in &plain.strokes {
        if stroke_excluded(&stroke.path, &owned, &excluded) {
            out.strokes.push(stroke.clone());
        } else {
            clip_strokes(&mut out.strokes, &stroke.path, stroke.ink, &keep_plain);
        }
    }
    for stroke in &exterior.strokes {
        clip_strokes(&mut out.strokes, &stroke.path, stroke.ink, &inside);
    }
    for path in piece.break_paths() {
        clip_strokes(&mut out.strokes, &path, Ink::Thin, &break_solid);
    }
    out
}
