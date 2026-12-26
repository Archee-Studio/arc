mod ring;
mod row;
mod seat;

use std::f64::consts::{PI, TAU};

use arc_design::Node;

use super::ask::{Asked, asked};
use super::avoid::tight;
use super::feature::Seen;
use super::form::Form;
use super::item::{Given, Shape};
use super::pick::{self, Choice, Input, Pick};
use super::place::Frame;
use super::say::Written;
use super::style::Style;
use crate::clash::{Page, Plate, Rule};
use crate::flat::{Box2, Ink, P2, Path2, Stroke};
use crate::paper::{Anchor, Dim, Item, Words, wide};

const HUG: f64 = 2.5;
const TOUCH: f64 = 0.3;
const REACH: f64 = 60.0;
const BAR: u32 = 11;

#[derive(Debug)]
pub(crate) struct Sketch {
    pub(crate) form: Form,
    pub(crate) choice: Choice,
}

struct Desk<'d> {
    frame: Frame,
    scale: f64,
    area: Box2,
    form: &'d Form,
    written: &'d Written,
    style: Style,
    page: Page,
    lanes: [Vec<Vec<(f64, f64)>>; 4],
    items: Vec<Item>,
    bases: Vec<P2>,
    rays: Vec<(P2, f64)>,
}

fn crossed(one: &Rule, two: &Rule) -> bool {
    let (p, q) = (
        P2::new(one.b.x - one.a.x, one.b.y - one.a.y),
        P2::new(two.b.x - two.a.x, two.b.y - two.a.y),
    );
    let det = p.x.mul_add(q.y, -(p.y * q.x));
    if det.abs() < 1e-9 {
        return false;
    }
    let by = P2::new(two.a.x - one.a.x, two.a.y - one.a.y);
    let s = by.x.mul_add(q.y, -(by.y * q.x)) / det;
    let t = by.x.mul_add(p.y, -(by.y * p.x)) / det;
    let edge = 0.3 / one.a.to(one.b).max(0.6);
    s > edge && s < 1.0 - edge && (0.0..=1.0).contains(&t)
}

