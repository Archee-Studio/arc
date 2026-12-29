use std::collections::BTreeMap;

use arc_kernel::solid::{Body, V3};

use super::cut::{Cut, quality, shaped, sixfold};
use super::grid::lattice;
use super::surface::{Surface, settle, surfaces};
use crate::calculix::c3d10_elem::elem_grads_at;

const EDGE_PAIRS: [(usize, usize); 6] = [(0, 1), (1, 2), (2, 0), (0, 3), (1, 3), (2, 3)];
const FACES: [[usize; 6]; 4] = [
    [0, 2, 1, 6, 5, 4],
    [0, 1, 3, 4, 8, 7],
    [1, 2, 3, 5, 9, 8],
    [2, 0, 3, 6, 7, 9],
];
const CORNERS: [[f64; 3]; 4] = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
const FAR: f64 = 0.25;
const THIN: f64 = 0.2;

#[derive(Clone, Debug)]
pub(crate) struct Mesh {
    pub nodes: Vec<V3>,
    pub tets: Vec<[usize; 10]>,
    pub skin: Vec<[usize; 6]>,
    pub volume: f64,
    pub poorest: f64,
    pub pieces: usize,
}

pub(crate) fn pick<const N: usize>(tet: [usize; 10], at: [usize; N]) -> [usize; N] {
    at.map(|index| tet.get(index).copied().unwrap_or_default())
}

fn key(face: [usize; 6]) -> [usize; 3] {
    let [a, b, c, ..] = face;
    let mut key = [a, b, c];
    key.sort_unstable();
    key
}

fn skin(tets: &[[usize; 10]]) -> Vec<[usize; 6]> {
    let mut seen: BTreeMap<[usize; 3], Option<[usize; 6]>> = BTreeMap::new();
    for tet in tets {
        for face in FACES.map(|at| pick(*tet, at)) {
            let _slot = seen.entry(key(face)).and_modify(|kept| *kept = None).or_insert(Some(face));
        }
    }
    seen.into_values().flatten().collect()
}

fn pieces(count: usize, tets: &[[usize; 10]]) -> usize {
    let mut over: Vec<usize> = (0..count).collect();
    let top = |over: &mut Vec<usize>, from: usize| {
        let mut at = from;
        while let Some(next) = over.get(at).copied().filter(|next| *next != at) {
            let after = over.get(next).copied().unwrap_or(next);
            if let Some(slot) = over.get_mut(at) {
                *slot = after;
            }
            at = after;
        }
        at
    };
    for tet in tets {
        let [first, rest @ ..] = *tet;
        for node in rest {
            let (a, b) = (top(&mut over, first), top(&mut over, node));
            if let Some(slot) = over.get_mut(a) {
                *slot = b;
            }
        }
    }
    over.iter().enumerate().filter(|(node, up)| node == *up).count()
}

pub(crate) fn points(nodes: &[V3], tet: [usize; 10]) -> [[f64; 3]; 10] {
    tet.map(|node| nodes.get(node).map_or([0.0; 3], |p| [p.x, p.y, p.z]))
}

fn folded(nodes: &[V3], tet: [usize; 10], flat: f64) -> bool {
    let place = points(nodes, tet);
    !CORNERS
        .iter()
        .all(|at| elem_grads_at(&place, *at).is_ok_and(|(size, _)| size > THIN * flat))
}

fn curve(cut: &Cut, all: &[Surface], mesh: &mut Mesh, near: f64) {
    let mut bent: BTreeMap<usize, (V3, V3)> = BTreeMap::new();
    let held = |node: usize| cut.on.get(node).map_or(&[][..], Vec::as_slice);
    let mut on: BTreeMap<usize, ((usize, usize), Vec<usize>)> = BTreeMap::new();
    for face in &mesh.skin {
        let [a, b, c, ab, bc, ca] = *face;
        let own: Vec<usize> = held(a)
            .iter()
            .copied()
            .filter(|k| held(b).contains(k) && held(c).contains(k))
            .collect();
        for (middle, ends) in [(ab, (a, b)), (bc, (b, c)), (ca, (c, a))] {
            on.entry(middle).or_insert((ends, Vec::new())).1.extend(&own);
        }
    }
    for (middle, ((a, b), mut own)) in on {
        own.sort_unstable();
        own.dedup();
        if !own.iter().any(|k| all.get(*k).is_some_and(|surface| surface.plane().is_none())) {
            continue;
        }
        let (a, b) = (cut.at(a), cut.at(b));
        let flat = a.mix(b, 0.5);
        if let Some(place) = settle(all, &own, flat, near)
            && (place - flat).size() < FAR * (b - a).size()
        {
            if let Some(slot) = mesh.nodes.get_mut(middle) {
                *slot = place;
            }
            let _none = bent.insert(middle, (flat, place));
        }
    }
    for _ in 0..4 {
        let mut back = Vec::new();
        for tet in &mesh.tets {
            let [a, b, c, d, middles @ ..] = *tet;
            if !middles.iter().any(|node| bent.contains_key(node)) {
                continue;
            }
            if folded(&mesh.nodes, *tet, sixfold(cut.corners([a, b, c, d]))) {
                back.extend(middles);
            }
        }
        if back.is_empty() {
            break;
        }
        for middle in back {
            if let Some((flat, _)) = bent.remove(&middle)
                && let Some(slot) = mesh.nodes.get_mut(middle)
            {
                *slot = flat;
            }
        }
    }
}

pub(crate) fn mesh(body: &Body, scale: f64) -> Option<Mesh> {
    let area = body.bounds()?;
    let near = area.size().size() * 1e-8;
    let all = surfaces(&body.leaves);
    let cut = shaped(body, &all, lattice(&area, &all, scale), near);
    let mut nodes = cut.nodes.clone();
    let mut middles: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    let mut tets = Vec::with_capacity(cut.tets.len());
    let (mut volume, mut poorest) = (0.0, 1.0_f64);
    for tet in &cut.tets {
        volume += sixfold(cut.corners(*tet)) / 6.0;
        poorest = poorest.min(quality(cut.corners(*tet)));
        let own = EDGE_PAIRS.map(|(a, b)| {
            let pick = |at: usize| tet.get(at).copied().unwrap_or_default();
            let (a, b) = (pick(a), pick(b));
            *middles.entry((a.min(b), a.max(b))).or_insert_with(|| {
                nodes.push(cut.at(a).mix(cut.at(b), 0.5));
                nodes.len() - 1
            })
        });
        let ([a, b, c, d], [e, f, g, h, i, j]) = (*tet, own);
        tets.push([a, b, c, d, e, f, g, h, i, j]);
    }
    if tets.is_empty() {
        return None;
    }
    let mut out = Mesh {
        skin: skin(&tets),
        pieces: pieces(nodes.len(), &tets),
        nodes,
        tets,
        volume,
        poorest,
    };
    curve(&cut, &all, &mut out, near);
    Some(out)
}
