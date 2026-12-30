use std::collections::HashMap;
use std::f64::consts::TAU;

pub(crate) use crate::ink::flat::{Box2, P2};
use crate::layout::marks::bond::{Model, Move, Spoke};
use crate::layout::marks::form::{Bit, CLOSE, Edge, Form, Part, Round};

const CELL: f64 = 0.5;

impl Model {
    pub(crate) fn moves(&mut self, form: &Form) -> Vec<(Move, Vec<(usize, usize)>)> {
        let all: Vec<usize> = (0..form.bits.len()).collect();
        let twins = Twins::new(form);
        let nets: Vec<Vec<usize>> = (0..form.nets)
            .map(|net| {
                let own = |index: &usize| form.bits.get(*index).is_some_and(|b| b.net == net);
                all.iter().copied().filter(own).collect()
            })
            .collect();
        let mut out = Vec::new();
        let image = |step: Move, own: &[usize]| -> Option<Vec<(usize, usize)>> {
            own.iter()
                .map(|index| Some((*index, twins.of(form, step, *index)?)))
                .collect()
        };
        let middle = |own: &[usize]| {
            let points = own.iter().filter_map(|index| form.bits.get(*index));
            let points = points.flat_map(|bit| {
                let (a, b) = bit.ends.unwrap_or((bit.middle, bit.middle));
                let full = match bit.part {
                    Part::Round(at) if bit.ends.is_none() => form.rounds.get(at).map(|r| r.at),
                    _ => None,
                };
                full.map_or([a, b, bit.middle], |at| [at, at, at])
            });
            Box2::around(points).map(|area| area.low.mix(area.high, 0.5))
        };
        let mut seats: Vec<P2> = Vec::new();
        for at in form.rounds.iter().map(|round| round.at).chain(middle(&all)) {
            if !seats.iter().any(|known| known.to(at) < CLOSE) {
                seats.push(at);
            }
        }
        let mut whole = [None, None];
        for at in &seats {
            let steps = [Move::Upright(at.x), Move::Level(at.y)];
            for (step, slot) in steps.into_iter().zip(&mut whole) {
                if slot.is_none()
                    && let Some(pairs) = image(step, &all)
                {
                    *slot = Some(step);
                    out.push((step, pairs));
                }
            }
        }
        for net in nets.iter().filter(|net| net.len() > 1) {
            let mut own: Vec<P2> = middle(net).into_iter().collect();
            for index in net {
                if let Some(Part::Round(at)) = form.bits.get(*index).map(|bit| bit.part)
                    && let Some(round) = form.rounds.get(at)
                {
                    own.push(round.at);
                }
            }
            let mut known = whole;
            for at in &own {
                let steps = [Move::Upright(at.x), Move::Level(at.y)];
                for (step, slot) in steps.into_iter().zip(&mut known) {
                    if slot.is_none()
                        && let Some(pairs) = image(step, net)
                    {
                        *slot = Some(step);
                        out.push((step, pairs));
                    }
                }
            }
        }
        for (step, pairs) in &out {
            let points = pairs.iter().filter_map(|(index, _)| form.bits.get(*index));
            let area = Box2::around(points.flat_map(|bit| form.reach(bit)));
            let axis = area.and_then(|area| match step {
                Move::Upright(x) => Some((P2::new(*x, area.low.y), P2::new(*x, area.high.y))),
                Move::Level(y) => Some((P2::new(area.low.x, *y), P2::new(area.high.x, *y))),
                Move::Turn(..) => None,
            });
            self.axes.extend(axis);
            match step {
                Move::Upright(x) => self.mirrors.0.push(*x),
                Move::Level(y) => self.mirrors.1.push(*y),
                Move::Turn(..) => {}
            }
        }
        for net in nets.iter().filter(|net| net.len() > 2) {
            let free = |at: &P2| !seats.iter().any(|known| known.to(*at) < CLOSE);
            if let Some(at) = middle(net).filter(free) {
                seats.push(at);
            }
        }
        for first in form.rounds.iter().filter(|round| round.full()) {
            let same = |other: &&Round| other.full() && (other.r - first.r).abs() < CLOSE;
            let ring: Vec<P2> = form.rounds.iter().filter(same).map(|r| r.at).collect();
            if let Some(at) = centroid(&ring)
                && !seats.iter().any(|known| known.to(at) < CLOSE)
            {
                seats.push(at);
            }
        }
        let mut done: Vec<(P2, usize)> = Vec::new();
        for at in &seats {
            for count in (2..=36_u32).rev() {
                let step = Move::Turn(*at, TAU / f64::from(count));
                let pairs: Vec<(usize, usize)> = if count == 2 {
                    image(step, &all).unwrap_or_default()
                } else {
                    let found = nets.iter().enumerate().filter_map(|(index, net)| {
                        if done
                            .iter()
                            .any(|(seat, net)| *net == index && seat.to(*at) < CLOSE)
                        {
                            return None;
                        }
                        let pairs = image(step, net)?;
                        let mut spot = pairs.first().copied()?.1;
                        for _ in 2..count {
                            spot = twins.of(form, step, spot)?;
                        }
                        pairs.iter().any(|(a, b)| a != b).then_some((index, pairs))
                    });
                    let found: Vec<_> = found.collect();
                    done.extend(found.iter().map(|(index, _)| (*at, *index)));
                    found.into_iter().flat_map(|(_, pairs)| pairs).collect()
                };
                if !pairs.is_empty() {
                    if count > 2 {
                        self.spokes.extend(spoke(form, *at, count, &pairs));
                        let spots = pairs.iter().filter_map(|(a, _)| {
                            let bit = form.bits.get(*a)?;
                            match bit.part {
                                Part::Round(index) => {
                                    let round = form.rounds.get(index)?;
                                    round.wide().then_some(index)
                                }
                                _ => None,
                            }
                        });
                        let mut spots: Vec<usize> = spots.collect();
                        spots.sort_unstable();
                        spots.dedup();
                        let far = |index: &usize| {
                            let round = form.rounds.get(*index);
                            round.map_or(0.0, |round| round.at.to(*at))
                        };
                        let mut left: Vec<usize> =
                            spots.into_iter().filter(|s| far(s) > CLOSE).collect();
                        while let Some(first) = left.first().copied() {
                            let same = |s: &usize| (far(s) - far(&first)).abs() < CLOSE;
                            let ring = left.iter().copied().filter(same).collect();
                            self.wheels.push((*at, ring));
                            left.retain(|s| !same(s));
                        }
                    }
                    out.push((step, pairs));
                }
            }
        }
        out
    }
}

