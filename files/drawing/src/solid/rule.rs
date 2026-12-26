use std::collections::HashMap;

use arc_cad::{Ink, P2};

use super::grid::{Grid, STEP};
use super::search::{Found, Lit, Solver};
use super::trace::{Run, Sheet, Sight, TIE};
use crate::write::{arrive, leave};

const SMOOTH: f64 = 0.04;
const TRIES: usize = 40_000;

type Cell = Option<usize>;
type Pair = (Cell, Cell);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Wish {
    Nothing,
    Visible,
    Hidden,
}

#[derive(Clone, Debug)]
struct Crease {
    flat: Vec<Pair>,
    rays: Vec<(f64, [Vec<Pair>; 2])>,
}

#[derive(Clone, Debug)]
enum Item {
    Pair(Pair),
    Crease(Crease),
}

#[derive(Debug)]
struct Rule {
    wish: Wish,
    items: Vec<Item>,
}

#[derive(Debug)]
pub(super) struct Book<'g> {
    grid: &'g Grid,
    slabs: usize,
    sheet: Sheet,
    rules: Vec<Rule>,
}

struct Ray {
    up: bool,
    angle: f64,
    faces: [Option<usize>; 2],
}

const fn wish(ink: Option<Ink>) -> Wish {
    match ink {
        Some(Ink::Outline) => Wish::Visible,
        Some(_) => Wish::Hidden,
        None => Wish::Nothing,
    }
}

impl<'g> Book<'g> {
    pub(super) fn new(grid: &'g Grid, sights: &[Sight], sheet: Sheet) -> Self {
        let mut out = Self {
            grid,
            slabs: grid.slabs(0),
            sheet,
            rules: Vec::new(),
        };
        for (index, sight) in sights.iter().enumerate() {
            if index == 0 || sight.axis == 0 {
                out.front(sight);
            } else {
                out.side(sight);
            }
        }
        out
    }

    const fn cell(&self, face: Option<usize>, slab: usize) -> Cell {
        match face {
            Some(face) => Some(face * self.slabs + slab),
            None => None,
        }
    }

    fn push(&mut self, sight: &Sight, wish: Wish, mut items: Vec<Item>) {
        if sight.front {
            items.reverse();
        }
        self.rules.push(Rule { wish, items });
    }

    fn front(&mut self, sight: &Sight) {
        for edge in &self.grid.edges {
            let [a, b] = edge.faces;
            if a == b || sight.foggy(edge.path.at(0.5)) {
                continue;
            }
            let items = (0..self.slabs)
                .map(|slab| Item::Pair((self.cell(a, slab), self.cell(b, slab))))
                .collect();
            self.push(sight, wish(edge.ink), items);
        }
    }

    fn rays(&self, run: Run, p: P2) -> Vec<Ray> {
        let bent = self.grid.edges.iter().any(|edge| {
            edge.run.is_none() && (edge.path.at(0.0).to(p) < TIE || edge.path.at(1.0).to(p) < TIE)
        });
        if !bent {
            return Vec::new();
        }
        let own = self.grid.edges.iter().filter(|edge| edge.run != Some(run));
        own.filter_map(|edge| {
            let way = if edge.path.at(0.0).to(p) < TIE {
                leave(&edge.path)
            } else if edge.path.at(1.0).to(p) < TIE {
                arrive(&edge.path)
            } else {
                return None;
            };
            let across = run.other();
            let angle = across.of(way).atan2(run.of(way));
            Some(Ray {
                up: across.of(edge.path.at(0.5)) > across.of(p),
                angle: angle.rem_euclid(std::f64::consts::PI),
                faces: edge.faces,
            })
        })
        .collect()
    }

    fn crease(&self, rays: &[Ray], slab: usize) -> Crease {
        let mut out = Crease {
            flat: Vec::new(),
            rays: Vec::new(),
        };
        for ray in rays {
            let [a, b] = ray.faces;
            let pair = (self.cell(a, slab), self.cell(b, slab));
            if ray.angle.sin().abs() < SMOOTH {
                out.flat.push(pair);
                continue;
            }
            let known = out
                .rays
                .iter_mut()
                .find(|(angle, _)| (angle - ray.angle).abs() < SMOOTH);
            let [below, above] = match known {
                Some((_, sides)) => sides,
                None => {
                    out.rays.push((ray.angle, [Vec::new(), Vec::new()]));
                    match out.rays.last_mut() {
                        Some((_, sides)) => sides,
                        None => continue,
                    }
                }
            };
            if ray.up {
                above.push(pair);
            } else {
                below.push(pair);
            }
        }
        out
    }

