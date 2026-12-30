use arc_kernel::solid::Body;

use crate::ink::flat::{Box2, Ink, P2, Path2, Stroke};
use crate::project::view::camera::Camera;
use crate::project::view::detail::clipped;
use crate::project::view::keep::kept;
use crate::project::view::sight::Plane;

use super::blend::{self, blend_with};
use super::edge::Steps;
use super::{FAR, Made, Piece, beside, lies, mask, part, unmask};

const LOOSE: f64 = 0.8;

pub(crate) fn mend(
    plain: Made,
    piece: &Piece,
    (bodies, opened, whole_kept): (&[Body], &[bool], &[bool]),
    (camera, plane): (&Camera, Plane),
    made: &Made,
    scale: f64,
) -> Made {
    let only_cut = plain.strokes.is_empty() && plain.cut.is_empty();
    let solid = |p: P2| {
        unmask::on_plane_solid(bodies, opened, camera, plane, p)
            || (!only_cut && unmask::in_front(bodies, opened, camera, plane, p))
    };
    let mut piece = piece.refined(bodies, camera, (&solid, opened), &Steps::default(), scale);
    let ring_box = piece
        .reach
        .or_else(|| Box2::around(piece.ring.iter().copied()));
    piece.masks = mask::silhouettes(bodies, whole_kept, ring_box, plane, camera);
    let mut out = Made {
        cut: plain.cut,
        tips: plain.tips,
        strokes: Vec::new(),
        traces: [made.traces.as_slice(), &plain.traces].concat(),
        windows: plain.windows,
    };
    piece.patch(&mut out.tips, &made.tips);
    let inside = |p: P2| piece.holds(p);
    let outside = |p: P2| !piece.holds(p);
    let mut keep = |path: &Path2, ink: Ink, held: &dyn Fn(P2) -> bool| {
        let parts = clipped(path, held).into_iter();
        out.strokes.extend(parts.map(|path| Stroke { ink, path }));
    };
    for stroke in &plain.strokes {
        keep(&stroke.path, stroke.ink, &outside);
    }
    for stroke in &made.strokes {
        keep(&stroke.path, stroke.ink, &inside);
    }
    let break_solid = |p: P2| !mask::covers(&piece.masks, p) && solid(p);
    for path in piece.break_paths() {
        keep(&path, Ink::Thin, &break_solid);
    }
    let faces = made.cut.iter();
    for (body, found) in faces.filter(|(body, _)| opened.get(*body) == Some(&true)) {
        let held = mask::subtract(&piece.faces(found), &piece.masks);
        if !held.is_empty() {
            out.cut.push((*body, held));
        }
    }
    out
}

pub(super) fn solid_at(piece: &Piece, camera: &Camera, (bodies, active): (&[Body], &[bool]), p: P2) -> bool {
    if piece.veiled(p) {
        return false;
    }
    if let Some(plane) = piece.plane {
        return unmask::on_plane_solid(bodies, active, camera, plane, p)
            || unmask::in_front(bodies, active, camera, plane, p);
    }
    let from = camera.right * p.x + camera.up * p.y - camera.toward * FAR;
    bodies
        .iter()
        .any(|body| !piece.excludes(&body.path) && !body.spans(from, camera.toward).is_empty())
}

pub(super) type Veils<'a> = (&'a [Body], &'a [bool], &'a [Option<Vec<Body>>]);