impl Desk<'_> {
    fn go(&self, p: P2) -> P2 {
        P2::new(p.x * self.scale, p.y * self.scale)
    }

    fn given(&self, shape: Shape, label: String, value: f64) -> Given {
        Given {
            shape,
            label,
            value,
            text: None,
            turn: None,
            out: None,
            ends: None,
            past: 1.5,
            height: self.style.text,
            arrow: self.style.arrow,
            layer: None,
        }
    }

    fn cost(&self, item: &Item) -> f64 {
        let mut own = Page::default();
        own.add(item);
        let mut sum = 0.0;
        for plate in &own.plates {
            sum += self.page.cost(plate);
        }
        for rule in &own.rules {
            for plate in &self.page.plates {
                if plate.span(rule, 0.0).is_some() {
                    sum += 12.0;
                }
            }
            for other in &self.page.rules {
                if crossed(rule, other) {
                    sum += match other.ink {
                        Ink::Outline | Ink::Hidden => 1.0,
                        Ink::Dim => 4.0,
                        _ => 0.2,
                    };
                }
            }
        }
        sum
    }

    fn best(&mut self, found: Vec<(f64, Given)>) -> bool {
        let found = found.into_iter().map(|(base, given)| {
            let item = given.item(&self.frame);
            (base + self.cost(&item), item)
        });
        let Some((_, item)) = found.reduce(|a, b| if b.0 < a.0 - 1e-9 { b } else { a }) else {
            return false;
        };
        self.page.add(&item);
        self.items.push(item);
        true
    }

    fn label(&self, pick: &Pick) -> String {
        let number = || {
            format!(
                "{}{}",
                pick.sign,
                self.style.number(self.written, pick.value)
            )
        };
        pick.said(&pick.label.clone().unwrap_or_else(number))
    }

    fn slide(&self, given: &mut Given, pick: &Pick, (p, q): (P2, P2), way: P2) {
        if self.style.upright {
            given.turn = Some(0.0);
        }
        let along = pick.hold.shift.0;
        if along.abs() < 1e-9 {
            return;
        }
        let mut up = way.left();
        if up.y < -1e-9 || (up.y.abs() <= 1e-9 && up.x > 0.0) {
            up = P2::new(-up.x, -up.y);
        }
        let usual = p.mix(q, 0.5).along(up, self.style.text / 2.0 + 1.0);
        given.text = Some(given.text.unwrap_or(usual).along(way, along));
    }

    fn ordinate(
        &mut self,
        pick: &Pick,
        base: (P2, f64),
        own: (P2, f64),
        (upright, far): (bool, bool),
    ) {
        let level = self.level((upright, far), 0, pick.hold.shift.1);
        let out = if far { 1.0 } else { -1.0 };
        for ((p, gap), value) in [(base, 0.0), (own, pick.value)] {
            let p = self.go(p);
            let (end, turn) = if upright {
                (P2::new(level, p.y), 0.0)
            } else {
                (P2::new(p.x, level), PI / 2.0)
            };
            if self.bases.iter().any(|known| known.to(end) < 0.01) {
                continue;
            }
            self.bases.push(end);
            let way = p.way(end);
            let start = p.along(way, gap.max(0.0) * self.scale + 1.0);
            let words = Words {
                at: end.along(way, 1.0).along(
                    P2::new(turn.cos(), turn.sin()).left(),
                    -self.style.text / 2.0,
                ),
                text: self.style.number(self.written, value),
                height: self.style.text,
                turn,
                anchor: if out > 0.0 {
                    Anchor::Left
                } else {
                    Anchor::Right
                },
                ink: Ink::Dim,
            };
            let line = Stroke {
                ink: Ink::Dim,
                path: Path2::Line(start, end),
            };
            for item in [Item::Stroke(line), Item::Words(words)] {
                self.page.add(&item);
                self.items.push(item);
            }
        }
    }

    fn hugs(&self, (p, q): (P2, P2)) -> bool {
        let way = p.way(q);
        let off = |at: P2| P2::new(at.x - p.x, at.y - p.y);
        self.page.rules.iter().any(|rule| {
            let (a, b) = (off(rule.a), off(rule.b));
            let (s, t) = (a.dot(way), b.dot(way));
            let beside = |at: P2| at.dot(way.left()).abs() < HUG;
            let over = s.max(t).min(p.to(q)) - s.min(t).max(0.0);
            rule.ink == Ink::Outline && beside(a) && beside(b) && over > HUG
        })
    }

    fn stands(&self, ends: (P2, P2)) -> bool {
        let on = |p: P2| {
            self.page.rules.iter().any(|rule| {
                let way = rule.a.way(rule.b);
                let by = P2::new(p.x - rule.a.x, p.y - rule.a.y).dot(way);
                let foot = rule.a.along(way, by.clamp(0.0, rule.a.to(rule.b)));
                rule.ink == Ink::Outline && foot.to(p) < TOUCH
            })
        };
        on(ends.0) && on(ends.1)
    }

    fn struck(&self, dim: &Dim) -> f64 {
        let plate = Plate::new(&dim.words());
        let mut edges = self
            .page
            .rules
            .iter()
            .filter(|rule| rule.ink == Ink::Outline);
        if edges.any(|rule| plate.span(rule, -0.4).is_some()) {
            20.0
        } else {
            0.0
        }
    }

    fn bar(&mut self, pick: &Pick, (a, b): (P2, P2), places: &[(f64, f64)]) {
        let way = a.way(b);
        let up = way.left();
        let label = self.label(pick);
        let width = wide(&label, self.style.text);
        let free = 0.5f64.mul_add(a.to(b) - width, -0.5);
        let out = 0.5f64.mul_add(a.to(b) + width, 2.0f64.mul_add(self.style.arrow, 1.0));
        let mut slides = Vec::new();
        for step in 0..=8_u32 {
            let share = f64::from(step) / 8.0;
            if free > 0.0 {
                let cost = if step == 0 { 0.0 } else { 0.5 + share };
                slides.extend([(share * free, cost), (-share * free, cost)]);
            }
            let (by, cost) = (REACH * share, 6.0f64.mul_add(share, 6.0));
            slides.extend([(out + by, cost), (-out - by, cost)]);
        }
        let mut found = Vec::new();
        let dims: Vec<Dim> = self
            .items
            .iter()
            .filter_map(|item| match item {
                Item::Dim(dim) => Some(dim.clone()),
                _ => None,
            })
            .collect();
        for (by, far) in places {
            let (p, q) = (a.along(up, *by), b.along(up, *by));
            let hug = if self.hugs((p, q)) { 12.0 } else { 0.0 };
            let loose = if self.stands((p, q)) { 0.0 } else { 60.0 };
            for (slide, base) in &slides {
                let shape = Shape::Length {
                    ends: (p, q),
                    starts: (p, q),
                    way,
                    line: p,
                };
                let mut given = self.given(shape, label.clone(), pick.value);
                given.layer.clone_from(&pick.hold.layer);
                let mut high = up;
                if high.y < -1e-9 || (high.y.abs() <= 1e-9 && high.x > 0.0) {
                    high = P2::new(-up.x, -up.y);
                }
                let rise = self.style.text / 2.0 + 1.0;
                given.text = Some(p.mix(q, 0.5).along(way, *slide).along(high, rise));
                self.slide(&mut given, pick, (p, q), way);
                let near = match given.item(&self.frame) {
                    Item::Dim(dim) => {
                        let air = self.page.crowd(&Plate::new(&dim.words()));
                        self.struck(&dim) + 2.0f64.mul_add(tight(&dim, &dims), air)
                    }
                    _ => 0.0,
                };
                found.push((near + far + hug + loose + base, given));
            }
        }
        self.best(found);
    }

    fn slant(&mut self, pick: &Pick) {
        let pick::Shape::Slant { a, b, way } = pick.shape else {
            return;
        };
        let hold = &pick.hold;
        let fixed = hold.row.is_some() || hold.side.is_some();
        let upright = way.x.abs() < 1e-6;
        let matches_side = hold.side.is_none_or(|side| side.upright() == upright);
        if fixed && matches_side && (upright || way.y.abs() < 1e-6) {
            let (p, q) = if (upright && b.y < a.y) || (!upright && b.x < a.x) {
                (b, a)
            } else {
                (a, b)
            };
            let far = hold.side.is_none_or(|side| {
                let d = side.way();
                if upright { d.x > 0.0 } else { d.y > 0.0 }
            });
            let mut along = pick.clone();
            along.shape = pick::Shape::Along {
                a: p,
                b: q,
                gaps: (0.0, 0.0),
                upright,
                far,
            };
            self.length(&along);
            return;
        }
        let (a, b) = (self.go(a), self.go(b));
        if let Some(run) = pick.run.filter(|_| !fixed) {
            let ends = if b.dot(way) < a.dot(way) {
                (b, a)
            } else {
                (a, b)
            };
            let away = hold.shift.1;
            let long = run * self.scale;
            let held = away.abs() > 1e-9;
            let later = if held { 20.0 } else { 0.0 };
            let place = |step: u32| {
                let part = 0.04 * f64::from(step);
                [part, -part].map(|part| (part * long, 4.0f64.mul_add(part.abs(), later)))
            };
            let mut places: Vec<(f64, f64)> = (0..=BAR).flat_map(place).collect();
            if held {
                let by = self.style.gap + away;
                places.extend([(by, 0.0), (-by, 0.0)]);
            }
            self.bar(pick, ends, &places);
            return;
        }
        let way = if b.dot(way) < a.dot(way) {
            P2::new(-way.x, -way.y)
        } else {
            way
        };
        let label = self.label(pick);
        let up = way.left();
        let over = P2::new(b.x - a.x, b.y - a.y).dot(up);
        let mut found = Vec::new();
        let rows = [0.0, 0.5, 1.0, 1.5, 2.0, 3.0];
        for (step, row) in rows.iter().enumerate() {
            let by = match pick.hold.row {
                Some(_) if step > 0 => break,
                Some(row) => (1..row).fold(self.style.gap, |sum, _| sum + self.style.pitch),
                None => self.style.pitch.mul_add(*row, self.style.gap),
            };
            for sign in [1.0, -1.0] {
                let facing = P2::new(up.x * sign, up.y * sign);
                if pick
                    .hold
                    .side
                    .is_some_and(|side| facing.dot(side.way()) < 0.0)
                {
                    continue;
                }
                let edge = if sign > 0.0 {
                    over.max(0.0)
                } else {
                    over.min(0.0)
                };
                let line = a.along(up, sign.mul_add(by + pick.hold.shift.1, edge));
                let shape = Shape::Length {
                    ends: (a, b),
                    starts: (a, b),
                    way,
                    line,
                };
                let mut given = self.given(shape, label.clone(), pick.value);
                given.layer.clone_from(&pick.hold.layer);
                let end = line.along(way, P2::new(b.x - a.x, b.y - a.y).dot(way));
                self.slide(&mut given, pick, (line, end), way);
                found.push((0.4 * by, given));
            }
        }
        self.best(found);
    }

    fn angle(&mut self, pick: &Pick) {
        let pick::Shape::Angle {
            at,
            arms,
            starts,
            ray,
        } = pick.shape
        else {
            return;
        };
        let turn = |p: P2| (p.y - at.y).atan2(p.x - at.x);
        let (a, b) = (turn(arms.0), turn(arms.1));
        let ahead = (b - a).rem_euclid(TAU);
        let bow = pick.sign == pick::ARC;
        let (from, sweep, starts) = if bow || ahead < PI {
            (a, ahead, starts)
        } else {
            (b, TAU - ahead, (starts.1, starts.0))
        };
        let hub = self.go(at);
        let number = self.style.number(self.written, pick.value);
        let unit = if bow { "" } else { "\u{b0}" };
        let times = super::measure::times(pick.count);
        let label = pick.said(&format!("{times}{number}{unit}"));
        let mut found = Vec::new();
        let long = starts.0.max(starts.1) * self.scale;
        let usual = if bow {
            vec![long + 8.0, long + 15.0, long + 22.0, long + 30.0]
        } else {
            vec![10.0, 14.0, 18.0, 23.0, 29.0, 36.0, long + 8.0, long + 15.0]
        };
        let held = pick
            .hold
            .row
            .map(|row| (1..row).fold(self.style.gap, |sum, _| sum + self.style.pitch));
        let rows = held.map_or(usual, |r| vec![if bow { long + r } else { r }]);
        for r in rows {
            let r = (r + pick.hold.shift.1).max(2.0);
            let start = |start: f64, turn: f64| {
                let start = start * self.scale;
                let by = if start < r {
                    start
                } else if ray {
                    0.0
                } else {
                    r
                };
                hub.polar(by, turn)
            };
            let shape = Shape::Angle {
                at: hub,
                from,
                sweep,
                r,
                starts: (start(starts.0, from), start(starts.1, from + sweep)),
                long: bow.then_some(pick.value),
            };
            let mut given = self.given(shape, label.clone(), pick.value);
            given.layer.clone_from(&pick.hold.layer);
            let tight = if r * sweep < 12.0 { 6.0 } else { 0.0 };
            found.push((0.15f64.mul_add(r, tight), given));
        }
        self.best(found);
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Scene<'s> {
    pub(crate) root: &'s Node,
    pub(crate) frame: Frame,
    pub(crate) name: &'s str,
    pub(crate) first: bool,
    pub(crate) many: bool,
}

