use std::collections::BTreeMap;

use arc_kernel::solid::{Body, V3};

use super::grid::Lattice;
use super::surface::{Surface, settle};

const SNAP: f64 = 0.3;
const WORST_SNAP: f64 = 0.12;
const PASSES: usize = 6;
const POOR: f64 = 0.35;

pub(crate) struct Cut {
    pub nodes: Vec<V3>,
    pub on: Vec<Vec<usize>>,
    pub tets: Vec<[usize; 4]>,
}

pub(crate) fn sixfold(points: [V3; 4]) -> f64 {
    let [a, b, c, d] = points;
    (b - a).cross(c - a).dot(d - a)
}

pub(crate) fn quality(points: [V3; 4]) -> f64 {
    let [a, b, c, d] = points;
    let edges = [b - a, c - a, d - a, c - b, d - b, d - c];
    let sum: f64 = edges.iter().map(|edge| edge.dot(*edge)).sum();
    let mean = (sum / 6.0).sqrt();
    if mean > 0.0 {
        sixfold(points) * std::f64::consts::SQRT_2 / (mean * mean * mean)
    } else {
        0.0
    }
}

const EDGES: [(usize, usize); 6] = [(0, 1), (0, 2), (0, 3), (1, 2), (1, 3), (2, 3)];

fn edges(tet: [usize; 4]) -> [(usize, usize); 6] {
    EDGES.map(|(a, b)| {
        let pick = |at: usize| tet.get(at).copied().unwrap_or_default();
        let (a, b) = (pick(a), pick(b));
        (a.min(b), a.max(b))
    })
}

impl Cut {
    pub(crate) fn at(&self, node: usize) -> V3 {
        self.nodes.get(node).copied().unwrap_or_default()
    }

    pub(crate) fn corners(&self, tet: [usize; 4]) -> [V3; 4] {
        tet.map(|node| self.at(node))
    }

    fn held(&self, node: usize) -> &[usize] {
        self.on.get(node).map_or(&[], Vec::as_slice)
    }

    fn around(&self) -> Vec<Vec<usize>> {
        let mut out = vec![Vec::new(); self.nodes.len()];
        for (index, tet) in self.tets.iter().enumerate() {
            for node in tet {
                if let Some(list) = out.get_mut(*node) {
                    list.push(index);
                }
            }
        }
        out
    }

    fn poorest(&self, around: &[usize], node: usize, place: V3) -> f64 {
        let tets = around.iter().filter_map(|index| self.tets.get(*index));
        tets.map(|tet| {
            quality(tet.map(|each| if each == node { place } else { self.at(each) }))
        })
        .fold(f64::INFINITY, f64::min)
    }

    fn put(&mut self, node: usize, place: V3) {
        if let Some(slot) = self.nodes.get_mut(node) {
            *slot = place;
        }
    }

    fn snap(&mut self, all: &[Surface], index: usize, far: &mut [f64], near: f64) {
        let Some(surface) = all.get(index) else { return };
        let mut wanted: BTreeMap<usize, f64> = BTreeMap::new();
        for (a, b) in self.crossed(surface, far) {
            let (fa, fb) = (get(far, a), get(far, b));
            let t = fa / (fa - fb);
            for (node, t) in [(a, t), (b, 1.0 - t)] {
                if t < SNAP {
                    let least = wanted.entry(node).or_insert(t);
                    *least = least.min(t);
                }
            }
        }
        if wanted.is_empty() {
            return;
        }
        let around = self.around();
        let mut order: Vec<(usize, f64)> = wanted.into_iter().collect();
        order.sort_by(|a, b| a.1.total_cmp(&b.1));
        for (node, _) in order {
            let mut on = self.held(node).to_vec();
            on.push(index);
            let from = self.at(node);
            let Some(place) = settle(all, &on, from, near) else { continue };
            let own = around.get(node).map_or(&[][..], Vec::as_slice);
            let floor = WORST_SNAP.min(self.poorest(own, node, from) * 0.5);
            if self.poorest(own, node, place) > floor {
                self.put(node, place);
                if let Some(slot) = far.get_mut(node) {
                    *slot = 0.0;
                }
                if let Some(slot) = self.on.get_mut(node) {
                    *slot = on;
                }
            }
        }
    }

    fn crossed(&self, surface: &Surface, far: &[f64]) -> Vec<(usize, usize)> {
        let mut out: Vec<(usize, usize)> = Vec::new();
        for tet in &self.tets {
            for (a, b) in edges(*tet) {
                let (fa, fb) = (get(far, a), get(far, b));
                if fa * fb < 0.0 {
                    let (pa, pb) = (self.at(a), self.at(b));
                    let p = pa.mix(pb, fa / (fa - fb));
                    if surface.bounds.holds(p, (pb - pa).size()) {
                        out.push((a, b));
                    }
                }
            }
        }
        out.sort_unstable();
        out.dedup();
        out
    }