    fn side(&mut self, sight: &Sight) {
        let run = if sight.axis == 1 {
            Run::First
        } else {
            Run::Second
        };
        let across = run.other();
        let depths = self.grid.line(0).to_vec();
        let checks = self.grid.checks(across);
        for level in &checks {
            let stops = self.grid.stops(run, *level);
            let rays: Vec<Vec<Ray>> = stops
                .iter()
                .map(|stop| self.rays(run, run.spot(*stop, *level)))
                .collect();
            let sides: Vec<[Option<usize>; 2]> = stops
                .iter()
                .zip(stops.iter().skip(1))
                .map(|(a, b)| {
                    let middle = f64::midpoint(*a, *b);
                    [-STEP, STEP].map(|by| self.grid.face(run.spot(middle, level + by)))
                })
                .collect();
            for (slab, (from, to)) in depths.iter().zip(depths.iter().skip(1)).enumerate() {
                let x = f64::midpoint(*from, *to);
                if sight.foggy(P2::new(x, *level)) {
                    continue;
                }
                let mut items = Vec::new();
                for (index, rays) in rays.iter().enumerate() {
                    if !rays.is_empty() {
                        items.push(Item::Crease(self.crease(rays, slab)));
                    }
                    if let Some([a, b]) = sides.get(index) {
                        items.push(Item::Pair((self.cell(*a, slab), self.cell(*b, slab))));
                    }
                }
                let ink = sight.ink(Run::First, x, *level);
                self.push(sight, wish(ink), items);
            }
        }
        for (low, high) in checks.iter().zip(checks.iter().skip(1)) {
            let level = f64::midpoint(*low, *high);
            let stops = self.grid.stops(run, level);
            let faces: Vec<Option<usize>> = stops
                .iter()
                .zip(stops.iter().skip(1))
                .map(|(a, b)| self.grid.face(run.spot(f64::midpoint(*a, *b), level)))
                .collect();
            for (index, x) in depths.iter().enumerate() {
                if sight.foggy(P2::new(*x, level)) {
                    continue;
                }
                let items = faces.iter().map(|face| {
                    let before = index.checked_sub(1);
                    let before = before.and_then(|slab| self.cell(*face, slab));
                    let after = (index < self.slabs).then(|| self.cell(*face, index));
                    Item::Pair((before, after.flatten()))
                });
                let items = items.collect();
                let ink = sight.ink(Run::Second, level, *x);
                self.push(sight, wish(ink), items);
            }
        }
    }
}

#[derive(Debug)]
pub(super) struct Answers {
    solver: Solver,
    lits: Vec<Lit>,
    free: Vec<Lit>,
}

struct Desk {
    solver: Solver,
    void: Lit,
    lits: Vec<Lit>,
    gaps: HashMap<(Lit, Lit), Lit>,
}

fn root(up: &mut [usize], mut at: usize) -> usize {
    while let Some(next) = up.get(at).copied()
        && next != at
    {
        let far = up.get(next).copied().unwrap_or(next);
        if let Some(slot) = up.get_mut(at) {
            *slot = far;
        }
        at = next;
    }
    at
}

impl Desk {
    fn lit(&self, cell: Cell) -> Lit {
        cell.and_then(|cell| self.lits.get(cell).copied())
            .unwrap_or(self.void)
    }

    fn gap(&mut self, (a, b): Pair) -> Option<Lit> {
        let (a, b) = (self.lit(a), self.lit(b));
        if a == b {
            return None;
        }
        if a == self.void {
            return Some(b);
        }
        if b == self.void {
            return Some(a);
        }
        let key = (a.min(b), a.max(b));
        if let Some(known) = self.gaps.get(&key) {
            return Some(*known);
        }
        let made = self.solver.apart(a, b);
        self.gaps.insert(key, made);
        Some(made)
    }

    fn active(&mut self, pairs: &[Pair]) -> Option<Lit> {
        let mut own: Vec<Lit> = pairs.iter().filter_map(|pair| self.gap(*pair)).collect();
        own.sort_unstable();
        own.dedup();
        (!own.is_empty()).then(|| self.solver.any(&own))
    }