pub(crate) fn reading_with(
    scene: &Scene<'_>,
    form: Form,
    wrong: &mut Vec<String>,
) -> (Form, Asked) {
    let seen = Seen {
        root: scene.root,
        frame: scene.frame,
        form: &form,
        home: "",
    };
    let count = if scene.many { 1 } else { usize::MAX };
    let asked = asked(&seen, (scene.name, scene.first), count, wrong);
    (form, asked)
}

pub(crate) fn shifted(name: &str, by: f64, strokes: &[Stroke]) -> Input {
    Input {
        name: name.to_owned(),
        by,
        form: Form::read(strokes),
    }
}

pub(crate) fn spots_with(
    root: &Node,
    frame: Frame,
    form: &Form,
    names: &[&str],
) -> Vec<Result<Vec<P2>, String>> {
    let seen = Seen {
        root,
        frame,
        form,
        home: "",
    };
    let middles = |name: &&str| {
        let found = seen.find(name)?;
        Ok(found.iter().map(super::feature::Feature::middle).collect())
    };
    names.iter().map(middles).collect()
}

pub(crate) fn spots(
    root: &Node,
    frame: Frame,
    strokes: &[Stroke],
    names: &[&str],
) -> Vec<Result<Vec<P2>, String>> {
    let form = Form::read(strokes);
    spots_with(root, frame, &form, names)
}

