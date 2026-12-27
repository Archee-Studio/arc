mod near;
pub(crate) mod slot;
mod trim;
pub(super) use near::{LOCAL, only_side, outer_span};
use trim::{in_hatch, met, spill, thread_label};

use std::f64::consts::FRAC_PI_2;

use arc_solid::{Box3, V3};

use super::Size;
use super::avoid::{avoid, compact, tight};
use super::fan;
use super::lane::{Choice, Lanes, Side, best, clear, depth};
use super::tidy::tidy;
use crate::camera::Camera;
use crate::clash::Page;
use crate::flat::{Box2, Ink, P2, Path2, Stroke};
use crate::paper::{Dim, Item, TEXT, wide};

const FAR: f64 = 20.0;
const NEAR: f64 = 6.0;
const HAIR: f64 = 0.03;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Frame {
    pub(crate) camera: Camera,
    pub(crate) scale: f64,
    pub(crate) turn: f64,
}

impl Frame {
    pub(crate) fn flat(&self, p: V3) -> P2 {
        let p = self.camera.flat(p);
        let (sin, cos) = self.turn.sin_cos();
        P2::new(
            self.scale * p.x.mul_add(cos, -(p.y * sin)),
            self.scale * p.x.mul_add(sin, p.y * cos),
        )
    }

    pub(crate) fn path(&self, path: &Path2) -> Path2 {
        path.moved(self.scale, self.turn, P2::default())
    }

    pub(crate) fn strokes(&self, strokes: &[Stroke]) -> Vec<Stroke> {
        let turned = strokes.iter().map(|stroke| Stroke {
            ink: stroke.ink,
            path: self.path(&stroke.path),
        });
        turned.collect()
    }

    fn boxed(&self, b: &Box3) -> Box2 {
        let low = self.flat(b.low);
        Box2::around(b.corners().map(|p| self.flat(p))).unwrap_or(Box2 { low, high: low })
    }
}

pub(crate) fn crosses(size: &Size, x: f64) -> bool {
    matches!(size, Size::Span { around, .. } if around.low.x < x && around.high.x > x)
}

pub(crate) fn apart(one: &Size, two: &Size) -> bool {
    let slice = |size: &Size| match size {
        Size::Span {
            around, cut: true, ..
        } => Some((around.low.x, around.high.x)),
        _ => None,
    };
    let pair = slice(one).zip(slice(two));
    pair.is_some_and(|(one, two)| one.1 <= two.0 || two.1 <= one.0)
}

pub(crate) fn shows(size: &Size, camera: &Camera, view: &str) -> u8 {
    let section = view.starts_with("section") || view == "half";
    match size {
        Size::Span { a, b, base, .. } => {
            let flat = camera.flat(*a).to(camera.flat(*b));
            if flat < 0.999 * (*b - *a).size() {
                0
            } else if section {
                1
            } else {
                2 + base.faces(camera.toward)
            }
        }
        Size::Angle { center, arms, .. } => {
            let normal = (arms.0 - *center).cross(arms.1 - *center).unit();
            let flat = camera.flat(*center).to(camera.flat(arms.0));
            let seen = normal.size() < 0.5 || normal.dot(camera.toward).abs() > 0.999;
            if seen && flat > 0.999 { 3 } else { 0 }
        }
        Size::Round { from, to, hole, .. } => {
            let along = (*to - *from).unit().dot(camera.toward).abs();
            let end_on = along > 0.999;
            let side_on = along < 1e-3;
            match (hole, end_on, side_on) {
                (true, true, _) | (false, _, true) => 3,
                (true, _, true) if section => 2,
                (_, true, _) | (_, _, true) => 1,
                _ => 0,
            }
        }
        Size::Note { normal, .. } => {
            if normal.size() < 0.5 || normal.dot(camera.toward).abs() > 0.999 {
                2
            } else {
                0
            }
        }
    }
}

pub(super) type Call = (Vec<(P2, f64)>, String);

