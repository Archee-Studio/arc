use std::sync::Arc;

use super::super::detail::clipped;
use super::super::helix;
use super::{Made, Piece, mask};
use crate::flat::{Ink, P2, Stroke};
use crate::sight::Trace;

pub(super) type Take<'a> = &'a dyn Fn(&Piece) -> Made;
pub(super) type TakeIndexed<'a> = &'a dyn Fn(usize, &Piece) -> Made;

pub(super) fn held<'a>(
    traces: &'a [Trace],
    keep: &'a dyn Fn(P2) -> bool,
) -> impl Iterator<Item = Trace> + 'a {
    traces.iter().flat_map(move |(name, path)| {
        let parts = clipped(path, keep).into_iter();
        parts.map(move |part| (Arc::<str>::clone(name), part))
    })
}

pub(in crate::sheet) fn blend(pieces: &[Piece], take: Take<'_>) -> Made {
    blend_with(pieces, &|_, piece| take(piece))
}

pub(super) fn blend_with(pieces: &[Piece], take: TakeIndexed<'_>) -> Made {
    let results: Vec<Made> = pieces
        .iter()
        .enumerate()
        .map(|(index, piece)| take(index, piece))
        .collect();
    let has_override = pieces.iter().any(Piece::overrides);
    let mut out = Made::default();
    for (index, (piece, made)) in pieces.iter().zip(&results).enumerate() {
        let others: Vec<(&Piece, &Made)> = if has_override && !piece.overrides() {
            pieces
                .iter()
                .zip(&results)
                .enumerate()
                .filter(|(other, (later, _))| *other != index && later.overrides())
                .map(|(_, pair)| pair)
                .collect()
        } else {
            Vec::new()
        };
        let covered = |p: P2| others.iter().any(|(later, _)| later.holds(p));
        out.traces
            .extend(held(&made.traces, &|p| piece.holds(p) && !covered(p)));
        for stroke in &made.strokes {
            let parts = clipped(&stroke.path, &|p| piece.holds(p) && !covered(p));
            let kept = if !others.is_empty() && stroke.ink == Ink::Thin {
                helix::drop_thin(parts, &stroke.path)
            } else {
                parts
            };
            out.strokes.extend(kept.into_iter().map(|path| Stroke {
                ink: stroke.ink,
                path,
            }));
        }
        for (body, found) in &made.cut {
            let faces = piece.faces(found);
            let held = if others
                .iter()
                .any(|(_, m)| m.cut.iter().any(|(k, _)| k == body))
            {
                let mut masks = piece.masks.clone();
                for (later, later_made) in &others {
                    if later_made.cut.iter().any(|(known, _)| known == body) {
                        masks.push(later.ring.clone());
                    }
                }
                mask::subtract(&faces, &masks)
            } else {
                mask::subtract(&faces, &piece.masks)
            };
            if held.is_empty() {
                continue;
            }
            match out.cut.iter_mut().find(|(known, _)| known == body) {
                Some((_, known)) => known.extend(held),
                None => out.cut.push((*body, held)),
            }
        }
        piece.patch(&mut out.tips, &made.tips);
    }
    out
}

#[cfg(test)]
#[path = "blend.test.rs"]
mod tests;
