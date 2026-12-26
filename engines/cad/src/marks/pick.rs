mod axes;
mod facts;
mod input;
mod round;
mod same;
mod slant;

use std::f64::consts::PI;

pub(super) use axes::slots;
pub(crate) use facts::Fact;
pub(crate) use input::Input;

use super::ask::{Asked, Hold};
use super::bond::{Model, Row, sum};
use super::form::{CLOSE, Form, Part};
use super::trace::tidy;
use crate::flat::{Box2, P2, Path2};

#[derive(Clone, Debug)]
pub(super) enum Shape {
    Ring {
        at: P2,
        r: f64,
        arcs: Vec<(f64, f64)>,
        whole: bool,
    },
    Along {
        a: P2,
        b: P2,
        gaps: (f64, f64),
        upright: bool,
        far: bool,
    },
    Slant {
        a: P2,
        b: P2,
        way: P2,
    },
    Lead {
        at: P2,
        r: f64,
        normal: Option<P2>,
    },
    Angle {
        at: P2,
        arms: (P2, P2),
        starts: (f64, f64),
        ray: bool,
    },
}

#[derive(Clone, Debug)]
pub(super) struct Pick {
    pub(super) shape: Shape,
    pub(super) value: f64,
    pub(super) count: usize,
    pub(super) rounds: Vec<usize>,
    pub(super) run: Option<f64>,
    pub(super) label: Option<String>,
    pub(super) sign: &'static str,
    pub(super) hold: Hold,
    cost: f64,
    row: Row,
}

impl Pick {
    pub(super) fn said(&self, label: &str) -> String {
        let say = self.hold.say.as_ref();
        say.map_or_else(|| label.to_owned(), |say| say.replace("<>", label))
    }