impl Sketch {
    pub(crate) fn new(
        (form, asked): (Form, Asked),
        solid: &dyn Fn(P2) -> bool,
        (faced, auto): (bool, bool),
        inputs: &[Input],
    ) -> Option<Self> {
        if !faced && asked.picks.is_empty() {
            return None;
        }
        let choice = if !faced && !auto {
            Choice {
                picks: asked.picks,
                ..Choice::default()
            }
        } else {
            pick::choose(&form, solid, (asked, auto), inputs)
        };
        Some(Self { form, choice })
    }

    pub(crate) fn gives(&self, value: f64) -> bool {
        let picks = self.choice.picks.iter();
        picks
            .into_iter()
            .any(|pick| pick.hold.asked && (pick.value - value).abs() < 1e-3)
    }

    pub(crate) fn name(&mut self, at: P2, r: f64, label: &str) -> bool {
        let label = label.split_once("x ").map_or(label, |(_, rest)| rest);
        let form = &self.form;
        let own = |pick: &&mut Pick| {
            let rounds = pick.rounds.iter();
            let mut rounds = rounds.filter_map(|index| form.rounds.get(*index));
            rounds.any(|round| round.at.to(at) < 0.02 && (round.r - r).abs() < 0.02)
        };
        let found = self.choice.picks.iter_mut().find(own);
        found.is_some_and(|pick| {
            let count = super::measure::times(pick.count);
            pick.label = Some(format!("{count}{label}"));
            true
        })
    }

