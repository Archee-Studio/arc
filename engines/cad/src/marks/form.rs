use std::f64::consts::{FRAC_PI_2, PI, TAU};

use crate::flat::{Box2, Ink, P2, Path2, Stroke, bounds, bows};

pub(super) const CLOSE: f64 = 0.02;
const BENT: f64 = 1.75;
const HALF: f64 = 2.8;
const TINY: f64 = 0.05;
const FINE: usize = 24;
const SMOOTH: f64 = 0.35;

#[derive(Clone, Debug)]
pub(crate) struct Round {
    pub(crate) at: P2,
    pub(crate) r: f64,
    pub(crate) arcs: Vec<(f64, f64)>,
    pub(crate) hollow: bool,
    pub(crate) bend: bool,
}

impl Round {
    pub(crate) fn swept(&self) -> f64 {
        self.arcs.iter().map(|arc| arc.1).sum()
    }

    pub(crate) fn longest(&self) -> f64 {
        self.arcs.iter().map(|arc| arc.1).fold(0.0, f64::max)
    }

    pub(crate) fn full(&self) -> bool {
        self.swept() > TAU - 1e-3
    }

    pub(crate) fn wide(&self) -> bool {
        self.swept() > PI + 0.02
    }

    fn short(&self) -> bool {
        self.longest() <= if self.hollow { HALF } else { BENT }
    }

