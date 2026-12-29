use std::f64::consts::{FRAC_PI_2, PI, TAU};

use crate::layout::marks::spread::Desk;
use crate::layout::marks::spread::cross::crossed;

fn concentric(at: P2, rule: &Rule) -> bool {
    (at.to(rule.a) - at.to(rule.b)).abs() < 1e-3
}
pub(crate) use crate::layout::check::clash::{Plate, Rule};
pub(crate) use crate::ink::flat::{Box2, Ink, P2};
pub(crate) use crate::ink::paper::{Anchor, Item, Lead, Words, wide};
use crate::layout::marks::ask::Look;
use crate::layout::marks::item::{Given, Shape};
use crate::layout::marks::measure::times;
use crate::layout::marks::pick;
use crate::layout::marks::pick::Pick;

const FAR: f64 = 20.0;
const CLEAR: f64 = PI / 6.0;

struct Aim<'p> {
    hub: P2,
    size: f64,
    turn: f64,
    whole: bool,
    label: &'p str,
    width: f64,
    pick: &'p Pick,
}

type Seat = (P2, f64, Vec<(f64, f64)>);

impl Desk<'_> {
    fn clear(&self, at: P2, tip: P2) -> bool {
        let line = Rule {
            a: at,
            b: tip,
            ink: Ink::Dim,
        };
        let outlines = self.page.rules.iter();
        let mut outlines = outlines.filter(|rule| rule.ink == Ink::Outline);
        !outlines.any(|rule| !concentric(at, rule) && crossed(&line, rule))
    }

    fn close(&self, given: &Given) -> f64 {
        let Shape::Round { at, tip, look, .. } = given.shape else {
            return 0.0;
        };
        let way = at.way(tip);
        let turn = way.y.atan2(way.x);
        let own = self.rays.iter().filter(|ray| ray.0.to(at) < 0.02);
        let off = own.flat_map(|ray| {
            let back = if look == Look::Across { PI } else { 0.0 };
            [turn - ray.1, turn + back - ray.1]
        });
        let off = off.map(|off| {
            let off = off.rem_euclid(TAU);
            off.min(TAU - off)
        });
        let near = off.fold(CLEAR, f64::min);
        20.0 * (1.0 - near / CLEAR)
    }

    fn seats(&self, pick: &Pick) -> Vec<Seat> {
        let pick::Shape::Ring {
            at, r, ref arcs, ..
        } = pick.shape
        else {
            return Vec::new();
        };
        if pick.rounds.is_empty() {
            return vec![(at, r, arcs.clone())];
        }
        let rounds = pick.rounds.iter();
        rounds
            .filter_map(|index| self.form.rounds.get(*index))
            .map(|round| (round.at, round.r, round.arcs.clone()))
            .collect()
    }

    pub(crate) fn ring(&mut self, pick: &Pick) {
        let pick::Shape::Ring { whole, .. } = pick.shape else {
            return;
        };
        let label = pick.label.clone().unwrap_or_else(|| {
            let number = self.style.number(self.written, pick.value);
            format!("{}{}{number}", times(pick.count), pick.sign)
        });
        let label = pick.said(&label);
        let width = wide(&label, self.style.text);
        let mut found = Vec::new();
        for (at, r, arcs) in self.seats(pick) {
            for (from, sweep) in arcs {
                let mut aim = Aim {
                    hub: self.go(at),
                    size: r * self.scale,
                    turn: from,
                    whole,
                    label: &label,
                    width,
                    pick,
                };
                if let Some(toward) = pick.hold.toward {
                    let past = (toward - from).rem_euclid(TAU);
                    let over = (past - sweep).max(0.0);
                    let under = TAU - past;
                    aim.turn = if past <= sweep {
                        toward
                    } else if over < under {
                        from + sweep
                    } else {
                        from
                    };
                    let start = found.len();
                    self.aim(&aim, &mut found);
                    for (cost, _) in found.iter_mut().skip(start) {
                        *cost += 50.0 * over.min(under);
                    }
                    continue;
                }
                let steps = (1..=24_u32)
                    .find(|steps| f64::from(*steps) >= sweep / 0.26)
                    .unwrap_or(24)
                    .max(3);
                for step in 0..steps {
                    let share = (f64::from(step) + 0.5) / f64::from(steps);
                    aim.turn = sweep.mul_add(share, from);
                    let start = found.len();
                    self.aim(&aim, &mut found);
                    if let Some(side) = pick.hold.side {
                        let dir = P2::new(aim.turn.cos(), aim.turn.sin());
                        if dir.dot(side.way()) < 0.0 {
                            for (cost, _) in found.iter_mut().skip(start) {
                                *cost += 30.0;
                            }
                        }
                    }
                }
            }
        }
        for (cost, given) in &mut found {
            *cost += self.close(given);
        }
        if self.best(found)
            && let Some(Item::Radius(made)) = self.items.last()
        {
            let way = made.center.way(made.tip);
            let turn = way.y.atan2(way.x);
            let back = made.heads.len() > 1;
            let hub = made.center;
            self.rays.push((hub, turn));
            if back {
                self.rays.push((hub, turn + PI));
            }
        }
    }

    fn look(&self, aim: &Aim<'_>, (seen, tip): (bool, P2)) -> Look {
        if let Some(look) = aim.pick.hold.look {
            return look;
        }
        if aim.whole {
            return if 2.0 * aim.size >= 3.0 * self.style.arrow {
                Look::Across
            } else {
                Look::Leader
            };
        }
        let marked = |at: P2| self.go(at).to(aim.hub) < 0.02;
        let form = self.form;
        let mut held = form.rounds.iter().filter(|round| form.seat(round));
        if !seen {
            Look::Jogged
        } else if !held.any(|round| marked(round.at)) {
            Look::Leader
        } else if self.clear(aim.hub, tip) {
            Look::Centre
        } else {
            Look::Leader
        }
    }

    fn aim(&self, aim: &Aim<'_>, found: &mut Vec<(f64, Given)>) {
        let (hub, size, turn) = (aim.hub, aim.size, aim.turn);
        let way = P2::new(turn.cos(), turn.sin());
        let tip = hub.along(way, size);
        let seen = Box2 {
            low: self.area.low.shift(-FAR, -FAR),
            high: self.area.high.shift(FAR, FAR),
        }
        .holds(hub);
        let look = self.look(aim, (seen, tip));
        let square = turn.rem_euclid(FRAC_PI_2);
        let level = square.min(FRAC_PI_2 - square) < 0.1;
        let flat = 5.0 * (1.0 - (2.0 * square).sin());
        let base = flat
            + if level { 4.0 } else { 0.0 }
            + if look == Look::Leader && !aim.whole {
                8.0
            } else {
                0.0
            };
        let shape = |path: Vec<P2>| Shape::Round {
            at: hub,
            tip,
            whole: aim.whole,
            path,
            look,
        };
        let given = |path: Vec<P2>| {
            let mut out = self.given(shape(path), aim.label.to_owned(), aim.pick.value);
            out.layer.clone_from(&aim.pick.hold.layer);
            out
        };
        let (along, away) = aim.pick.hold.shift;
        let shelf = |knee: P2, side: f64| knee.shift(side * (aim.width + 2.0), 0.0);
        if look == Look::Jogged {
            let (back, across) = (P2::new(-way.x, -way.y), way.left());
            let k = (size / 20.0).min(1.0);
            let spot = |by: f64, off: f64| tip.along(back, by * k).along(across, off * k);
            let end = spot(17.0, 0.0).along(back, away).along(across, along);
            let side = if back.x < 0.0 { -1.0 } else { 1.0 };
            let path = vec![
                spot(8.0, 0.0),
                spot(9.0, 2.0),
                spot(11.0, -2.0),
                spot(12.0, 0.0),
                end,
                shelf(end, side),
            ];
            found.push((if level { 4.0 } else { 0.0 }, given(path)));
            return;
        }
        let side = if way.x < 0.0 { -1.0 } else { 1.0 };
        let inside = aim.pick.hold.inside;
        for by in [7.0, 10.0, 13.0, 16.0, 19.0, 22.0, 26.0, 30.0, 35.0] {
            if inside == Some(true) {
                break;
            }
            let knee = tip.along(way, by + away).along(way.left(), along);
            let given = given(vec![knee, shelf(knee, side)]);
            found.push((0.2f64.mul_add(by, base), given));
        }
        let room = 2.0f64.mul_add(self.style.arrow, aim.width + 2.0);
        if look == Look::Leader && !aim.whole && inside != Some(false) {
            for by in [7.0, 10.0, 13.0, 16.0, 19.0, 22.0] {
                if by > size * 0.9 && inside.is_none() {
                    break;
                }
                let knee = tip.along(way, -by - away).along(way.left(), along);
                let given = given(vec![knee, shelf(knee, -side)]);
                found.push((0.2f64.mul_add(by, base + 3.0), given));
            }
        }
        let fits = size > room && inside.is_none() && !self.style.upright;
        if look != Look::Leader && inside != Some(false) && (fits || inside == Some(true)) {
            let mut lean = turn;
            if lean.cos() < -1e-9 {
                lean += PI;
            }
            let up = P2::new(lean.cos(), lean.sin()).left();
            let mut given = given(Vec::new());
            let middle = hub.along(way, size / 2.0 + along);
            given.text = Some(middle.along(up, self.style.text / 2.0 + 1.0));
            given.turn = Some(lean);
            found.push((base + 1.0, given));
        }
    }

    pub(crate) fn lead(&mut self, pick: &Pick) {
        let pick::Shape::Lead { at, r, normal } = pick.shape else {
            return;
        };
        let label = pick.label.clone().unwrap_or_default();
        let width = wide(&label, self.style.text);
        let (hub, size) = (self.go(at), r * self.scale);
        let (along, away) = pick.hold.shift;
        let turns: Vec<f64> = match pick.hold.toward {
            Some(turn) => vec![turn],
            None => (0..24)
                .map(|step| (f64::from(step) + 0.5) * TAU / 24.0)
                .collect(),
        };
        let mut best: Option<(f64, [Item; 2])> = None;
        for turn in turns {
            let way = P2::new(turn.cos(), turn.sin());
            if pick.hold.toward.is_none() && normal.is_some_and(|up| up.dot(way).abs() < 0.3) {
                continue;
            }
            let side = if way.x < 0.0 { -1.0 } else { 1.0 };
            let tip = hub.along(way, size);
            for by in [9.0, 14.0, 20.0, 28.0, 38.0, 50.0, 64.0, 80.0] {
                let knee = tip.along(way, by + away).along(way.left(), along);
                let end = knee.shift(side * (width + 2.0), 0.0);
                let line = Item::Lead(Lead {
                    points: vec![tip, knee, end],
                    dot: false,
                    arrow: self.style.arrow,
                });
                let words = Words {
                    at: P2::new(f64::midpoint(knee.x, end.x), knee.y + 1.0),
                    text: label.clone(),
                    height: self.style.text,
                    turn: 0.0,
                    anchor: Anchor::Middle,
                    ink: Ink::Dim,
                };
                let air = self.page.crowd(&Plate::new(&words));
                let words = Item::Words(words);
                let cost = 0.2f64.mul_add(by, self.cost(&line) + self.cost(&words) + air);
                if best.as_ref().is_none_or(|known| cost < known.0 - 1e-9) {
                    best = Some((cost, [line, words]));
                }
            }
        }
        for item in best.into_iter().flat_map(|found| found.1) {
            self.page.add(&item);
            self.items.push(item);
        }
    }
}