    pub(super) fn new(shape: Shape, value: f64, hold: Hold) -> Self {
        let sign = match shape {
            Shape::Ring { whole: true, .. } => "\u{2300}",
            Shape::Ring { whole: false, .. } => "R",
            _ => "",
        };
        Self {
            shape,
            value,
            count: 1,
            rounds: Vec::new(),
            run: None,
            label: None,
            sign,
            hold,
            cost: 0.0,
            row: Row::new(),
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct Choice {
    pub(super) picks: Vec<Pick>,
    pub(crate) facts: Vec<Fact>,
    pub(crate) axes: Vec<Path2>,
}

pub(super) const ARC: &str = "\u{2312}";
const NEVER: f64 = 400.0;
const LEAN: f64 = 0.1;

fn neat(value: f64) -> f64 {
    let near = |step: f64| (value / step - (value / step).round()).abs() * step < 3e-3;
    if near(1.0) {
        0.0
    } else if near(0.5) {
        25.0
    } else if near(0.1) {
        45.0
    } else if tidy(value) && near(0.01) {
        110.0
    } else {
        160.0
    }
}

fn even(turn: f64) -> f64 {
    let value = turn.to_degrees();
    let near = |step: f64| (value / step - (value / step).round()).abs() * step < 0.012;
    if near(5.0) {
        0.0
    } else if near(1.0) {
        8.0
    } else if near(0.5) {
        30.0
    } else {
        90.0
    }
}

#[derive(Clone, Debug)]
struct Spot {
    pos: f64,
    row: Row,
    places: Vec<(P2, f64)>,
    center: bool,
    main: bool,
    side: bool,
    edges: Vec<usize>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Axis {
    Level,
    Upright,
}

struct Plan<'f> {
    form: &'f Form,
    model: Model,
    solid: &'f dyn Fn(P2) -> bool,
    area: Box2,
    size: f64,
    out: Vec<Pick>,
}

impl Plan<'_> {
    fn put(&mut self, shape: Shape, value: f64, cost: f64, row: Row) {
        self.out.push(Pick {
            cost,
            row,
            ..Pick::new(shape, value, Hold::default())
        });
    }

    fn spots(&self, axis: Axis) -> Vec<Spot> {
        let upright = axis == Axis::Upright;
        let (form, model) = (self.form, &self.model);
        let pick = |p: P2| if upright { p.y } else { p.x };
        let row = |value: f64| {
            if upright {
                model.y(value)
            } else {
                model.x(value)
            }
        };
        let hub = form
            .rounds
            .iter()
            .filter(|round| round.longest() > PI * 0.9)
            .map(|round| (round.at, round.r))
            .reduce(|a, b| if b.1 > a.1 + CLOSE { b } else { a });
        let mut out: Vec<Spot> = Vec::new();
        let mut add = |pos: f64, row: Row, place: (P2, f64), kind: u8, edge: Option<usize>| {
            let index = out
                .iter()
                .position(|spot| (spot.pos - pos).abs() < 0.015)
                .unwrap_or_else(|| {
                    out.push(Spot {
                        pos,
                        row,
                        places: Vec::new(),
                        center: false,
                        main: false,
                        side: false,
                        edges: Vec::new(),
                    });
                    out.len() - 1
                });
            if let Some(spot) = out.get_mut(index) {
                spot.places.push(place);
                spot.center |= kind == 0;
                spot.side |= kind == 1;
                spot.main |= hub.is_some_and(|(at, _)| at.to(place.0) < CLOSE);
                spot.edges.extend(edge);
            }
        };
        for round in form.rounds.iter().filter(|round| form.seat(round)) {
            let pos = pick(round.at);
            add(pos, row(pos), (round.at, round.r), 0, None);
        }
        for at in self.model.pockets(form) {
            add(pick(at), row(pick(at)), (at, 0.0), 0, None);
        }
        for (index, edge) in form.edges.iter().enumerate() {
            if if upright {
                edge.level()
            } else {
                edge.upright()
            } {
                let pos = pick(edge.middle());
                for end in [edge.a, edge.b] {
                    add(pos, row(pos), (end, -1.0), 1, Some(index));
                }
            }
        }
        for corner in &form.corners {
            if let Some((x, y)) = model.corner(form, corner.parts, corner.at) {
                let own = if upright { y } else { x };
                let held = |part: Part| match part {
                    Part::Edge(edge) => Some(edge),
                    Part::Round(_) => None,
                };
                let (a, b) = (held(corner.parts.0), held(corner.parts.1));
                add(pick(corner.at), own.clone(), (corner.at, -1.0), 2, a);
                add(pick(corner.at), own, (corner.at, -1.0), 2, b);
            }
        }
        out.sort_by(|a, b| a.pos.total_cmp(&b.pos));
        out
    }

    fn gap(&self, a: &Spot, b: &Spot, axis: Axis) -> Option<bool> {
        let upright = axis == Axis::Upright;
        let mut found = None;
        for one in &a.edges {
            for two in &b.edges {
                let (Some(e), Some(f)) = (self.form.edges.get(*one), self.form.edges.get(*two))
                else {
                    continue;
                };
                let held = |edge: &super::form::Edge| {
                    if upright {
                        edge.level()
                    } else {
                        edge.upright()
                    }
                };
                if !held(e) || !held(f) {
                    continue;
                }
                let pick = |p: P2| if upright { p.x } else { p.y };
                let (low, high) = (
                    pick(e.a).min(pick(e.b)).max(pick(f.a).min(pick(f.b))),
                    pick(e.a).max(pick(e.b)).min(pick(f.a).max(pick(f.b))),
                );
                if high - low < CLOSE {
                    continue;
                }
                let cross = f64::midpoint(low, high);
                let void = [0.1, 0.3, 0.5, 0.7, 0.9].iter().all(|share| {
                    let mid = (b.pos - a.pos).mul_add(*share, a.pos);
                    let p = if upright {
                        P2::new(cross, mid)
                    } else {
                        P2::new(mid, cross)
                    };
                    !(self.solid)(p)
                });
                found = Some(found.unwrap_or(false) || void);
            }
        }
        found
    }

    fn lengths(&mut self, axis: Axis) {
        let upright = axis == Axis::Upright;
        let spots = self.spots(axis);
        let (low, high, across) = if upright {
            (
                self.area.low.y,
                self.area.high.y,
                (self.area.low.x, self.area.high.x),
            )
        } else {
            (
                self.area.low.x,
                self.area.high.x,
                (self.area.low.y, self.area.high.y),
            )
        };
        let mirrors = if upright {
            &self.model.mirrors.1
        } else {
            &self.model.mirrors.0
        };
        let mirrors = mirrors.clone();
        for (index, a) in spots.iter().enumerate() {
            for b in spots.iter().skip(index + 1) {
                let value = b.pos - a.pos;
                let ends =
                    |spot: &Spot| (spot.pos - low).abs() < CLOSE || (spot.pos - high).abs() < CLOSE;
                let whole = ends(a) && ends(b);
                let middle = f64::midpoint(a.pos, b.pos);
                let twin = mirrors.iter().any(|c| (c - middle).abs() < 0.01);
                let half = mirrors
                    .iter()
                    .any(|c| (c - a.pos).abs() < 0.01 || (c - b.pos).abs() < 0.01);
                let rank = |spot: &Spot| {
                    if spot.center {
                        0
                    } else if spot.side {
                        1
                    } else {
                        2
                    }
                };
                let edge = a.edges.iter().any(|edge| b.edges.contains(edge));
                let gap = self.gap(a, b, axis);
                let aligned_centers = a.center
                    && b.center
                    && a.places.iter().any(|(pa, ra)| {
                        *ra > 0.0
                            && b.places.iter().any(|(pb, rb)| {
                                *rb > 0.0
                                    && if upright {
                                        (pa.x - pb.x).abs() < CLOSE
                                    } else {
                                        (pa.y - pb.y).abs() < CLOSE
                                    }
                            })
                    });
                let mut cost = match (rank(a), rank(b)) {
                    _ if whole => 2.0,
                    (0, 0) if twin || aligned_centers => 40.0,
                    (1, 1) if gap == Some(true) => 48.0,
                    (0, 0) => 66.0,
                    (1, 1) if gap == Some(false) && !ends(a) && !ends(b) && !twin => 92.0,
                    (1, 1) if gap == Some(false) && !ends(a) && !ends(b) => 88.0,
                    (0, 1) | (1, 0) | (1, 1) => 70.0,
                    _ if edge => 66.0,
                    (2, 2) if twin => 72.0,
                    _ => 86.0,
                };
                if !whole {
                    cost += 30.0 * value / (high - low).max(1.0);
                    if ends(a) || ends(b) {
                        cost -= 10.0;
                    }
                    if (a.main && b.center) || (b.main && a.center) {
                        cost -= 8.0;
                    }
                    let home = |spot: &Spot| ends(spot) || spot.main;
                    if !home(a) && !home(b) && gap != Some(true) && !twin {
                        cost += 7.0;
                    }
                    if half && !twin && !(a.center && b.center) {
                        cost += 40.0;
                    }
                }
                cost += neat(value);
                let off = |place: &(P2, f64), far: bool| {
                    let v = if upright { place.0.x } else { place.0.y };
                    if far { across.1 - v } else { v - across.0 }
                };
                let best = |spot: &Spot, far: bool| {
                    spot.places
                        .iter()
                        .copied()
                        .min_by(|p, q| off(p, far).total_cmp(&off(q, far)))
                };
                let side = |far: bool| {
                    let (p, q) = (best(a, far)?, best(b, far)?);
                    Some((off(&p, far) + off(&q, far), p, q))
                };
                let (Some(near), Some(far)) = (side(false), side(true)) else {
                    continue;
                };
                let lean = LEAN.mul_add(across.1 - across.0, CLOSE);
                let beyond = if upright {
                    far.0 < near.0 - lean
                } else {
                    far.0 < near.0 + lean
                };
                let (_, p, q) = if beyond { far } else { near };
                let shape = Shape::Along {
                    a: p.0,
                    b: q.0,
                    gaps: (p.1, q.1),
                    upright,
                    far: beyond,
                };
                let row = sum(&[(1.0, &b.row), (-1.0, &a.row)]);
                self.put(shape, value, cost, row);
            }
        }
    }
}

fn listed<'f>(form: &'f Form, solid: &'f dyn Fn(P2) -> bool, area: Box2) -> (Model, Vec<Pick>) {
    let mut plan = Plan {
        form,
        model: Model::new(form),
        solid,
        area,
        size: area.low.to(area.high),
        out: Vec::new(),
    };
    plan.rings();
    plan.rays();
    plan.lengths(Axis::Level);
    plan.lengths(Axis::Upright);
    plan.slants();
    (plan.model, plan.out)
}

pub(super) fn choose(
    form: &Form,
    solid: &dyn Fn(P2) -> bool,
    (asked, auto): (Asked, bool),
    inputs: &[Input],
) -> Choice {
    let Some(area) = form.area else {
        return Choice::default();
    };
    let (model, found) = listed(form, solid, area);
    let moved = inputs.iter().map(|input| {
        let area = input.form.area.unwrap_or(area);
        (input.by, listed(&input.form, solid, area).1)
    });
    let moved: Vec<(f64, Vec<Pick>)> = moved.collect();
    let owned = input::owned(&found, &moved);
    let mut found: Vec<(Option<usize>, Pick)> = owned.picks.into_iter().zip(found).collect();
    found.sort_by(|(own, a), (other, b)| {
        let first = own.is_none().cmp(&other.is_none());
        first.then(a.cost.total_cmp(&b.cost))
    });
    let mut said = vec![false; inputs.len()];
    let mut tell = |own: Option<usize>| {
        if let Some(said) = own.and_then(|own| said.get_mut(own)) {
            *said = true;
        }
    };
    let mut basis = model.basis.clone();
    let width = model.width();
    let mut picks = asked.picks;
    let mut twice = Vec::new();
    for (index, pick) in picks.iter().enumerate() {
        let own = |(_, found): &&(Option<usize>, Pick)| match (&found.shape, pick.rounds.first()) {
            (Shape::Ring { .. }, Some(round)) => found.rounds.contains(round),
            _ => found.shape.same(&pick.shape),
        };
        let aside = pick.hold.say.as_ref();
        let aside = aside.is_some_and(|say| say.starts_with('('));
        let own = found.iter().find(own);
        tell(own.and_then(|own| own.0));
        if let Some((_, own)) = own
            && !basis.add(&own.row)
            && !aside
        {
            twice.push(index);
        }
    }
    for (own, pick) in found {
        if !auto || basis.rank() >= width {
            break;
        }
        if asked.hidden.iter().any(|hidden| hidden.same(&pick.shape)) {
            continue;
        }
        if pick.cost < NEVER && pick.value > 1e-6 && basis.add(&pick.row) {
            tell(own);
            picks.push(pick);
        }
    }
    for spoke in model.spokes.iter().filter(|_| auto) {
        let (a, b) = spoke.arms;
        let r = spoke.hub.to(a);
        let shape = Shape::Angle {
            at: spoke.hub,
            arms: (a, b),
            starts: (r, r),
            ray: false,
        };
        let told = |pick: &Pick| pick.shape.same(&shape);
        if picks.iter().any(told) || asked.hidden.iter().any(|hidden| hidden.same(&shape)) {
            continue;
        }
        let sweep = spoke.hub.way(a).dot(spoke.hub.way(b)).clamp(-1.0, 1.0);
        picks.push(Pick {
            count: spoke.count,
            ..Pick::new(shape, sweep.acos().to_degrees(), Hold::default())
        });
    }
    let mut facts = facts::facts(form, &model, &basis, &picks, &twice);
    let inputs = inputs.iter().zip(owned.shown).zip(said);
    let inputs = inputs.filter(|((_, shown), _)| *shown);
    facts.extend(inputs.map(|((input, _), sized)| Fact::Input {
        name: input.name.clone(),
        sized,
    }));
    let axes = axes::lines(form, &model, &picks);
    Choice { picks, facts, axes }
}

#[cfg(test)]
#[path = "pick.test.rs"]
mod tests;