    pub(crate) fn holds(&self, turn: f64, slack: f64) -> bool {
        self.arcs.iter().any(|(from, sweep)| {
            let past = (turn - from + slack).rem_euclid(TAU);
            past <= sweep + 2.0 * slack
        })
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Edge {
    pub(crate) a: P2,
    pub(crate) b: P2,
    pub(crate) normal: P2,
    pub(crate) soft: bool,
}

impl Edge {
    fn new(a: P2, b: P2) -> Self {
        let way = a.way(b);
        let way = if way.x < -1e-9 || (way.x.abs() <= 1e-9 && way.y < 0.0) {
            P2::new(-way.x, -way.y)
        } else {
            way
        };
        Self {
            a,
            b,
            normal: way.left(),
            soft: false,
        }
    }

    pub(crate) fn middle(&self) -> P2 {
        self.a.mix(self.b, 0.5)
    }

    pub(crate) fn off(&self, p: P2) -> f64 {
        P2::new(p.x - self.a.x, p.y - self.a.y).dot(self.normal)
    }

    pub(crate) fn upright(&self) -> bool {
        self.normal.y.abs() < 1e-5
    }

    pub(crate) fn level(&self) -> bool {
        self.normal.x.abs() < 1e-5
    }

    pub(crate) fn slanted(&self) -> bool {
        !self.upright() && !self.level()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Part {
    Edge(usize),
    Round(usize),
}

#[derive(Clone, Debug)]
pub(crate) struct Bit {
    pub(crate) part: Part,
    pub(crate) net: usize,
    pub(crate) ends: Option<(P2, P2)>,
    pub(crate) middle: P2,
}

#[derive(Clone, Debug)]
pub(crate) struct Corner {
    pub(crate) at: P2,
    pub(crate) parts: (Part, Part),
    pub(crate) net: usize,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Form {
    pub(crate) rounds: Vec<Round>,
    pub(crate) edges: Vec<Edge>,
    pub(crate) bits: Vec<Bit>,
    pub(crate) corners: Vec<Corner>,
    pub(crate) nets: usize,
    pub(crate) area: Option<Box2>,
}

fn simple(stroke: &Stroke) -> Vec<Path2> {
    match &stroke.path {
        Path2::Bend(points) => bows(points).collect(),
        Path2::Poly(points) => points
            .windows(2)
            .filter_map(|pair| match *pair {
                [a, b] => Some(Path2::Line(a, b)),
                _ => None,
            })
            .collect(),
        other => vec![other.clone()],
    }
}

fn ends(path: &Path2) -> Option<(P2, P2)> {
    (!path.closed()).then(|| (path.at(0.0), path.at(1.0)))
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::as_conversions,
    reason = "endpoint coordinates are clamped to a finite cell grid"
)]
fn grid_cell(p: P2) -> (i64, i64) {
    let inv = 1.0 / (CLOSE * 2.5);
    (
        (p.x * inv).clamp(-1e9, 1e9).floor() as i64,
        (p.y * inv).clamp(-1e9, 1e9).floor() as i64,
    )
}

fn uf_find(parent: &mut [usize], mut x: usize) -> usize {
    while let Some(&p) = parent.get(x) {
        if p == x {
            break;
        }
        let grand = parent.get(p).copied().unwrap_or(p);
        if let Some(slot) = parent.get_mut(x) {
            *slot = grand;
        }
        x = grand;
    }
    x
}

fn uf_union(parent: &mut [usize], a: usize, b: usize) {
    let ra = uf_find(parent, a);
    let rb = uf_find(parent, b);
    if ra == rb {
        return;
    }
    let (keep, drop) = if ra < rb { (ra, rb) } else { (rb, ra) };
    if let Some(slot) = parent.get_mut(drop) {
        *slot = keep;
    }
}

fn joined(paths: &[Path2]) -> Vec<usize> {
    let mut parent: Vec<usize> = (0..paths.len()).collect();
    let mut grid: std::collections::HashMap<(i64, i64), Vec<(usize, P2)>> =
        std::collections::HashMap::with_capacity(paths.len() * 2);
    for (idx, path) in paths.iter().enumerate() {
        let Some((a, b)) = ends(path) else {
            continue;
        };
        for p in [a, b] {
            let (cx, cy) = grid_cell(p);
            for dx in -1..=1 {
                for dy in -1..=1 {
                    if let Some(bucket) = grid.get(&(cx + dx, cy + dy)) {
                        for &(other, q) in bucket {
                            if p.to(q) <= CLOSE {
                                uf_union(&mut parent, idx, other);
                            }
                        }
                    }
                }
            }
            grid.entry((cx, cy)).or_default().push((idx, p));
        }
    }
    for i in 0..parent.len() {
        let root = uf_find(&mut parent, i);
        if let Some(slot) = parent.get_mut(i) {
            *slot = root;
        }
    }
    parent
}

fn fine(paths: &[Path2], own: &[usize]) -> bool {
    let lines: Vec<(P2, P2)> = own
        .iter()
        .filter_map(|index| match paths.get(*index)? {
            Path2::Line(a, b) => Some((*a, *b)),
            _ => None,
        })
        .collect();
    if lines.len() < FINE || lines.len() * 10 < own.len() * 9 {
        return false;
    }
    type EndGrid = std::collections::HashMap<(i64, i64), Vec<(usize, P2, P2)>>;
    let mut grid: EndGrid = std::collections::HashMap::with_capacity(lines.len() * 2);
    for (idx, &(c, d)) in lines.iter().enumerate() {
        grid.entry(grid_cell(c)).or_default().push((idx, c, d));
        grid.entry(grid_cell(d)).or_default().push((idx, d, c));
    }
    let mut smooth = 0;
    for (idx, &(a, b)) in lines.iter().enumerate() {
        let (cx, cy) = grid_cell(b);
        let mut next = None;
        'scan: for dx in -1..=1 {
            for dy in -1..=1 {
                if let Some(bucket) = grid.get(&(cx + dx, cy + dy)) {
                    for &(other, p0, p1) in bucket {
                        if other != idx && b.to(p0) < CLOSE {
                            next = Some(a.way(b).dot(p0.way(p1)));
                            break 'scan;
                        }
                    }
                }
            }
        }
        if next.is_none_or(|bent| bent > SMOOTH.cos()) {
            smooth += 1;
        }
    }
    smooth * 10 > lines.len() * 9
}

pub(crate) fn filled(strokes: &[Stroke]) -> impl Fn(P2) -> bool {
    let mut edges: Vec<(f64, f64, f64, f64, f64, f64)> = Vec::new();
    let mut y_min = f64::INFINITY;
    let mut y_max = f64::NEG_INFINITY;
    for stroke in strokes.iter().filter(|stroke| stroke.ink == Ink::Outline) {
        for path in simple(stroke) {
            let steps = if matches!(path, Path2::Line(..)) {
                1
            } else {
                48
            };
            let at = |step: u32| path.at(f64::from(step) / f64::from(steps));
            for step in 0..steps {
                let a = at(step);
                let b = at(step + 1);
                let dy = b.y - a.y;
                if dy.abs() < 1e-12 {
                    continue;
                }
                let (y_lo, y_hi) = if a.y < b.y { (a.y, b.y) } else { (b.y, a.y) };
                y_min = y_min.min(y_lo);
                y_max = y_max.max(y_hi);
                edges.push((y_lo, y_hi, a.x.max(b.x), a.x, a.y, (b.x - a.x) / dy));
            }
        }
    }
    const BANDS: usize = 64;
    let mut bands: Vec<Vec<usize>> = vec![Vec::new(); BANDS];
    let inv_span = if y_max > y_min && y_min.is_finite() && y_max.is_finite() {
        f64::from(u32::try_from(BANDS).unwrap_or(64)) / (y_max - y_min)
    } else {
        0.0
    };
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::as_conversions,
        reason = "clamped band index fits in 0..BANDS"
    )]
    let band_of = move |y: f64| -> usize {
        if inv_span <= 0.0 {
            0
        } else {
            (((y - y_min) * inv_span).floor().max(0.0) as usize).min(BANDS - 1)
        }
    };
    for (idx, &(y_lo, y_hi, ..)) in edges.iter().enumerate() {
        for b in band_of(y_lo)..=band_of(y_hi) {
            if let Some(list) = bands.get_mut(b) {
                list.push(idx);
            }
        }
    }
    move |p| {
        if p.y < y_min || p.y >= y_max {
            return false;
        }
        let mut count = 0_usize;
        if let Some(list) = bands.get(band_of(p.y)) {
            for &idx in list {
                if let Some(&(y_lo, y_hi, x_hi, ax, ay, slope)) = edges.get(idx)
                    && p.y >= y_lo
                    && p.y < y_hi
                    && x_hi > p.x
                    && (p.y - ay).mul_add(slope, ax) > p.x
                {
                    count += 1;
                }
            }
        }
        count % 2 == 1
    }
}

impl Form {
    pub(crate) fn read(strokes: &[Stroke]) -> Self {
        let paths: Vec<Path2> = strokes
            .iter()
            .filter(|stroke| stroke.ink == Ink::Outline)
            .flat_map(simple)
            .filter(|path| path.length() > TINY)
            .collect();
        let nets = joined(&paths);
        let mut form = Self {
            area: bounds(strokes),
            ..Self::default()
        };
        let mut groups: std::collections::HashMap<usize, Vec<usize>> =
            std::collections::HashMap::new();
        for (index, &name) in nets.iter().enumerate() {
            groups.entry(name).or_default().push(index);
        }
        let mut names: Vec<usize> = groups.keys().copied().collect();
        names.sort_unstable();
        for name in names {
            if let Some(own) = groups.get(&name) {
                form.net(&paths, own);
            }
        }
        form.meet();
        if !form.rounds.is_empty() {
            let solid = filled(strokes);
            for round in &mut form.rounds {
                let widest = round.arcs.iter().copied();
                let widest = widest.reduce(|a, b| if b.1 > a.1 { b } else { a });
                round.hollow = widest.is_some_and(|(from, sweep)| {
                    let inside = (0.05 * round.r).min(0.2);
                    !solid(round.at.polar(round.r - inside, sweep.mul_add(0.5, from)))
                });
            }
            let bends: Vec<bool> = (0..form.rounds.len()).map(|at| form.bend(at)).collect();
            for (round, bend) in form.rounds.iter_mut().zip(bends) {
                round.bend = bend;
            }
        }
        form
    }

