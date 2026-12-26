use std::collections::HashMap;

use arc_cad::{Ink, P2, Path2};

use super::trace::{Run, Sight, TIE, crossing, plane};
use crate::ring::piece;

pub(super) const STEP: f64 = 1e-4;
const MOST: usize = 60_000;

#[derive(Clone, Debug)]
pub(super) struct Face {
    pub(super) cell: (usize, usize),
    pub(super) size: f64,
    pub(super) spot: P2,
}

#[derive(Clone, Debug)]
pub(super) struct Edge {
    pub(super) path: Path2,
    pub(super) ink: Option<Ink>,
    pub(super) run: Option<Run>,
    pub(super) faces: [Option<usize>; 2],
}

type Cell = (usize, usize);
type Key = (usize, usize, Vec<bool>);
type Chord = (usize, f64, f64);

#[derive(Debug)]
pub(super) struct Grid {
    pub(super) levels: [Vec<f64>; 3],
    pub(super) faces: Vec<Face>,
    pub(super) edges: Vec<Edge>,
    bends: Vec<Path2>,
    chords: HashMap<Cell, Vec<Chord>>,
    index: HashMap<Key, usize>,
}

fn merged(mut all: Vec<f64>, size: f64) -> Vec<f64> {
    all.extend([0.0, size]);
    all.retain(|v| *v > -TIE && *v < size + TIE);
    all.sort_by(f64::total_cmp);
    let mut out: Vec<f64> = Vec::new();
    for value in all {
        match out.last() {
            Some(last) if value - last < TIE => {}
            _ => out.push(value),
        }
    }
    if let Some(first) = out.first_mut() {
        *first = 0.0;
    }
    if let Some(last) = out.last_mut() {
        *last = size;
    }
    out
}

pub(super) fn slot(levels: &[f64], value: f64) -> Option<usize> {
    let above = levels.partition_point(|level| *level <= value);
    (above > 0 && above < levels.len()).then(|| above - 1)
}

pub(super) fn tidy(mut all: Vec<f64>) -> Vec<f64> {
    all.sort_by(f64::total_cmp);
    all.dedup_by(|a, b| (*a - *b).abs() < TIE / 2.0);
    all
}

fn left(path: &Path2, p: P2) -> bool {
    match path {
        Path2::Arc { center, radius, .. } => center.to(p) < *radius,
        other => {
            let (a, b) = (other.at(0.0), other.at(1.0));
            (b.x - a.x).mul_add(p.y - a.y, -((b.y - a.y) * (p.x - a.x))) > 0.0
        }
    }
}

pub(super) fn aside(path: &Path2, t: f64) -> [P2; 2] {
    let p = path.at(t);
    let way = path
        .at((t - 1e-4).max(0.0))
        .way(path.at((t + 1e-4).min(1.0)));
    let side = way.left();
    [p.along(side, STEP), p.along(side, -STEP)]
}

impl Grid {
    pub(super) fn new(sights: &[Sight], size: [f64; 3]) -> Option<Self> {
        let main = sights.first()?;
        let mut marks: [Vec<f64>; 3] = [Vec::new(), Vec::new(), Vec::new()];
        for sight in sights {
            let (a, b) = plane(sight.axis);
            for (axis, run) in [(a, Run::First), (b, Run::Second)] {
                marks.get_mut(axis)?.extend(sight.marks(run));
            }
        }
        let [x, y, z] = marks;
        let [wide, deep, high] = size;
        let levels = [merged(x, wide), merged(y, deep), merged(z, high)];
        let mut grid = Self {
            levels,
            faces: Vec::new(),
            edges: Vec::new(),
            bends: main.bends.iter().map(|(_, path)| path.clone()).collect(),
            chords: HashMap::new(),
            index: HashMap::new(),
        };
        grid.chop()?;
        grid.fill();
        (grid.faces.len() * grid.slabs(0) < MOST).then_some(())?;
        grid.link(main);
        Some(grid)
    }

    pub(super) fn line(&self, axis: usize) -> &[f64] {
        self.levels.get(axis).map_or(&[], Vec::as_slice)
    }

    pub(super) fn slabs(&self, axis: usize) -> usize {
        self.line(axis).len().saturating_sub(1)
    }

    pub(super) fn gap(&self, axis: usize, slab: usize) -> f64 {
        let levels = self.line(axis);
        let at = |index: usize| levels.get(index).copied().unwrap_or(0.0);
        at(slab + 1) - at(slab)
    }

    fn cuts(&self, path: &Path2) -> Vec<f64> {
        let mut out = vec![0.0, 1.0];
        for (axis, run) in [(1, Run::First), (2, Run::Second)] {
            out.extend(
                self.line(axis)
                    .iter()
                    .filter_map(|level| crossing(path, run, *level)),
            );
        }
        let near = TIE / 2.0 / path.length().max(TIE);
        out.sort_by(f64::total_cmp);
        out.dedup_by(|a, b| (*a - *b).abs() < near);
        out
    }