pub(crate) fn cover(
    plain: Made,
    pieces: &[Piece],
    camera: &Camera,
    (bodies, fixed, veils): Veils<'_>,
    scale: f64,
    take: blend::TakeIndexed<'_>,
) -> Made {
    if pieces.is_empty() {
        return plain;
    }
    let fixed_sets: Vec<Vec<bool>> = pieces
        .iter()
        .map(|piece| piece.fixed_for(bodies, fixed))
        .collect();
    let active_sets: Vec<Vec<bool>> = fixed_sets
        .iter()
        .map(|flags| flags.iter().map(|flag| !flag).collect())
        .collect();
    let outlines = plain.strokes.iter().filter(|stroke| stroke.ink == Ink::Outline);
    let drawn: Vec<(P2, P2)> = outlines
        .filter_map(|stroke| match stroke.path {
            Path2::Line(a, b) => Some((a, b)),
            _ => None,
        })
        .collect();
    let sides: Vec<Vec<(P2, P2)>> = pieces.iter().map(Piece::sides).collect();
    let refined = |index: usize, piece: &Piece, active: &[bool]| {
        let beside = sides.iter().enumerate().filter(|(other, _)| *other != index);
        let stops = piece.stops.iter().map(|stop| stop.line());
        let steps = Steps {
            shared: beside.flat_map(|(_, sides)| sides.clone()).chain(stops).collect(),
            drawn: drawn.clone(),
        };
        let solid = |p: P2| solid_at(piece, camera, (bodies, active), p);
        piece.refined(bodies, camera, (&solid, active), &steps, scale)
    };
    let mut shaped: Vec<Piece> = pieces
        .iter()
        .zip(&active_sets)
        .enumerate()
        .map(|(index, (piece, active))| refined(index, piece, active))
        .collect();
    let solid = |index: usize, p: P2| {
        let own = pieces.get(index).zip(active_sets.get(index));
        own.is_some_and(|(piece, active)| solid_at(piece, camera, (bodies, active), p))
    };
    let stops = beside::stops(pieces, &shaped, camera, &solid, scale);
    for (index, own) in stops.iter().enumerate().filter(|(_, own)| !own.is_empty()) {
        let Some(((piece, active), out)) = pieces
            .get(index)
            .zip(active_sets.get(index))
            .zip(shaped.get_mut(index))
        else {
            continue;
        };
        let mut piece = piece.clone();
        piece.stops.clone_from(own);
        *out = refined(index, &piece, active);
    }
    beside::ends(&mut shaped, &stops);
    let pieces: Vec<Piece> = shaped
        .iter()
        .zip(&fixed_sets)
        .enumerate()
        .map(|(index, (piece, piece_fixed))| {
            let mut out = piece.edged(&plain.strokes);
            if let Some(plane) = out.plane {
                let ring_box = out.reach.or_else(|| Box2::around(out.ring.iter().copied()));
                let veil = veils.get(index).and_then(Option::as_deref).unwrap_or(bodies);
                out.masks = mask::silhouettes(veil, piece_fixed, ring_box, plane, camera);
            }
            out
        })
        .collect();
    let mut out = blend_with(&pieces, take);
    out.traces.extend_from_slice(&plain.traces);
    for (known, plain) in out.tips.iter_mut().zip(&plain.tips) {
        let rest = part(plain, &|p| !pieces.iter().any(|piece| piece.holds(p)));
        known.area += rest.area;
        known.spots.extend(rest.spots);
    }
    let made: Vec<(P2, P2)> = out
        .strokes
        .iter()
        .filter(|stroke| stroke.ink == Ink::Outline)
        .filter_map(|stroke| match stroke.path {
            Path2::Line(a, b) => Some((a, b)),
            _ => None,
        })
        .collect();
    let covered = |p: P2| made.iter().any(|side| lies(p, *side));
    for stroke in &plain.strokes {
        let edge = stroke.ink == Ink::Outline;
        let shown = |piece: &Piece, p: P2| piece.holds(p) && !(edge && piece.rim(p));
        let laid = |p: P2| edge && pieces.iter().any(|piece| piece.laid_on(p)) && !covered(p);
        let free = |p: P2| laid(p) || !pieces.iter().any(|piece| shown(piece, p));
        let parts = clipped(&stroke.path, &free).into_iter();
        out.strokes.extend(parts.map(|path| Stroke {
            ink: stroke.ink,
            path,
        }));
    }
    out.windows.clone_from(&pieces);
    let areas: Vec<Option<Box2>> = bodies
        .iter()
        .map(|body| Box2::around(body.bounds()?.corners().map(|p| camera.flat(p))))
        .collect();
    let gone_sets: Vec<Vec<bool>> = pieces
        .iter()
        .zip(&active_sets)
        .zip(&fixed_sets)
        .map(|((piece, active), held)| {
            let stays = kept(bodies, held, piece.plane);
            let own = bodies.iter().zip(active).zip(stays);
            own.map(|((body, active), stays)| *active || !(stays || piece.excludes(&body.path)))
                .collect()
        })
        .collect();
    for (index, (piece, active)) in pieces.iter().zip(&gone_sets).enumerate() {
        let others: Vec<(&Piece, &Vec<bool>)> = pieces
            .iter()
            .zip(&active_sets)
            .enumerate()
            .filter(|(other, _)| *other != index)
            .map(|(_, pair)| pair)
            .collect();
        let solid = |p: P2| unmask::changes(piece, active, &others, camera, (bodies, &areas), p);
        for path in piece.break_paths() {
            let parts = clipped(&path, &solid)
                .into_iter()
                .filter(|part| part.length() * scale > LOOSE);
            out.strokes.extend(parts.map(|path| Stroke {
                ink: Ink::Thin,
                path,
            }));
        }
    }
    out
}