pub(super) struct Board<'f> {
    others: &'f [Item],
    solid: Page,
    spots: Vec<P2>,
    frame: &'f Frame,
    pub(super) area: Box2,
    pub(super) row: f64,
    below: Lanes,
    pub(super) above: Lanes,
    beside: Lanes,
    before: Lanes,
    used: Vec<(P2, f64)>,
    pub(super) notes: Vec<Call>,
    pub(super) items: Vec<Item>,
    stated: Vec<bool>,
    moves: Vec<(usize, P2, f64, f64)>,
    done: Vec<(String, f64, f64, f64)>,
    seats: Vec<(String, (P2, P2))>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Pin {
    Edge,
    Keep,
}

impl Board<'_> {
    fn fresh(&mut self, label: &str, a: P2, b: P2) -> bool {
        let angle = (b.y - a.y).atan2(b.x - a.x);
        let way = P2::new(angle.cos().abs(), angle.sin().abs());
        let (s, t) = (a.dot(way), b.dot(way));
        let key = (label.to_owned(), s.min(t), s.max(t), way.x);
        let plain = |label: &str| label.replace(',', ".").parse::<f64>().is_ok();
        let hair = HAIR * self.frame.scale;
        let same = |known: &(String, f64, f64, f64)| {
            let near = if known.0 == key.0 { 0.05 } else { hair };
            (known.0 == key.0 || plain(&known.0) && plain(label))
                && (known.1 - key.1).abs() < near
                && (known.2 - key.2).abs() < near
                && (known.3 - key.3).abs() < 1e-6
        };
        if self.done.iter().any(same) {
            return false;
        }
        self.done.push(key);
        true
    }

    fn linear(
        &mut self,
        (a, b): (P2, P2),
        around: Box2,
        label: &str,
        (value, stated, steer): (f64, bool, Option<crate::steer::Side>),
    ) {
        if self.fresh(label, a, b) {
            let forced = near::lane_for((a, b), steer);
            let only = forced.or_else(|| near::linear_side((a, b), around, self.area, NEAR));
            let mut local = near::choices((a, b), around, self.area, self.row, label, value);
            if let Some(side) = forced {
                local.retain(|choice| choice.side == side);
            }
            for choice in &mut local {
                crate::anchor::pin_dim(&mut choice.dim, &self.spots, around, (a, b));
            }
            self.stack(
                (a, b),
                (around, only),
                local,
                label,
                value,
                (Pin::Edge, stated, steer),
            );
        }
    }

    fn stack(
        &mut self,
        (a, b): (P2, P2),
        (around, only): (Box2, Option<Side>),
        mut choices: Vec<Choice>,
        label: &str,
        value: f64,
        (pin, stated, steer): (Pin, bool, Option<crate::steer::Side>),
    ) {
        let dim = |a: P2, b: P2, line: P2, turn: f64| Dim {
            a,
            b,
            line,
            turn,
            label: label.to_owned(),
            value,
            bare: false,
            slide: 0.0,
            spot: None,
            layer: None,
        };
        let flat = (a.y - b.y).abs() < 1e-6;
        if !flat && (a.x - b.x).abs() > 1e-6 {
            let turn = (b.y - a.y).atan2(b.x - a.x);
            let middle = self.area.low.mix(self.area.high, 0.5);
            let way = a.way(b).left();
            let out = P2::new(a.x - middle.x, a.y - middle.y).dot(way) < 0.0;
            let known: Vec<Dim> = self
                .items
                .iter()
                .filter_map(|item| match item {
                    Item::Dim(dim) => Some(dim.clone()),
                    _ => None,
                })
                .collect();
            let mut choices = Vec::new();
            for (side, sign) in [(Side::Beside, 1.0), (Side::Before, -1.0)] {
                for index in 0..6 {
                    let dim = dim(a, b, a.along(way, sign * depth(index, self.row)), turn);
                    if index == 5 || tight(&dim, &known) < 1.0 {
                        choices.push(Choice { side, index, dim });
                    }
                }
            }
            let usual = if out { Side::Before } else { Side::Beside };
            let choice = best(choices, usual, (&self.items, self.others), &self.solid);
            if let Some(choice) = choice {
                self.items.push(Item::Dim(choice.dim));
                self.stated.push(stated);
            }
            return;
        }
        let area = self.area;
        let (low, high) = if flat {
            (a.x.min(b.x), a.x.max(b.x))
        } else {
            (a.y.min(b.y), a.y.max(b.y))
        };
        let room = high + spill(label, high - low);
        let (usual, other) = near::usual_side(
            (a, b),
            around,
            area,
            (self.before.count(), self.beside.count()),
            (FAR, NEAR),
        );
        let row = self.row;
        let place = |side: Side, index: usize, spots: &[P2]| {
            let far = depth(index, row);
            let (from, line) = match side {
                Side::Above => (around.high.y, area.high.y + far),
                Side::Below => (around.low.y, area.low.y - far),
                Side::Before => (around.low.x, area.low.x - far),
                Side::Beside => (around.high.x, area.high.x + far),
            };
            let spot = |along: f64, deep: f64| {
                if flat {
                    P2::new(along, deep)
                } else {
                    P2::new(deep, along)
                }
            };
            let turn = if flat { 0.0 } else { FRAC_PI_2 };
            let mut dim = dim(spot(low, from), spot(high, from), spot(low, line), turn);
            if pin == Pin::Edge {
                crate::anchor::pin_dim(&mut dim, spots, around, (a, b));
            }
            Choice { side, index, dim }
        };
        let usual = only.unwrap_or(usual);
        let held = near::lane_for((a, b), steer).is_some();
        let picked = (!choices.is_empty())
            .then(|| clear(&choices, usual, (&self.items, self.others), &self.solid))
            .flatten();
        let picked = picked.or_else(|| {
            let sides = if only.is_some() {
                [Some(usual), None]
            } else {
                [Some(usual), Some(other)]
            };
            let open = |side: Side| -> Vec<Choice> {
                let rows = self.lane(side).spots(low, room);
                rows.map(|index| place(side, index, &self.spots)).collect()
            };
            choices.extend(sides.into_iter().flatten().flat_map(open));
            let given = (self.items.as_slice(), self.others);
            if only.is_some() && !held && clear(&choices, usual, given, &self.solid).is_none() {
                choices.extend(open(usual.across()));
            }
            best(choices, usual, given, &self.solid)
        });
        if let Some(mut choice) = picked {
            near::slide_for(&mut choice.dim, steer);
            if !near::inside(&choice.dim, area) {
                self.lanes(choice.side).take(choice.index, low, room);
            }
            self.items.push(Item::Dim(choice.dim));
            self.stated.push(stated);
        }
    }

    const fn lane(&self, side: Side) -> &Lanes {
        match side {
            Side::Above => &self.above,
            Side::Below => &self.below,
            Side::Before => &self.before,
            Side::Beside => &self.beside,
        }
    }

    const fn lanes(&mut self, side: Side) -> &mut Lanes {
        match side {
            Side::Above => &mut self.above,
            Side::Below => &mut self.below,
            Side::Before => &mut self.before,
            Side::Beside => &mut self.beside,
        }
    }

    fn edge(&self, around: Box2, way: P2) -> Option<Side> {
        let area = self.area;
        let ends = if way.x.abs() > way.y.abs() {
            [
                (Side::Before, around.low.x - area.low.x),
                (Side::Beside, area.high.x - around.high.x),
            ]
        } else {
            [
                (Side::Below, around.low.y - area.low.y),
                (Side::Above, area.high.y - around.high.y),
            ]
        };
        let near = ends.into_iter().min_by(|a, b| a.1.total_cmp(&b.1));
        near.filter(|(_, off)| *off < NEAR).map(|(side, _)| side)
    }

    fn round(&mut self, size: &Size) {
        let Size::Round {
            from,
            to,
            r,
            label,
            value,
            at,
            twins,
            own,
            ..
        } = size
        else {
            return;
        };
        let (a, b) = (self.frame.flat(*from), self.frame.flat(*to));
        let r = r * self.frame.scale;
        let long = a.to(b);
        if long < 1e-6 {
            let twins = twins.iter().map(|p| self.frame.flat(*p));
            let tips = std::iter::once(a).chain(twins).map(|p| (p, r));
            self.notes.push((tips.collect(), label.clone()));
            return;
        }
        let way = a.way(b);
        let side = way.left();
        let fractions = [0.5, 0.35, 0.65, 0.2, 0.8];
        let wanted = at.map(|at| at * self.frame.scale);
        let free = |s: &f64| {
            let p = a.along(way, *s);
            self.used
                .iter()
                .all(|(q, size)| p.to(*q) > 7.0 || r + size < p.to(*q))
        };
        let spot = wanted.or_else(|| {
            (long > 8.0)
                .then(|| fractions.iter().map(|f| f * long).find(free))
                .flatten()
        });
        if !self.fresh(label, a.along(side, -r), a.along(side, r)) && wanted.is_none() && !own {
            return;
        }
        if *own {
            let same = |seat: &(String, (P2, P2))| seat.0 == *label && met(seat.1, (a, b));
            let told = self.seats.iter().any(same);
            self.seats.push((label.clone(), (a, b)));
            if told && wanted.is_none() {
                return;
            }
        }
        let around = Box2::around([
            a.along(side, -r),
            a.along(side, r),
            b.along(side, -r),
            b.along(side, r),
        ]);
        let edge = around.and_then(|around| self.edge(around, way));
        let inner = *own && edge.is_none() && (way.x.abs() < 1e-6 || way.y.abs() < 1e-6);
        let spot = spot.or_else(|| inner.then_some(0.5 * long));
        let mid = a.mix(b, 0.5);
        let ends = (mid.along(side, -r), mid.along(side, r));
        let outer = near::outer_span(ends, self.area);
        let thread = thread_label(label);
        let narrow = 2.0 * r <= 14.0;
        let hatched = in_hatch(mid, self.others);
        let fits = !thread
            && !hatched
            && (wanted.is_some()
                || (!outer && (inner || (!narrow && 2.0 * r > wide(label, TEXT) + 1.0))));
        match spot.filter(|_| fits) {
            Some(s) => {
                let middle = a.along(way, s);
                self.used.push((middle, r));
                if wanted.is_none() {
                    self.moves.push((self.items.len(), way, s, long));
                }
                let (p, q) = (middle.along(side, -r), middle.along(side, r));
                self.items.push(Item::Dim(Dim {
                    a: p,
                    b: q,
                    line: p,
                    turn: (side.y).atan2(side.x),
                    label: label.clone(),
                    value: *value,
                    bare: true,
                    slide: 0.0,
                    spot: None,
                    layer: None,
                }));
                self.stated.push(wanted.is_some());
            }
            None => {
                if let Some(around) = around {
                    let only = edge
                        .filter(|_| *own && !outer)
                        .or_else(|| near::only_side(around, self.area, ends, NEAR));
                    let local = if edge.is_none() {
                        near::choices(ends, around, self.area, self.row, label, *value)
                    } else {
                        Vec::new()
                    };
                    self.stack(
                        ends,
                        (around, only),
                        local,
                        label,
                        *value,
                        (Pin::Keep, wanted.is_some(), None),
                    );
                }
            }
        }
    }

    pub(super) fn obstacles(&self, strokes: &[Stroke]) -> Vec<P2> {
        let mut out = Vec::new();
        for stroke in strokes {
            near::walk_path(&stroke.path, &mut out);
        }
        for item in &self.items {
            near::append_item_obstacles(item, &mut out);
        }
        out
    }
}