    fn net(&mut self, paths: &[Path2], own: &[usize]) {
        let net = self.nets;
        self.nets += 1;
        let is_fine = fine(paths, own);
        let free = |path: &Path2| is_fine || matches!(path, Path2::Ellipse { .. });
        let loose: Vec<Path2> = own
            .iter()
            .filter_map(|index| paths.get(*index))
            .filter(|path| free(path))
            .cloned()
            .collect();
        if !loose.is_empty() {
            self.loose(&loose, net);
        }
        if is_fine {
            return;
        }
        for path in own
            .iter()
            .filter_map(|index| paths.get(*index))
            .filter(|path| !matches!(path, Path2::Ellipse { .. }))
        {
            let part = match path {
                Path2::Line(a, b) => {
                    self.edges.push(Edge::new(*a, *b));
                    Part::Edge(self.edges.len() - 1)
                }
                Path2::Arc {
                    center,
                    radius,
                    from,
                    sweep,
                } => {
                    let from = if *sweep < 0.0 { from + sweep } else { *from };
                    self.round(*center, *radius, (from.rem_euclid(TAU), sweep.abs()))
                }
                _ => continue,
            };
            self.bits.push(Bit {
                part,
                net,
                ends: ends(path),
                middle: path.at(0.5),
            });
        }
    }

