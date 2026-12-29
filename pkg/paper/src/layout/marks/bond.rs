mod bend;
mod moves;

use std::f64::consts::PI;

pub(crate) use crate::ink::flat::P2;
use crate::layout::marks::form::{CLOSE, Edge, Form, Part};

pub(crate) type Row = Vec<f64>;

pub(crate) const ARM: f64 = 50.0;
const FAINT: f64 = 1e-3;
const LEAST: f64 = 4e-3;
const SAME: f64 = 0.012;
const LEVEL: f64 = 0.012;

#[derive(Clone, Debug, Default)]
pub(crate) struct Basis {
    rows: Vec<Vec<(usize, f64)>>,
}

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}

impl Basis {
    pub(crate) fn left(&self, row: &[f64]) -> Option<Row> {
        let size = dot(row, row).sqrt();
        if size < FAINT {
            return None;
        }
        let mut row: Row = row.iter().map(|v| v / size).collect();
        for _ in 0..2 {
            for known in &self.rows {
                let at = |index: usize| row.get(index).copied().unwrap_or(0.0);
                let by: f64 = known.iter().map(|(index, v)| at(*index) * v).sum();
                for (index, other) in known {
                    if let Some(value) = row.get_mut(*index) {
                        *value = by.mul_add(-other, *value);
                    }
                }
            }
        }
        let size = dot(&row, &row).sqrt();
        (size > LEAST).then(|| row.iter().map(|v| v / size).collect())
    }

    pub(crate) fn add(&mut self, row: &[f64]) -> bool {
        match self.left(row) {
            Some(left) => {
                let held = left.into_iter().enumerate();
                self.rows
                    .push(held.filter(|(_, v)| v.abs() > 0.0).collect());
                true
            }
            None => false,
        }
    }

    pub(crate) const fn rank(&self) -> usize {
        self.rows.len()
    }
}