fn within(own: Box2, area: Box2) -> Box2 {
    let held = |p: P2| {
        P2::new(
            p.x.clamp(area.low.x, area.high.x),
            p.y.clamp(area.low.y, area.high.y),
        )
    };
    Box2 {
        low: held(own.low),
        high: held(own.high),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Scope {
    Part,
    Assembly,
}

pub(crate) fn annotate(
    frame: &Frame,
    (area, row): (Box2, f64),
    strokes: &[Stroke],
    sizes: &[&Size],
    others: &[Item],
) -> Vec<Item> {
    annotate_in(frame, (area, row), strokes, sizes, others, Scope::Part)
}

pub(crate) fn annotate_assembly(
    frame: &Frame,
    (area, row): (Box2, f64),
    strokes: &[Stroke],
    sizes: &[&Size],
    others: &[Item],
) -> Vec<Item> {
    annotate_in(frame, (area, row), strokes, sizes, others, Scope::Assembly)
}

fn annotate_in(
    frame: &Frame,
    (area, row): (Box2, f64),
    strokes: &[Stroke],
    sizes: &[&Size],
    others: &[Item],
    scope: Scope,
) -> Vec<Item> {
    let mut solid = Page::default();
    solid.strokes(strokes);
    let mut board = Board {
        others,
        solid,
        spots: crate::anchor::stroke_spots(strokes),
        frame,
        area,
        row,
        below: Lanes::default(),
        above: Lanes::default(),
        beside: Lanes::default(),
        before: Lanes::default(),
        used: Vec::new(),
        notes: Vec::new(),
        items: Vec::new(),
        stated: Vec::new(),
        moves: Vec::new(),
        done: Vec::new(),
        seats: Vec::new(),
    };
    let mut spans: Vec<&Size> = if scope == Scope::Assembly {
        trim::dedup_rounds(sizes.to_vec(), frame, area, others)
    } else {
        sizes.to_vec()
    };
    let key = |size: &Size| match size {
        Size::Span { value, .. } => *value,
        Size::Round { value, .. } => -2.0 - 1.0 / (1.0 + value),
        Size::Angle { .. } => -2.0,
        Size::Note { .. } => -1.0,
    };
    spans.sort_by(|a, b| key(a).total_cmp(&key(b)));
    for size in spans {
        match size {
            Size::Span {
                a,
                b,
                around,
                label,
                value,
                base,
                ..
            } => {
                let ends = (frame.flat(*a), frame.flat(*b));
                board.linear(
                    ends,
                    within(frame.boxed(around), area),
                    label,
                    (*value, base.stated, base.side),
                );
            }
            Size::Angle { .. } => {}
            Size::Round { .. } => board.round(size),
            Size::Note {
                at, twins, label, ..
            } => {
                let tips = std::iter::once(at).chain(twins);
                let tips = tips.map(|p| (frame.flat(*p), 0.0)).collect();
                board.notes.push((tips, label.clone()));
            }
        }
    }
    avoid(&mut board.items, &board.moves, others, (area, row));
    if scope == Scope::Assembly {
        trim::trim_spans(&mut board.items, &mut board.stated, area, frame.scale);
    }
    slot::anchor(&mut board.items, area, others);
    tidy(&mut board.items, others, (area, row));
    compact(&mut board.items, others, (area, row));
    let bends = others.iter().filter_map(|item| match item {
        Item::Stroke(stroke) if stroke.ink == Ink::Center => Some(stroke.clone()),
        _ => None,
    });
    let bends = bends.filter(|stroke| !matches!(stroke.path, Path2::Line(..)));
    let solid: Vec<Stroke> = strokes.iter().cloned().chain(bends).collect();
    let mut taken: Option<Vec<P2>> = None;
    for size in sizes {
        if !matches!(size, Size::Angle { .. }) {
            continue;
        }
        let points = taken.get_or_insert_with(|| board.obstacles(&solid));
        if let Some(item) = fan::seat(frame, size, points) {
            near::append_item_obstacles(&item, points);
            board.items.push(item);
        }
    }
    board.labels(&solid);
    board.items
}