    fn chop(&mut self) -> Option<()> {
        for (index, path) in self.bends.clone().iter().enumerate() {
            let cuts = self.cuts(path);
            for (from, to) in cuts.iter().zip(cuts.iter().skip(1)) {
                let middle = path.at(f64::midpoint(*from, *to));
                let cell = (slot(self.line(1), middle.x)?, slot(self.line(2), middle.y)?);
                let row = self.chords.entry(cell).or_default();
                let own = piece(path, *from, *to);
                for (other, a, b) in row.iter() {
                    let known = self.bends.get(*other)?;
                    let known = piece(known, *a, *b);
                    let side = |p: P2| left(&known, p);
                    let off = |t: f64| crate::ring::far(&known, own.at(t)) > TIE;
                    if off(0.02) && off(0.98) && side(own.at(0.02)) != side(own.at(0.98)) {
                        return None;
                    }
                    if !off(0.5) {
                        return None;
                    }
                }
                row.push((index, *from, *to));
            }
        }
        Some(())
    }

    fn key(&self, p: P2) -> Option<Key> {
        let (j, k) = (slot(self.line(1), p.x)?, slot(self.line(2), p.y)?);
        let signs = self.chords.get(&(j, k)).map_or_else(Vec::new, |row| {
            row.iter()
                .filter_map(|(index, ..)| Some(left(self.bends.get(*index)?, p)))
                .collect()
        });
        Some((j, k, signs))
    }

    pub(super) fn face(&self, p: P2) -> Option<usize> {
        self.index.get(&self.key(p)?).copied()
    }

    fn fill(&mut self) {
        for j in 0..self.slabs(1) {
            for k in 0..self.slabs(2) {
                let area = self.gap(1, j) * self.gap(2, k);
                let at = |axis: usize, slab: usize| {
                    let own = self.line(axis).get(slab).copied().unwrap_or(0.0);
                    self.gap(axis, slab).mul_add(0.5, own)
                };
                let middle = P2::new(at(1, j), at(2, k));
                let spots: Vec<P2> = match self.chords.get(&(j, k)) {
                    None => vec![middle],
                    Some(row) => row
                        .iter()
                        .filter_map(|(index, from, to)| {
                            let path = self.bends.get(*index)?;
                            Some(aside(path, f64::midpoint(*from, *to)))
                        })
                        .flatten()
                        .collect(),
                };
                let mut keys: Vec<(Key, P2)> = spots
                    .into_iter()
                    .filter_map(|p| Some((self.key(p)?, p)))
                    .collect();
                keys.sort_by(|a, b| a.0.cmp(&b.0));
                keys.dedup_by(|a, b| a.0 == b.0);
                let many = u32::try_from(keys.len()).unwrap_or(1);
                for (key, spot) in keys {
                    self.index.insert(key, self.faces.len());
                    self.faces.push(Face {
                        cell: (j, k),
                        size: area / f64::from(many.max(1)),
                        spot,
                    });
                }
            }
        }
    }

    pub(super) fn stops(&self, run: Run, level: f64) -> Vec<f64> {
        let axis = if run == Run::First { 1 } else { 2 };
        let mut out = self.line(axis).to_vec();
        for path in &self.bends {
            if let Some(t) = crossing(path, run.other(), level) {
                out.push(run.of(path.at(t)));
            }
        }
        tidy(out)
    }

    pub(super) fn checks(&self, run: Run) -> Vec<f64> {
        let axis = if run == Run::First { 1 } else { 2 };
        let mut out = self.line(axis).to_vec();
        for path in &self.bends {
            out.extend(self.cuts(path).iter().map(|t| run.of(path.at(*t))));
        }
        let levels = self.line(axis);
        let mut out = tidy(out);
        out.retain(|value| levels.iter().all(|level| (level - value).abs() > TIE));
        out.extend(levels);
        out.sort_by(f64::total_cmp);
        out
    }

    fn link(&mut self, main: &Sight) {
        let mut edges = Vec::new();
        for (axis, run) in [(1, Run::Second), (2, Run::First)] {
            for level in self.line(axis) {
                let stops = self.stops(run, *level);
                for (from, to) in stops.iter().zip(stops.iter().skip(1)) {
                    let path = Path2::Line(run.spot(*from, *level), run.spot(*to, *level));
                    let middle = f64::midpoint(*from, *to);
                    edges.push(Edge {
                        ink: main.ink(run, middle, *level),
                        run: Some(run),
                        faces: aside(&path, 0.5).map(|p| self.face(p)),
                        path,
                    });
                }
            }
        }
        for (ink, path) in &main.bends {
            let cuts = self.cuts(path);
            for (from, to) in cuts.iter().zip(cuts.iter().skip(1)) {
                let middle = f64::midpoint(*from, *to);
                edges.push(Edge {
                    path: piece(path, *from, *to),
                    ink: Some(*ink),
                    run: None,
                    faces: aside(path, middle).map(|p| self.face(p)),
                });
            }
        }
        self.edges = edges;
    }
}