fn centroid(points: &[P2]) -> Option<P2> {
    let count = points.iter().fold(0.0, |count, _| count + 1.0);
    let sum = points
        .iter()
        .fold(P2::default(), |sum, p| sum.shift(p.x, p.y));
    let at = P2::new(sum.x / count, sum.y / count);
    let first = at.to(*points.first()?);
    let even = points.iter().all(|p| (at.to(*p) - first).abs() < CLOSE);
    (count > 2.5 && even && first > CLOSE).then_some(at)
}

fn spoke(form: &Form, hub: P2, count: u32, pairs: &[(usize, usize)]) -> Option<Spoke> {
    let flanks: Vec<&Edge> = pairs
        .iter()
        .filter_map(|(index, _)| match form.bits.get(*index)?.part {
            Part::Edge(at) => form.edges.get(at).filter(|edge| !edge.soft),
            Part::Round(_) => None,
        })
        .collect();
    let many = flanks.len() > 2 * usize::try_from(count).ok()? - 1;
    let mut best: Option<(f64, P2)> = None;
    for (index, one) in flanks.iter().enumerate().filter(|_| many) {
        for two in flanks.iter().skip(index + 1) {
            let (a, b) = (one.middle(), two.middle());
            let gap = a.to(b);
            let middle = a.mix(b, 0.5);
            let level = (hub.to(a) - hub.to(b)).abs() < CLOSE && hub.to(middle) > gap / 2.0;
            let along = one.normal.dot(two.normal).abs() > 1.0 - 1e-6
                && one.normal.dot(hub.way(middle)).abs() < 1e-4;
            let turn = |p: P2| (p.y - hub.y).atan2(p.x - hub.x).rem_euclid(TAU);
            let better = best.is_none_or(|(known, p)| {
                gap < known - CLOSE || (gap < known + CLOSE && turn(middle) < turn(p) - 1e-6)
            });
            if level && along && better {
                best = Some((gap, middle));
            }
        }
    }
    let (_, middle) = best?;
    let next = Move::Turn(hub, TAU / f64::from(count)).go(middle);
    Some(Spoke {
        hub,
        arms: (middle, next),
        count: usize::try_from(count).ok()?,
    })
}