    fn round(&mut self, at: P2, r: f64, arc: (f64, f64)) -> Part {
        let same = |known: &Round| known.at.to(at) < CLOSE && (known.r - r).abs() < CLOSE;
        if let Some(index) = self.rounds.iter().position(same) {
            if let Some(known) = self.rounds.get_mut(index) {
                known.arcs.push(arc);
            }
            return Part::Round(index);
        }
        self.rounds.push(Round {
            at,
            r,
            arcs: vec![arc],
            hollow: false,
            bend: false,
        });
        Part::Round(self.rounds.len() - 1)
    }

    fn loose(&mut self, paths: &[Path2], net: usize) {
        let points: Vec<P2> = paths
            .iter()
            .flat_map(|path| (0..=64).map(|step| path.at(f64::from(step) / 64.0)))
            .collect();
        for (pick, sign) in [
            (P2::new(1.0, 0.0), 1.0),
            (P2::new(1.0, 0.0), -1.0),
            (P2::new(0.0, 1.0), 1.0),
            (P2::new(0.0, 1.0), -1.0),
        ] {
            let most = points.iter().map(|p| sign * p.dot(pick));
            let most = most.fold(f64::MIN, f64::max);
            let held: Vec<P2> = points
                .iter()
                .copied()
                .filter(|p| sign * p.dot(pick) > most - 1e-6)
                .collect();
            let Some(area) = Box2::around(held) else {
                continue;
            };
            let at = area.low.mix(area.high, 0.5);
            self.edges.push(Edge {
                a: at,
                b: at,
                normal: pick,
                soft: true,
            });
            self.bits.push(Bit {
                part: Part::Edge(self.edges.len() - 1),
                net,
                ends: None,
                middle: at,
            });
        }
    }

    fn slope(&self, part: Part, p: P2) -> Option<P2> {
        Some(match part {
            Part::Edge(index) => self.edges.get(index)?.normal,
            Part::Round(index) => self.rounds.get(index)?.at.way(p),
        })
    }