pub(crate) fn sum(parts: &[(f64, &Row)]) -> Row {
    let width = parts.iter().map(|part| part.1.len()).max().unwrap_or(0);
    let mut out = vec![0.0; width];
    for (by, row) in parts {
        for (value, other) in out.iter_mut().zip(*row) {
            *value = by.mul_add(*other, *value);
        }
    }
    out
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Move {
    Upright(f64),
    Level(f64),
    Turn(P2, f64),
}

impl Move {
    fn go(self, p: P2) -> P2 {
        match self {
            Self::Upright(x) => P2::new(2.0f64.mul_add(x, -p.x), p.y),
            Self::Level(y) => P2::new(p.x, 2.0f64.mul_add(y, -p.y)),
            Self::Turn(at, turn) => {
                let (sin, cos) = turn.sin_cos();
                let (x, y) = (p.x - at.x, p.y - at.y);
                P2::new(
                    x.mul_add(cos, -(y * sin)) + at.x,
                    x.mul_add(sin, y * cos) + at.y,
                )
            }
        }
    }

    fn way(self, v: P2) -> P2 {
        let (a, b) = (self.go(P2::default()), self.go(v));
        P2::new(b.x - a.x, b.y - a.y)
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Spoke {
    pub(crate) hub: P2,
    pub(crate) arms: (P2, P2),
    pub(crate) count: usize,
}

#[derive(Debug, Default)]
pub(crate) struct Model {
    pub(crate) xs: Vec<f64>,
    pub(crate) ys: Vec<f64>,
    turns: (Vec<f64>, Vec<f64>),
    slants: Vec<usize>,
    rounds: usize,
    pub(crate) basis: Basis,
    pub(crate) alike: Vec<usize>,
    pub(crate) counted: Vec<bool>,
    pub(crate) wheels: Vec<(P2, Vec<usize>)>,
    pub(crate) mirrors: (Vec<f64>, Vec<f64>),
    pub(crate) axes: Vec<(P2, P2)>,
    pub(crate) spokes: Vec<Spoke>,
}

fn station(list: &mut Vec<f64>, value: f64) {
    if !list.iter().any(|known| (known - value).abs() < SAME) {
        list.push(value);
    }
}

fn seek(list: &[f64], value: f64) -> Option<usize> {
    list.iter().position(|known| (known - value).abs() < SAME)
}

impl Model {
    pub(crate) fn new(form: &Form) -> Self {
        let mut model = Self {
            rounds: form.rounds.len(),
            alike: (0..form.rounds.len()).collect(),
            counted: vec![false; form.rounds.len()],
            ..Self::default()
        };
        model.centres(form);
        for (index, edge) in form.edges.iter().enumerate() {
            if edge.upright() {
                station(&mut model.xs, edge.middle().x);
            } else if edge.level() {
                station(&mut model.ys, edge.middle().y);
            } else {
                model.slants.push(index);
            }
        }
        let moves = model.moves(form);
        for (step, _) in &moves {
            match step {
                Move::Upright(x) => station(&mut model.xs, *x),
                Move::Level(y) => station(&mut model.ys, *y),
                Move::Turn(at, _) => {
                    station(&mut model.xs, at.x);
                    station(&mut model.ys, at.y);
                }
            }
        }
        model.free(form);
        model.touch(form);
        for (step, pairs) in &moves {
            model.copy(form, *step, pairs);
        }
        model.equal(form);
        model
    }

    pub(crate) fn width(&self) -> usize {
        self.xs.len() + self.ys.len() + self.rounds + 2 * self.slants.len() + self.turned()
    }

    fn unit(&self, column: usize) -> Row {
        let mut row = vec![0.0; self.width()];
        if let Some(value) = row.get_mut(column) {
            *value = 1.0;
        }
        row
    }

    pub(crate) fn zero(&self) -> Row {
        vec![0.0; self.width()]
    }

    pub(crate) fn x(&self, value: f64) -> Row {
        seek(&self.xs, value).map_or_else(|| self.zero(), |index| self.unit(index))
    }

    pub(crate) fn y(&self, value: f64) -> Row {
        seek(&self.ys, value).map_or_else(|| self.zero(), |index| self.unit(self.xs.len() + index))
    }

    pub(crate) fn along(&self, p: P2, way: P2) -> Row {
        sum(&[(way.x, &self.x(p.x)), (way.y, &self.y(p.y))])
    }

    pub(crate) fn radius(&self, index: usize) -> Row {
        self.unit(self.xs.len() + self.ys.len() + index)
    }

    fn slant(&self, edge: usize) -> Option<usize> {
        let at = self.slants.iter().position(|known| *known == edge)?;
        Some(self.xs.len() + self.ys.len() + self.rounds + 2 * at)
    }

    pub(crate) fn tilt(&self, edge: usize) -> Row {
        self.slant(edge)
            .map_or_else(|| self.zero(), |at| self.unit(at + 1))
    }

    pub(crate) fn slide(&self, form: &Form, edge: usize) -> Row {
        if let Some(at) = self.slant(edge) {
            return self.unit(at);
        }
        let Some(own) = form.edges.get(edge) else {
            return self.zero();
        };
        let p = own.middle();
        let row = if own.upright() {
            self.x(p.x)
        } else {
            self.y(p.y)
        };
        sum(&[(own.normal.x + own.normal.y, &row)])
    }

    pub(crate) fn pull(&self, form: &Form, index: usize, edge: &Edge, p: P2) -> Row {
        let m = edge.middle();
        let arm = P2::new(p.x - m.x, p.y - m.y).dot(edge.normal.left());
        sum(&[
            (1.0, &self.slide(form, index)),
            (-arm / ARM, &self.tilt(index)),
        ])
    }

    fn hold(&self, form: &Form, part: Part, p: P2) -> Option<(P2, Row)> {
        match part {
            Part::Edge(index) => {
                let edge = form.edges.get(index)?;
                Some((edge.normal, self.pull(form, index, edge, p)))
            }
            Part::Round(index) => {
                let round = form.rounds.get(index)?;
                let way = round.at.way(p);
                let row = sum(&[
                    (1.0, &self.centre(form, index, way)),
                    (1.0, &self.radius(index)),
                ]);
                Some((way, row))
            }
        }
    }

    pub(crate) fn corner(&self, form: &Form, parts: (Part, Part), p: P2) -> Option<(Row, Row)> {
        let (u, one) = self.hold(form, parts.0, p)?;
        let (v, two) = self.hold(form, parts.1, p)?;
        let det = u.x.mul_add(v.y, -(u.y * v.x));
        (det.abs() > 1e-3).then(|| {
            (
                sum(&[(v.y / det, &one), (-u.y / det, &two)]),
                sum(&[(-v.x / det, &one), (u.x / det, &two)]),
            )
        })
    }

    fn free(&mut self, form: &Form) {
        for way in [P2::new(1.0, 0.0), P2::new(0.0, 1.0)] {
            let mut row = self.zero();
            let (first, rest) = row.split_at_mut(self.xs.len());
            first.fill(way.x);
            let (second, _) = rest.split_at_mut(self.ys.len());
            second.fill(way.y);
            let at = row.len() - self.turned();
            let (first, second) = row.split_at_mut(at).1.split_at_mut(self.turns.0.len());
            first.fill(way.x);
            second.fill(way.y);
            for index in self.slants.clone() {
                let normal = form.edges.get(index).map_or(P2::default(), |e| e.normal);
                if let Some(value) = self.slant(index).and_then(|at| row.get_mut(at)) {
                    *value = normal.dot(way);
                }
            }
            self.basis.add(&row);
        }
    }

    fn touch(&mut self, form: &Form) {
        let mut rows = Vec::new();
        for (index, round) in form.rounds.iter().enumerate() {
            for (other, edge) in form.edges.iter().enumerate() {
                if edge.soft {
                    continue;
                }
                let off = edge.off(round.at);
                let long = edge.a.to(edge.b);
                let foot = round.at.along(edge.normal, -off);
                let past = edge.a.to(foot) + edge.b.to(foot) - long;
                let way = round.at.way(foot);
                let on = round.holds(way.y.atan2(way.x), 0.02);
                let pull = self.pull(form, other, edge, round.at);
                if (off.abs() - round.r).abs() < CLOSE && past < 0.2 && on {
                    rows.push(sum(&[
                        (1.0, &self.centre(form, index, edge.normal)),
                        (-1.0, &pull),
                        (-off.signum(), &self.radius(index)),
                    ]));
                } else if off.abs() < LEVEL && edge.slanted() {
                    rows.push(sum(&[
                        (1.0, &self.centre(form, index, edge.normal)),
                        (-1.0, &pull),
                    ]));
                }
            }
            for (other, next) in form.rounds.iter().enumerate().skip(index + 1) {
                let gap = round.at.to(next.at);
                if gap < CLOSE {
                    continue;
                }
                let way = round.at.way(next.at);
                let turn = way.y.atan2(way.x);
                let signs = if (gap - round.r - next.r).abs() < CLOSE {
                    (1.0, 1.0, turn, turn + PI)
                } else if (gap - round.r + next.r).abs() < CLOSE {
                    (1.0, -1.0, turn, turn)
                } else if (gap + round.r - next.r).abs() < CLOSE {
                    (-1.0, 1.0, turn + PI, turn + PI)
                } else {
                    continue;
                };
                if round.holds(signs.2, 0.04) && next.holds(signs.3, 0.04) {
                    rows.push(sum(&[
                        (1.0, &self.centre(form, other, way)),
                        (-1.0, &self.centre(form, index, way)),
                        (-signs.0, &self.radius(index)),
                        (-signs.1, &self.radius(other)),
                    ]));
                }
            }
        }
        for (index, edge) in form.edges.iter().enumerate() {
            for (other, next) in form.edges.iter().enumerate().skip(index + 1) {
                let across = edge.normal.dot(next.normal).abs();
                let same = form.net_of(Part::Edge(index)) == form.net_of(Part::Edge(other));
                let along = across > 1.0 - 1e-8;
                let near = [edge.a, edge.b]
                    .iter()
                    .any(|p| p.to(next.a).min(p.to(next.b)) < CLOSE);
                let square = across < 1e-4 && near;
                if (edge.slanted() || next.slanted()) && same && (square || along) {
                    rows.push(sum(&[(1.0, &self.tilt(index)), (-1.0, &self.tilt(other))]));
                    if along && edge.off(next.middle()).abs() < LEVEL {
                        rows.push(sum(&[
                            (1.0, &self.pull(form, index, edge, next.middle())),
                            (-1.0, &self.slide(form, other)),
                        ]));
                    }
                }
            }
        }
        let held = |corner: &crate::layout::marks::form::Corner, level: bool| {
            let pick = |p: P2| if level { p.x } else { p.y };
            let near = |value: f64| (value - pick(corner.at)).abs() < SAME;
            let mirrors = if level {
                &self.mirrors.0
            } else {
                &self.mirrors.1
            };
            let own = form.bits.iter().filter(|bit| bit.net == corner.net);
            let mut own = own.map(|bit| bit.part);
            mirrors.iter().any(|value| near(*value))
                || own.any(|part| match part {
                    Part::Edge(index) => form.edges.get(index).is_some_and(|edge| {
                        let square = if level { edge.upright() } else { edge.level() };
                        square && near(pick(edge.middle()))
                    }),
                    Part::Round(_) => false,
                })
        };
        for corner in &form.corners {
            let Some((x, y)) = self.corner(form, corner.parts, corner.at) else {
                continue;
            };
            if held(corner, true) {
                rows.push(sum(&[(1.0, &x), (-1.0, &self.x(corner.at.x))]));
            }
            if held(corner, false) {
                rows.push(sum(&[(1.0, &y), (-1.0, &self.y(corner.at.y))]));
            }
        }
        for row in rows {
            self.basis.add(&row);
        }
    }

    fn equal(&mut self, form: &Form) {
        for (index, round) in form.rounds.iter().enumerate() {
            let same = |other: &(usize, &crate::layout::marks::form::Round)| {
                other.1.full() && (other.1.r - round.r).abs() < CLOSE
            };
            let first = form.rounds.iter().enumerate().find(same);
            if let Some((first, _)) = first.filter(|(first, _)| round.full() && *first < index) {
                let row = sum(&[(1.0, &self.radius(first)), (-1.0, &self.radius(index))]);
                self.basis.add(&row);
                self.tie((first, index, true));
            }
        }
        let quad = |a: P2, b: P2| (a.x - b.x).abs() > CLOSE && (a.y - b.y).abs() > CLOSE;
        for (a, round) in form.rounds.iter().enumerate() {
            for (d, last) in form.rounds.iter().enumerate().skip(a + 1) {
                let like = |other: &crate::layout::marks::form::Round| {
                    (other.r - round.r).abs() < CLOSE
                        && (other.longest() - round.longest()).abs() < 0.02
                };
                if !like(last) || !quad(round.at, last.at) {
                    continue;
                }
                let seek = |p: P2| {
                    let here =
                        |other: &crate::layout::marks::form::Round| like(other) && other.at.to(p) < CLOSE;
                    form.rounds.iter().position(here)
                };
                let sides =
                    seek(P2::new(round.at.x, last.at.y)).zip(seek(P2::new(last.at.x, round.at.y)));
                let Some((b, c)) = sides else { continue };
                for other in [b, c, d] {
                    let row = sum(&[(1.0, &self.radius(a)), (-1.0, &self.radius(other))]);
                    self.basis.add(&row);
                    self.tie((a, other, true));
                }
            }
        }
        for (index, round) in form.rounds.iter().enumerate() {
            for (_, next) in form.rounds.iter().enumerate().skip(index + 1) {
                if !round.full() || !next.full() || (round.r - next.r).abs() > CLOSE {
                    continue;
                }
                let middle = round.at.mix(next.at, 0.5);
                let hub = |hub: &crate::layout::marks::form::Round| hub.at.to(middle) < CLOSE;
                if form.rounds.iter().any(hub) {
                    for (a, b, c) in [
                        (self.x(round.at.x), self.x(next.at.x), self.x(middle.x)),
                        (self.y(round.at.y), self.y(next.at.y), self.y(middle.y)),
                    ] {
                        self.basis.add(&sum(&[(1.0, &a), (1.0, &b), (-2.0, &c)]));
                    }
                }
            }
        }
    }

    fn tie(&mut self, (one, two, counted): (usize, usize, bool)) {
        let (a, b) = (
            self.alike.get(one).copied().unwrap_or(one),
            self.alike.get(two).copied().unwrap_or(two),
        );
        let (low, high) = (a.min(b), a.max(b));
        for (index, known) in self.alike.iter_mut().enumerate() {
            if *known == high {
                *known = low;
            }
            if counted
                && *known == low
                && let Some(flag) = self.counted.get_mut(index)
            {
                *flag = true;
            }
        }
    }

    fn copy(&mut self, form: &Form, step: Move, pairs: &[(usize, usize)]) {
        let shift = |model: &Self, way: P2| match step {
            Move::Upright(x) => sum(&[(2.0 * way.x, &model.x(x))]),
            Move::Level(y) => sum(&[(2.0 * way.y, &model.y(y))]),
            Move::Turn(at, _) => {
                let turned = P2::new(
                    way.dot(step.way(P2::new(1.0, 0.0))),
                    way.dot(step.way(P2::new(0.0, 1.0))),
                );
                model.along(at, P2::new(way.x - turned.x, way.y - turned.y))
            }
        };
        let counted = matches!(step, Move::Turn(..));
        let flips = !counted;
        let whole = pairs.len() == form.bits.len();
        for (one, two) in pairs {
            let parts = (form.bits.get(*one), form.bits.get(*two));
            let (Some(one), Some(two)) = parts else {
                continue;
            };
            match (one.part, two.part) {
                (Part::Round(a), Part::Round(b)) => {
                    for way in [P2::new(1.0, 0.0), P2::new(0.0, 1.0)] {
                        let back = P2::new(
                            way.dot(step.way(P2::new(1.0, 0.0))),
                            way.dot(step.way(P2::new(0.0, 1.0))),
                        );
                        let row = sum(&[
                            (1.0, &self.centre(form, b, way)),
                            (-1.0, &self.centre(form, a, back)),
                            (-1.0, &shift(self, way)),
                        ]);
                        self.basis.add(&row);
                    }
                    if a != b && (counted || whole) {
                        let row = sum(&[(1.0, &self.radius(a)), (-1.0, &self.radius(b))]);
                        self.basis.add(&row);
                        self.tie((a, b, counted));
                    }
                }
                (Part::Edge(a), Part::Edge(b)) => {
                    let (Some(from), Some(to)) = (form.edges.get(a), form.edges.get(b)) else {
                        continue;
                    };
                    let sign = step.way(from.normal).dot(to.normal).signum();
                    let row = sum(&[
                        (1.0, &self.slide(form, b)),
                        (-sign, &self.slide(form, a)),
                        (-1.0, &shift(self, to.normal)),
                    ]);
                    self.basis.add(&row);
                    let turn = if flips { 1.0 } else { -1.0 };
                    let row = sum(&[(1.0, &self.tilt(b)), (turn, &self.tilt(a))]);
                    self.basis.add(&row);
                }
                _ => {}
            }
        }
    }
}
