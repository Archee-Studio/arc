use std::cell::RefCell;

use arc_kernel::solid::Body;

use crate::ink::flat::Box2;
use crate::project::view::keep::{astride, auto_sliced, opened, yielded};
use crate::project::view::look::memo::{Cut, Key, Plain};
use crate::project::view::open::{self, Made, Mode, Spot, matches_prefix};
use crate::project::view::sight::castings;
use crate::project::view::window;

use super::Shot;

pub(crate) fn cover_view(
    shot: Shot<'_>,
    made: Made,
    (name, spots, fixed): (&str, &[Spot], &[bool]),
    (plain, key, used): (&mut Plain, &Key, &mut [bool]),
    scale: f64,
) -> Made {
    let Shot {
        bodies,
        keep: base_keep,
        camera,
        ..
    } = shot;
    for (spot, used) in spots.iter().zip(used.iter_mut()) {
        *used |= spot.mode() == Mode::Section && spot.shows(name);
    }
    let here: Vec<&Spot> = spots
        .iter()
        .filter(|spot| spot.mode() == Mode::Section && spot.shows(name))
        .collect();
    let mut pieces = Vec::with_capacity(here.len());
    let mut piece_keeps = Vec::with_capacity(here.len());
    for spot in &here {
        let mut piece = spot.piece(&camera, 0.0).scaled(scale);
        let auto = if spot.ringed_spot() || spot.fresh() && spot.partial(bodies) {
            vec![false; bodies.len()]
        } else {
            auto_sliced(bodies, fixed, &spot.path)
        };
        let sliced: Vec<bool> = bodies
            .iter()
            .enumerate()
            .map(|(idx, body)| {
                fixed.get(idx) == Some(&true)
                    && !spot.excludes(&body.path)
                    && (spot.slices(&body.path) || auto.get(idx).copied().unwrap_or(false))
            })
            .collect();
        let mut open = opened(bodies, base_keep, &spot.path);
        if spot.polygon()
            && let Some(cut_plane) = piece.plane
        {
            let ring_box = piece.reach();
            for (idx, (flag, body)) in open.iter_mut().zip(bodies).enumerate() {
                let is_sliced = sliced.get(idx).copied().unwrap_or(false);
                let is_whole = fixed.get(idx) == Some(&true) || base_keep.get(idx) == Some(&true);
                let targeted = spot.fresh()
                    || (!spot.path.is_empty() && matches_prefix(&body.path, &spot.path));
                let want_slice = is_sliced
                    || spot.slices(&body.path)
                    || (targeted && fixed.get(idx) != Some(&true));
                if spot.excludes(&body.path) || (is_whole && !want_slice) {
                    *flag = false;
                    continue;
                }
                if let Some(b) = body.bounds()
                    && cut_plane.holds(&b)
                    && ring_box.is_none_or(|rb| {
                        Box2::around(b.corners().map(|p| camera.flat(p)))
                            .is_some_and(|fb| fb.meets(rb))
                    })
                {
                    *flag = true;
                }
            }
        }
        for (idx, (flag, body)) in open.iter_mut().zip(bodies).enumerate() {
            let is_sliced = sliced.get(idx).copied().unwrap_or(false);
            if spot.excludes(&body.path) {
                *flag = false;
            } else if (is_sliced || spot.slices(&body.path))
                && let Some(cut_plane) = piece.plane
                && body.bounds().is_some_and(|b| cut_plane.holds(&b))
            {
                *flag = true;
            } else if spot.ringed_spot() && fixed.get(idx) == Some(&true) {
                *flag = false;
            }
        }
        let piece_keep: Vec<bool> = bodies
            .iter()
            .enumerate()
            .map(|(idx, body)| {
                spot.excludes(&body.path)
                    || (base_keep.get(idx).copied().unwrap_or(false)
                        && !open.get(idx).copied().unwrap_or(false))
            })
            .collect();
        piece.set_sliced(sliced);
        pieces.push(piece);
        piece_keeps.push(piece_keep);
    }
    let veils: Vec<Option<Vec<Body>>> = pieces
        .iter()
        .zip(&piece_keeps)
        .map(|(piece, keep)| {
            let ahead: Vec<bool> = bodies.iter().map(|body| piece.excludes(&body.path)).collect();
            yielded(bodies, (keep, &ahead), shot.plain, piece.plane?)
        })
        .collect();
    let plain = RefCell::new(plain);
    let cast = castings(shot.root, bodies);
    open::cover(
        made,
        &pieces,
        &camera,
        (bodies, fixed, &veils),
        scale,
        &|index, piece| {
            let plane = piece.plane;
            let across = plane.map_or_else(
                || vec![false; bodies.len()],
                |plane| astride(bodies, fixed, &camera, plane, &|p| piece.holds(p)),
            );
            let excluded: Vec<bool> = bodies
                .iter()
                .zip(across)
                .map(|(body, across)| across || piece.excludes(&body.path))
                .collect();
            let keep = piece_keeps.get(index).map_or(base_keep, Vec::as_slice);
            let piece_shot = Shot {
                keep,
                excluded: &excluded,
                ..shot
            };
            let narrowed = plane.map_or_else(
                || bodies.to_vec(),
                |plane| window::narrowed(&piece_shot, piece, plane),
            );
            let cut = Cut {
                plane,
                keep: keep.to_vec(),
                whole: excluded.clone(),
                bodies: narrowed,
            };
            let made = plain.borrow_mut().cut(key, cut, |bodies| {
                Shot {
                    bodies,
                    keep,
                    excluded: &excluded,
                    ..shot
                }
                .take(plane)
            });
            open::settled(made, piece, (bodies, &cast), scale)
        },
    )
}