impl Model {
    pub(crate) fn pockets(&self, form: &Form) -> Vec<P2> {
        let mut out = Vec::new();
        for net in 0..form.nets {
            let own = || form.bits.iter().filter(move |bit| bit.net == net);
            if own().any(|bit| matches!(bit.part, Part::Round(_))) {
                continue;
            }
            let area = Box2::around(own().flat_map(|bit| form.reach(bit)));
            let Some(at) = area.map(|area| area.low.mix(area.high, 0.5)) else {
                continue;
            };
            let held = |list: &[f64], value: f64| list.iter().any(|x| (x - value).abs() < CLOSE);
            let inner = form.area.is_some_and(|whole| {
                area.is_some_and(|own| own.low.to(own.high) < whole.low.to(whole.high) - CLOSE)
            });
            if inner && held(&self.xs, at.x) && held(&self.ys, at.y) {
                out.push(at);
            }
        }
        out
    }
}

#[derive(Default)]
struct Twins {
    places: HashMap<(i64, i64), Vec<usize>>,
}

#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "a place on a sheet is far inside the range"
)]
fn square(p: P2) -> (i64, i64) {
    let cell = |v: f64| (v / CELL).floor() as i64;
    (cell(p.x), cell(p.y))
}

fn spot(form: &Form, bit: &Bit) -> Option<P2> {
    match bit.part {
        Part::Round(at) => Some(form.rounds.get(at)?.at),
        Part::Edge(_) => Some(bit.middle),
    }
}

impl Twins {
    fn new(form: &Form) -> Self {
        let mut twins = Self::default();
        for (index, bit) in form.bits.iter().enumerate() {
            if let Some(p) = spot(form, bit) {
                twins.places.entry(square(p)).or_default().push(index);
            }
        }
        twins
    }

    fn of(&self, form: &Form, step: Move, index: usize) -> Option<usize> {
        let bit = form.bits.get(index)?;
        let middle = step.go(bit.middle);
        let ends = bit.ends.map(|(a, b)| (step.go(a), step.go(b)));
        let like = |index: &usize| {
            let other = form.bits.get(*index);
            other.is_some_and(|other| alike(form, step, (bit, middle, ends), other))
        };
        let (x, y) = square(step.go(spot(form, bit)?));
        let near = (x - 1..=x + 1).flat_map(|x| (y - 1..=y + 1).map(move |y| (x, y)));
        let near = near.filter_map(|place| self.places.get(&place));
        near.filter_map(|list| list.iter().copied().find(like))
            .min()
    }
}

fn alike(
    form: &Form,
    step: Move,
    (bit, middle, ends): (&Bit, P2, Option<(P2, P2)>),
    other: &Bit,
) -> bool {
    let near = |a: P2, b: P2| a.to(b) < 2.0 * CLOSE;
    match (bit.part, other.part) {
        (Part::Edge(_), Part::Edge(_)) => {}
        (Part::Round(a), Part::Round(b)) => {
            let same = form.rounds.get(a).zip(form.rounds.get(b));
            if !same.is_some_and(|(a, b)| (a.r - b.r).abs() < CLOSE && near(step.go(a.at), b.at)) {
                return false;
            }
            if bit.ends.is_none() {
                return other.ends.is_none();
            }
        }
        _ => return false,
    }
    match (ends, other.ends) {
        (Some((a, b)), Some((c, d))) => {
            near(middle, other.middle) && ((near(a, c) && near(b, d)) || (near(a, d) && near(b, c)))
        }
        (None, None) => near(middle, other.middle),
        _ => false,
    }
}
