use std::f64::consts::{FRAC_PI_2, PI};

pub(crate) use crate::ink::flat::{P2, Path2};
use crate::layout::marks::bond::Model;
use crate::layout::marks::form::{CLOSE, Form, Round};
use crate::layout::marks::pick::{Pick, Shape};

struct Seat {
    at: P2,
    far: [f64; 4],
}

impl Seat {
    fn widen(&mut self, round: &Round) {
        let turns = [0.0, FRAC_PI_2, PI, 3.0 * FRAC_PI_2];
        for (far, turn) in self.far.iter_mut().zip(turns) {
            let own = if round.holds(turn, 1e-6) {
                round.r
            } else {
                0.0
            };
            *far = far.max(own);
        }
    }

    fn reach(&self, side: usize) -> f64 {
        self.far.get(side).copied().unwrap_or(0.0)
    }
}

pub(crate) fn lines(form: &Form, model: &Model, picks: &[Pick]) -> Vec<Path2> {
    let mut seats: Vec<Seat> = Vec::new();
    for round in form.rounds.iter().filter(|round| form.seat(round)) {
        match seats.iter_mut().find(|seat| seat.at.to(round.at) < CLOSE) {
            Some(seat) => seat.widen(round),
            None => {
                let mut seat = Seat {
                    at: round.at,
                    far: [0.0; 4],
                };
                seat.widen(round);
                seats.push(seat);
            }
        }
    }
    let mut out = Vec::new();
    let mut rings = Vec::new();
    for pick in picks.iter().filter(|pick| pick.rounds.is_empty()) {
        if let Shape::Ring { at, r, arcs, .. } = &pick.shape {
            rings.push((*at, *r));
            out.extend(arcs.iter().map(|(from, sweep)| Path2::Arc {
                center: *at,
                radius: *r,
                from: *from,
                sweep: *sweep,
            }));
        }
    }
    let mut turned: Vec<P2> = Vec::new();
    for (hub, ring) in &model.wheels {
        for round in ring.iter().filter_map(|index| form.rounds.get(*index)) {
            let far = hub.to(round.at);
            let held = rings
                .iter()
                .any(|(at, r)| at.to(*hub) < CLOSE && (far - r).abs() < CLOSE);
            let drawn = form
                .rounds
                .iter()
                .any(|other| other.at.to(*hub) < CLOSE && (far - other.r).abs() < CLOSE);
            if (held || drawn) && !turned.iter().any(|p| p.to(round.at) < CLOSE) {
                let way = hub.way(round.at);
                out.push(Path2::Line(
                    round.at.along(way, -round.r),
                    round.at.along(way, round.r),
                ));
                turned.push(round.at);
            }
        }
    }
    let free = |seat: &&Seat| !turned.iter().any(|p| p.to(seat.at) < CLOSE);
    let free: Vec<&Seat> = seats.iter().filter(free).collect();
    for seat in &free {
        for (side, across, up) in [(0, 1.0, 0.0), (1, 0.0, 1.0)] {
            let way = P2::new(across, up);
            let level = |p: P2| p.dot(way.left());
            let same = |other: &&&Seat| (level(other.at) - level(seat.at)).abs() < CLOSE;
            let (low, high) = free
                .iter()
                .filter(same)
                .fold((0.0, 0.0), |(low, high), other| {
                    let by = other.at.dot(way) - seat.at.dot(way);
                    let (ahead, back) = (other.reach(side), other.reach(side + 2));
                    (f64::min(low, by - back), f64::max(high, by + ahead))
                });
            if high - low > CLOSE {
                out.push(Path2::Line(
                    seat.at.along(way, low),
                    seat.at.along(way, high),
                ));
            }
        }
    }
    out.extend(model.axes.iter().map(|(a, b)| Path2::Line(*a, *b)));
    let slots = slots(form).into_iter();
    out.extend(slots.map(|(center, radius, (from, sweep))| Path2::Arc {
        center,
        radius,
        from,
        sweep,
    }));
    out
}

pub(crate) fn slots(form: &Form) -> Vec<(P2, f64, (f64, f64))> {
    let mut out = Vec::new();
    for (index, one) in form.rounds.iter().enumerate() {
        for two in form.rounds.iter().skip(index + 1) {
            if (one.r - two.r).abs() > CLOSE || one.full() || two.full() {
                continue;
            }
            for inner in form.rounds.iter().filter(|round| !round.full()) {
                let r = inner.r + one.r;
                let near = |p: P2| (inner.at.to(p) - r).abs() < CLOSE;
                let outer = |round: &Round| {
                    round.at.to(inner.at) < CLOSE && (round.r - r - one.r).abs() < CLOSE
                };
                if !near(one.at) || !near(two.at) || !form.rounds.iter().any(outer) {
                    continue;
                }
                for (from, sweep) in &inner.arcs {
                    let tip = |turn: f64| inner.at.polar(r, turn);
                    let (a, b) = (tip(*from), tip(from + sweep));
                    let ends = (a.to(one.at) < CLOSE && b.to(two.at) < CLOSE)
                        || (a.to(two.at) < CLOSE && b.to(one.at) < CLOSE);
                    if ends {
                        out.push((inner.at, r, (*from, *sweep)));
                    }
                }
            }
        }
    }
    out
}
