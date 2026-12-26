use std::f64::consts::{FRAC_PI_2, PI, TAU};

use super::{Pick, Plan, Shape, even, neat};
use crate::flat::P2;
use crate::marks::ask::Hold;
use crate::marks::bond::{ARM, Model, sum};
use crate::marks::form::CLOSE;

impl Plan<'_> {
    pub(super) fn rings(&mut self) {
        let form = self.form;
        let mut done: Vec<usize> = Vec::new();
        for (index, round) in form.rounds.iter().enumerate() {
            let name = self.model.alike.get(index).copied().unwrap_or(index);
            if done.contains(&name) {
                continue;
            }
            done.push(name);
            let own: Vec<usize> = (0..form.rounds.len())
                .filter(|other| self.model.alike.get(*other) == Some(&name))
                .collect();
            let counted = self.model.counted.get(index) == Some(&true);
            let wide = round.wide();
            let value = if wide { 2.0 * round.r } else { round.r };
            let long = round.r * round.swept() / self.size;
            let concentric =
                round.full()
                    && form.rounds.iter().enumerate().any(|(j, other)| {
                        j != index && other.full() && other.at.to(round.at) < CLOSE
                    });
            let base = if concentric {
                6.0
            } else if round.full() {
                10.0
            } else {
                12.0
            };
            let cost = 5.0f64.mul_add(-long.min(1.0), base) + neat(round.r * 2.0);
            let row = self.model.radius(index);
            let shape = Shape::Ring {
                at: round.at,
                r: round.r,
                arcs: round.arcs.clone(),
                whole: wide,
            };
            self.out.push(Pick {
                count: if counted { own.len() } else { 1 },
                rounds: own,
                cost,
                row,
                ..Pick::new(shape, value, Hold::default())
            });
        }
        for (hub, ring) in self.model.wheels.clone() {
            let held = form.rounds.iter().any(|round| round.at.to(hub) < CLOSE);
            let Some(first) = ring.first().and_then(|index| form.rounds.get(*index)) else {
                continue;
            };
            let r = first.at.to(hub);
            let drawn = form
                .rounds
                .iter()
                .any(|round| round.at.to(hub) < CLOSE && (round.r - r).abs() < CLOSE);
            if (!held && ring.len() == 4) || drawn || ring.len() < 3 {
                continue;
            }
            let way = hub.way(first.at);
            let row = sum(&[
                (1.0, &self.model.along(first.at, way)),
                (-1.0, &self.model.along(hub, way)),
            ]);
            let cost = if ring.len() == 4 { 58.0 } else { 18.0 };
            let shape = Shape::Ring {
                at: hub,
                r,
                arcs: vec![(0.0, TAU)],
                whole: true,
            };
            self.put(shape, 2.0 * r, cost + neat(2.0 * r), row);
        }
    }

    pub(super) fn rays(&mut self) {
        let form = self.form;
        let mut seats: Vec<(P2, Vec<P2>)> = Vec::new();
        for hub in form.rounds.iter().filter(|hub| form.seat(hub)) {
            if seats.iter().any(|seat| seat.0.to(hub.at) < CLOSE) {
                continue;
            }
            let mut tips: Vec<P2> = Vec::new();
            for other in form.rounds.iter().filter(|other| form.seat(other)) {
                let r = hub.at.to(other.at);
                if r > CLOSE && neat(r) < 50.0 && !tips.iter().any(|p| p.to(other.at) < CLOSE) {
                    tips.push(other.at);
                }
            }
            seats.push((hub.at, tips));
        }
        for (hub, tips) in seats {
            let turn = |p: &P2| (p.y - hub.y).atan2(p.x - hub.x).rem_euclid(TAU);
            let swing = |model: &Model, p: P2| {
                let (way, r) = (hub.way(p).left(), hub.to(p));
                sum(&[
                    (ARM / r, &model.along(p, way)),
                    (-ARM / r, &model.along(hub, way)),
                ])
            };
            for (index, p) in tips.iter().enumerate() {
                let r = hub.to(*p);
                let square = (p.x - hub.x).abs() < CLOSE || (p.y - hub.y).abs() < CLOSE;
                let rough = neat((p.x - hub.x).abs()).max(neat((p.y - hub.y).abs()));
                if !square {
                    let way = hub.way(*p);
                    let row = sum(&[
                        (1.0, &self.model.along(*p, way)),
                        (-1.0, &self.model.along(hub, way)),
                    ]);
                    let cost = if rough > 50.0 { 45.0 } else { 150.0 };
                    let shape = Shape::Slant { a: hub, b: *p, way };
                    self.put(shape, r, cost + neat(r), row);
                    let quarter = (turn(p) / FRAC_PI_2).floor() * FRAC_PI_2;
                    for axis in [quarter, quarter + FRAC_PI_2] {
                        let sweep = (turn(p) - axis).abs();
                        let row = swing(&self.model, *p);
                        let level = (axis / PI - (axis / PI).round()).abs() < 1e-9;
                        let cost = if rough > 50.0 { 70.0 } else { 160.0 };
                        let cost = cost + even(sweep) + if level { 0.0 } else { 4.0 };
                        let start = hub.polar(r, axis);
                        let shape = Shape::Angle {
                            at: hub,
                            arms: (start, *p),
                            starts: (0.0, r),
                            ray: true,
                        };
                        self.put(shape, sweep.to_degrees(), cost + 8.0 * sweep, row);
                    }
                }
                for q in tips.iter().skip(index + 1) {
                    let even_r = (hub.to(*q) - r).abs() < CLOSE;
                    let sweep = (turn(q) - turn(p)).rem_euclid(TAU);
                    let (from, to, sweep) = if sweep > PI {
                        (*q, *p, TAU - sweep)
                    } else {
                        (*p, *q, sweep)
                    };
                    if !even_r || sweep > PI - 0.01 || sweep < 0.02 {
                        continue;
                    }
                    let row = sum(&[
                        (1.0, &swing(&self.model, to)),
                        (-1.0, &swing(&self.model, from)),
                    ]);
                    let cost = if rough > 50.0 { 72.0 } else { 160.0 };
                    let shape = Shape::Angle {
                        at: hub,
                        arms: (from, to),
                        starts: (r, r),
                        ray: true,
                    };
                    self.put(
                        shape,
                        sweep.to_degrees(),
                        cost + even(sweep) + 8.0 * sweep,
                        row,
                    );
                }
            }
        }
    }
}