    fn meet(&mut self) {
        let mut found: Vec<Corner> = Vec::new();
        let mut found_grid: std::collections::HashMap<(i64, i64), Vec<P2>> =
            std::collections::HashMap::new();
        let mut end_grid: std::collections::HashMap<(usize, i64, i64), Vec<(usize, P2)>> =
            std::collections::HashMap::with_capacity(self.bits.len() * 2);
        for (index, bit) in self.bits.iter().enumerate() {
            let Some((a, b)) = bit.ends else {
                continue;
            };
            for p in [a, b] {
                let (cx, cy) = grid_cell(p);
                for dx in -1..=1 {
                    for dy in -1..=1 {
                        let Some(bucket) = end_grid.get(&(bit.net, cx + dx, cy + dy)) else {
                            continue;
                        };
                        for &(other_index, q) in bucket {
                            let Some(two) = self.bits.get(other_index) else {
                                continue;
                            };
                            if bit.part == two.part || p.to(q) > CLOSE {
                                continue;
                            }
                            let already = (-1..=1).any(|fx| {
                                (-1..=1).any(|fy| {
                                    found_grid
                                        .get(&(cx + fx, cy + fy))
                                        .is_some_and(|pts| pts.iter().any(|f| f.to(p) < CLOSE))
                                })
                            });
                            if already {
                                continue;
                            }
                            let ways = self.slope(bit.part, p).zip(self.slope(two.part, p));
                            let bent = ways
                                .is_some_and(|(u, v)| u.x.mul_add(v.y, -(u.y * v.x)).abs() > 0.05);
                            if bent {
                                found.push(Corner {
                                    at: p,
                                    parts: (two.part, bit.part),
                                    net: bit.net,
                                });
                                found_grid.entry((cx, cy)).or_default().push(p);
                            }
                        }
                    }
                }
                end_grid
                    .entry((bit.net, cx, cy))
                    .or_default()
                    .push((index, p));
            }
        }
        self.corners = found;
    }

    pub(super) fn reach(&self, bit: &Bit) -> Vec<P2> {
        let round = match bit.part {
            Part::Round(index) => self.rounds.get(index),
            Part::Edge(_) => None,
        };
        let (a, b) = bit.ends.unwrap_or((bit.middle, bit.middle));
        let mut out = vec![a, b, bit.middle];
        if let Some(round) = round {
            let turns = [0.0, FRAC_PI_2, PI, 3.0 * FRAC_PI_2];
            let held = turns.into_iter().filter(|turn| round.holds(*turn, 1e-6));
            out.extend(held.map(|turn| round.at.polar(round.r, turn)));
        }
        out
    }

    pub(super) fn seat(&self, round: &Round) -> bool {
        let hole = |other: &Round| other.full() && other.at.to(round.at) < CLOSE;
        self.area.is_some_and(|area| area.holds(round.at))
            && !round.bend
            && (!round.short() || self.rounds.iter().any(hole))
    }

    fn bend(&self, index: usize) -> bool {
        let part = Part::Round(index);
        let square = |bit: &&Bit| match bit.part {
            Part::Edge(edge) => self.edges.get(edge).is_some_and(|edge| !edge.slanted()),
            Part::Round(_) => false,
        };
        let smooth = |p: P2| {
            let mut sides = self.bits.iter().filter(square);
            let met = |bit: &Bit| bit.ends.is_some_and(|(a, b)| a.to(p).min(b.to(p)) < CLOSE);
            sides.any(met) && !self.corners.iter().any(|own| own.at.to(p) < CLOSE)
        };
        let mut own = self.bits.iter().filter(|bit| bit.part == part);
        self.rounds.get(index).is_some_and(Round::short)
            && own.all(|bit| bit.ends.is_some_and(|(a, b)| smooth(a) && smooth(b)))
    }

    pub(super) fn tips(&self, way: P2) -> Vec<P2> {
        let turn = way.y.atan2(way.x);
        let rounds = self.rounds.iter().filter(|round| round.holds(turn, 1e-6));
        let rounds = rounds.map(|round| round.at.along(way, round.r));
        let edges = self.edges.iter().flat_map(|edge| [edge.a, edge.b]);
        let ends = self.bits.iter().filter_map(|bit| bit.ends);
        rounds
            .chain(edges)
            .chain(ends.flat_map(|(a, b)| [a, b]))
            .collect()
    }

    pub(crate) fn net_of(&self, part: Part) -> Option<usize> {
        let found = self.bits.iter().find(|bit| bit.part == part);
        found.map(|bit| bit.net)
    }
}