    fn differs(&mut self, item: &Item) -> Option<Lit> {
        match item {
            Item::Pair(pair) => self.gap(*pair),
            Item::Crease(crease) => {
                let mut own: Vec<Lit> = crease
                    .flat
                    .iter()
                    .filter_map(|pair| self.gap(*pair))
                    .collect();
                for (_, [below, above]) in &crease.rays {
                    let (one, two) = (self.active(below), self.active(above));
                    match (one, two) {
                        (Some(a), Some(b)) if a != b => own.push(self.solver.apart(a, b)),
                        (Some(a), None) | (None, Some(a)) => own.push(a),
                        _ => {}
                    }
                }
                own.sort_unstable();
                own.dedup();
                (!own.is_empty()).then(|| self.solver.any(&own))
            }
        }
    }

    fn write(&mut self, rule: &Rule, sheet: Sheet) {
        let gaps: Vec<Option<Lit>> = rule.items.iter().map(|item| self.differs(item)).collect();
        if rule.wish == Wish::Nothing && sheet == Sheet::Full {
            for gap in gaps.iter().flatten() {
                self.solver.rule(&[gap.not()]);
            }
            return;
        }
        if rule.wish == Wish::Hidden {
            let all: Vec<Lit> = gaps.iter().flatten().copied().collect();
            self.solver.rule(&all);
        }
        let mut open: Option<Lit> = None;
        let mut shown = Vec::new();
        for (item, gap) in rule.items.iter().zip(&gaps) {
            if let Some(gap) = gap {
                if rule.wish == Wish::Visible {
                    shown.push(open.map_or(*gap, |open| self.solver.both(open, *gap)));
                } else {
                    let mut own = vec![gap.not()];
                    own.extend(open.map(Lit::not));
                    self.solver.rule(&own);
                }
            }
            if let Item::Pair((a, b)) = item {
                for lit in [self.lit(*a), self.lit(*b)] {
                    if lit != self.void {
                        let empty = lit.not();
                        open = Some(match open {
                            Some(open) if open != empty => self.solver.both(open, empty),
                            _ => empty,
                        });
                    }
                }
            }
        }
        if rule.wish == Wish::Visible {
            self.solver.rule(&shown);
        }
    }
}

impl Book<'_> {
    pub(super) fn answers(&self) -> Answers {
        let count = self.grid.faces.len() * self.slabs;
        let mut up: Vec<usize> = (0..=count).collect();
        for rule in &self.rules {
            if rule.wish != Wish::Nothing || self.sheet == Sheet::Bare {
                continue;
            }
            for item in &rule.items {
                let Item::Pair((a, b)) = item else { continue };
                let (a, b) = (
                    root(&mut up, a.unwrap_or(count)),
                    root(&mut up, b.unwrap_or(count)),
                );
                if a != b
                    && let Some(slot) = up.get_mut(a.min(b))
                {
                    *slot = a.max(b);
                }
            }
        }
        let mut solver = Solver::new();
        let void = solver.var();
        solver.rule(&[void.not()]);
        let mut known: HashMap<usize, Lit> = HashMap::new();
        known.insert(root(&mut up, count), void);
        let mut lits = Vec::with_capacity(count);
        let mut free = Vec::new();
        for cell in 0..count {
            let top = root(&mut up, cell);
            let lit = *known.entry(top).or_insert_with(|| {
                let lit = solver.leaning();
                free.push(lit);
                lit
            });
            lits.push(lit);
        }
        let mut desk = Desk {
            solver,
            void,
            lits,
            gaps: HashMap::new(),
        };
        for rule in &self.rules {
            desk.write(rule, self.sheet);
        }
        Answers {
            solver: desk.solver,
            lits: desk.lits,
            free,
        }
    }
}

impl Answers {
    pub(super) fn next(&mut self) -> Result<Vec<bool>, Found> {
        let found = self.solver.run(TRIES);
        if found != Found::Yes {
            return Err(found);
        }
        let held = |lit: &Lit| self.solver.value(*lit) == Some(true);
        let out = self.lits.iter().map(held).collect();
        let other: Vec<Lit> = self
            .free
            .iter()
            .map(|lit| if held(lit) { lit.not() } else { *lit })
            .collect();
        self.solver.rule(&other);
        Ok(out)
    }
}

pub(super) fn beside(grid: &Grid) -> Vec<(usize, usize)> {
    grid.edges
        .iter()
        .filter_map(|edge| {
            let [a, b] = edge.faces;
            a.zip(b).filter(|(a, b)| a != b)
        })
        .collect()
}