    fn part(&mut self, all: &[Surface], index: usize, far: &[f64], near: f64) {
        let Some(surface) = all.get(index) else { return };
        let mut made: BTreeMap<(usize, usize), usize> = BTreeMap::new();
        for (a, b) in self.crossed(surface, far) {
            let (fa, fb) = (get(far, a), get(far, b));
            let mut on: Vec<usize> = self.held(a).to_vec();
            on.retain(|known| self.held(b).contains(known));
            on.push(index);
            let from = self.at(a).mix(self.at(b), fa / (fa - fb));
            let place = settle(all, &on, from, near).unwrap_or(from);
            let _none = made.insert((a, b), self.nodes.len());
            self.nodes.push(place);
            self.on.push(on);
        }
        if made.is_empty() {
            return;
        }
        let mut out = Vec::with_capacity(self.tets.len());
        for tet in std::mem::take(&mut self.tets) {
            split(tet, &made, &mut out);
        }
        self.tets = out;
    }

    fn keep(&mut self, body: &Body) {
        let kept: Vec<[usize; 4]> = self
            .tets
            .iter()
            .copied()
            .filter(|tet| {
                let [a, b, c, d] = self.corners(*tet);
                body.contains((a + b + c + d) * 0.25)
            })
            .collect();
        let mut names: Vec<Option<usize>> = vec![None; self.nodes.len()];
        let (mut nodes, mut on) = (Vec::new(), Vec::new());
        self.tets = kept
            .into_iter()
            .map(|tet| {
                tet.map(|node| {
                    let known = names.get(node).copied().flatten();
                    known.unwrap_or_else(|| {
                        let next = nodes.len();
                        nodes.push(self.at(node));
                        on.push(self.held(node).to_vec());
                        if let Some(slot) = names.get_mut(node) {
                            *slot = Some(next);
                        }
                        next
                    })
                })
            })
            .collect();
        self.nodes = nodes;
        self.on = on;
    }

    fn smooth(&mut self, all: &[Surface], near: f64) {
        let around = self.around();
        for _ in 0..PASSES {
            for (node, own) in around.iter().enumerate() {
                let from = self.at(node);
                let now = self.poorest(own, node, from);
                if now > POOR || own.is_empty() {
                    continue;
                }
                let on = self.held(node).to_vec();
                let mut others: Vec<usize> = own
                    .iter()
                    .filter_map(|index| self.tets.get(*index))
                    .flatten()
                    .copied()
                    .filter(|other| *other != node && on.iter().all(|k| self.held(*other).contains(k)))
                    .collect();
                others.sort_unstable();
                others.dedup();
                let sum = others.iter().fold(V3::default(), |sum, other| sum + self.at(*other));
                let Ok(count) = u32::try_from(others.len()) else { continue };
                if count == 0 {
                    continue;
                }
                let middle = sum * (1.0 / f64::from(count));
                for reach in [0.6, 0.25] {
                    let Some(place) = settle(all, &on, from.mix(middle, reach), near) else {
                        continue;
                    };
                    if self.poorest(own, node, place) > now {
                        self.put(node, place);
                        break;
                    }
                }
            }
        }
    }
}

fn get(far: &[f64], node: usize) -> f64 {
    far.get(node).copied().unwrap_or_default()
}

fn split(tet: [usize; 4], made: &BTreeMap<(usize, usize), usize>, out: &mut Vec<[usize; 4]>) {
    let found = edges(tet)
        .into_iter()
        .filter_map(|edge| Some((*made.get(&edge)?, edge)))
        .min();
    match found {
        None => out.push(tet),
        Some((middle, (a, b))) => {
            for gone in [a, b] {
                let half = tet.map(|node| if node == gone { middle } else { node });
                split(half, made, out);
            }
        }
    }
}

pub(crate) fn shaped(body: &Body, all: &[Surface], lattice: Lattice, near: f64) -> Cut {
    let on = lattice
        .nodes
        .iter()
        .map(|p| {
            let touches = |surface: &Surface| {
                surface.plane().is_some()
                    && surface.bounds.holds(*p, near)
                    && surface.read(*p).0.abs() < near
            };
            (0..all.len()).filter(|index| all.get(*index).is_some_and(touches)).collect()
        })
        .collect();
    let mut cut = Cut { nodes: lattice.nodes, on, tets: lattice.tets };
    for (index, surface) in all.iter().enumerate() {
        let mut far: Vec<f64> = Vec::with_capacity(cut.nodes.len());
        for (p, on) in cut.nodes.iter().zip(&mut cut.on) {
            let value = surface.read(*p).0;
            let hit = value.abs() < near;
            if hit && surface.bounds.holds(*p, near) && !on.contains(&index) {
                on.push(index);
            }
            far.push(if hit { 0.0 } else { value });
        }
        cut.snap(all, index, &mut far, near);
        cut.part(all, index, &far, near);
    }
    cut.keep(body);
    cut.smooth(all, near);
    cut
}