    pub(crate) fn drop(&mut self, at: P2) {
        let form = &self.form;
        self.choice.picks.retain(|pick| {
            let rounds = pick.rounds.iter();
            let mut rounds = rounds.filter_map(|index| form.rounds.get(*index));
            !rounds.any(|round| round.full() && round.at.to(at) < round.r + 0.02)
        });
    }

    pub(crate) fn spread(
        &self,
        frame: &Frame,
        style: Style,
        written: &Written,
        others: &[Item],
    ) -> Vec<Item> {
        let Some(area) = self.form.area else {
            return Vec::new();
        };
        let mut desk = Desk {
            frame: Frame {
                camera: frame.camera,
                scale: 1.0,
                turn: 0.0,
            },
            scale: frame.scale,
            area,
            form: &self.form,
            written,
            style,
            page: Page::default(),
            lanes: Default::default(),
            items: Vec::new(),
            bases: Vec::new(),
            rays: Vec::new(),
        };
        desk.area = Box2 {
            low: desk.go(area.low),
            high: desk.go(area.high),
        };
        for item in others {
            desk.page.add(item);
        }
        desk.page.guard_sections(others);
        let mut picks: Vec<&Pick> = self.choice.picks.iter().collect();
        picks.sort_by(|a, b| {
            let free = |pick: &Pick| pick.hold.row.is_none();
            free(a).cmp(&free(b)).then(a.value.total_cmp(&b.value))
        });
        let mut rows = Vec::new();
        for pick in &picks {
            rows.extend(desk.length(pick).map(|row| (*pick, row)));
        }
        for (pick, row) in rows {
            desk.mend(pick, row, others);
        }
        for pick in &picks {
            desk.slant(pick);
            desk.angle(pick);
        }
        for pick in &picks {
            desk.ring(pick);
            desk.lead(pick);
        }
        desk.items
    }
}
