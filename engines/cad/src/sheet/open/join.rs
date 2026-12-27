use super::super::detail::clipped;
use super::mask::{self, PROBE};
use super::{EDGE, Piece};
use crate::flat::{Box2, P2, Path2};

const JOINT: f64 = 0.02;
const ROUGH: f64 = 0.1;

fn size(ring: &[P2]) -> f64 {
    mask::signed_area(ring).abs()
}

fn meet(a: &Piece, b: &Piece) -> bool {
    mask::interacts(std::slice::from_ref(&a.ring), &b.ring)
}

fn alike(a: &Piece, b: &Piece) -> bool {
    let level = match (a.plane, b.plane) {
        (Some(a), Some(b)) => {
            (a.toward - b.toward).size() < EDGE && (a.at - b.at).dot(a.toward).abs() < EDGE
        }
        (None, None) => true,
        _ => false,
    };
    let open = a.veil.is_empty() && b.veil.is_empty();
    level && open && a.exclude == b.exclude && a.sliced == b.sliced
}

fn chained(mut left: Vec<(P2, P2)>) -> Vec<Vec<P2>> {
    let mut out = Vec::new();
    while let Some((first, mut end)) = left.pop() {
        let mut ring = vec![first];
        while end.to(first) > JOINT {
            let next = left
                .iter()
                .enumerate()
                .map(|(index, (from, _))| (index, from.to(end)))
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .filter(|(_, gap)| *gap < JOINT);
            let Some((index, _)) = next else {
                ring.clear();
                break;
            };
            let (from, to) = left.swap_remove(index);
            ring.push(from);
            end = to;
        }
        if ring.len() > 2 {
            out.push(ring);
        }
    }
    out
}

fn outline(a: &[P2], b: &[P2]) -> Option<Vec<P2>> {
    let sides = mask::ring_segments(&[a.to_vec(), b.to_vec()]);
    let held = |p: P2| mask::in_poly(a, p) || mask::in_poly(b, p);
    let mut kept: Vec<(P2, P2)> = Vec::new();
    for (from, to) in mask::split_against(&sides, &sides) {
        let middle = from.mix(to, 0.5);
        let side = from.way(to).left();
        let (left, right) = (
            held(middle.along(side, PROBE)),
            held(middle.along(side, -PROBE)),
        );
        let (from, to) = if left { (from, to) } else { (to, from) };
        let known = |known: &(P2, P2)| known.0.to(from) < PROBE && known.1.to(to) < PROBE;
        if left != right && !kept.iter().any(known) {
            kept.push((from, to));
        }
    }
    chained(kept)
        .into_iter()
        .max_by(|a, b| size(a).total_cmp(&size(b)))
        .filter(|ring| size(ring) >= size(a).max(size(b)) - ROUGH)
}

fn one(a: &Piece, b: &Piece) -> Option<Piece> {
    let ring = outline(&a.ring, &b.ring)?;
    let past = |piece: &Piece, other: &Piece| -> Vec<Path2> {
        let free = |p: P2| !mask::in_poly(&other.ring, p);
        let paths = piece.break_paths();
        paths.iter().flat_map(|path| clipped(path, &free)).collect()
    };
    let mut out = a.clone();
    out.breaks = [past(a, b), past(b, a)].concat();
    out.corners.clone_from(&ring);
    out.reach = Box2::around(ring.iter().copied());
    out.ring = ring;
    out.masks.extend(b.masks.iter().cloned());
    Some(out)
}

fn yielded(pieces: &mut [(usize, Piece)]) {
    let known: Vec<Piece> = pieces.iter().map(|(_, piece)| piece.clone()).collect();
    for (index, (_, piece)) in pieces.iter_mut().enumerate() {
        for (other, winner) in known.iter().enumerate() {
            let smaller = size(&winner.ring).total_cmp(&size(&piece.ring));
            let wins = other != index && smaller.then(other.cmp(&index)).is_lt();
            let plain = !winner.overrides() && !piece.overrides();
            if wins && plain && winner.veil.is_empty() && meet(piece, winner) {
                piece.given.push(winner.ring.clone());
                piece.masks.push(winner.ring.clone());
            }
        }
    }
}

pub(super) fn joined(pieces: Vec<Piece>) -> Vec<(usize, Piece)> {
    let mut out: Vec<(usize, Piece)> = Vec::new();
    for (index, piece) in pieces.into_iter().enumerate() {
        let mut now = (index, piece);
        while let Some((at, both)) = out.iter().enumerate().find_map(|(at, (_, known))| {
            (alike(known, &now.1) && meet(known, &now.1))
                .then(|| one(known, &now.1))
                .flatten()
                .map(|both| (at, both))
        }) {
            let (first, _) = out.remove(at);
            now = (first, both);
        }
        out.push(now);
    }
    out.sort_by_key(|(index, _)| *index);
    yielded(&mut out);
    out
}

#[cfg(test)]
#[path = "join.test.rs"]
mod tests;
