use crate::ink::flat::{Box2, P2};
use crate::layout::check::clash::Plate;
use crate::layout::check::clash::map::seg_hits_box;
use crate::layout::table::block::mark::shore::{body, clipped, lean};
use crate::project::part::ring::{Form, Side, Spot, Wish, crossed};

const SIDES: [Side; 4] = [Side::Left, Side::Top, Side::Right, Side::Bottom];
const APART: f64 = 0.5;
const PITCH: f64 = 2.0;
const START: f64 = 3.0;
const CROSS: f64 = 2000.0;
const COVER: f64 = 1000.0;
const SIZE: f64 = 40.0;
const EDGE: f64 = 6.0;
const ALIKE: f64 = 0.99;
const FAR: f64 = 45.0;
const MOST: f64 = 0.5;
const TRIES: usize = 4;
const MOVES: usize = 4;

type Seg = (P2, P2);

pub(crate) struct Ground<'a> {
    pub(crate) area: Box2,
    pub(crate) form: Form,
    pub(crate) texts: &'a [Plate],
    pub(crate) rules: &'a [Seg],
    pub(crate) dims: &'a [Seg],
    pub(crate) outlines: &'a [Seg],
    pub(crate) shut: [bool; 4],
}

#[derive(Clone)]
struct Row {
    side: Side,
    spots: Vec<Spot>,
}

struct Rest {
    boxes: Vec<Box2>,
    leads: Vec<Seg>,
}

struct Line {
    at: f64,
    shut: Vec<(f64, f64)>,
}

impl Line {
    fn blocked(&self, along: f64) -> bool {
        self.shut
            .iter()
            .any(|(low, high)| *low < along && along < *high)
    }
}

fn level(side: Side) -> bool {
    matches!(side, Side::Top | Side::Bottom)
}

fn along(side: Side, p: P2) -> f64 {
    if level(side) { p.x } else { -p.y }
}

fn put(side: Side, line: f64, at: f64) -> P2 {
    if level(side) {
        P2::new(at, line)
    } else {
        P2::new(line, -at)
    }
}

impl Ground<'_> {
    fn open(&self, side: Side) -> bool {
        let [top, right, left, bottom] = self.shut;
        !match side {
            Side::Top => top,
            Side::Right => right,
            Side::Left => left,
            Side::Bottom => bottom,
        }
    }

    fn many(&self, spot: &Spot) -> Form {
        self.form.many(spot.numbers.len())
    }

    fn line(&self, side: Side) -> f64 {
        let out = self.form.out(side);
        match side {
            Side::Top => self.area.high.y + out,
            Side::Bottom => self.area.low.y - out,
            Side::Left => self.area.low.x - out,
            Side::Right => self.area.high.x + out,
        }
    }

    fn side(&self, spot: &Spot) -> Side {
        let off = |side: Side| {
            let own = if level(side) {
                spot.center.y
            } else {
                spot.center.x
            };
            (own - self.line(side)).abs()
        };
        let near = SIDES.into_iter().min_by(|a, b| off(*a).total_cmp(&off(*b)));
        near.unwrap_or(Side::Top)
    }

    fn lead(&self, spot: &Spot, center: P2) -> Seg {
        (spot.tip, self.many(spot).end(center, spot.tip))
    }

    fn unit(&self, side: Side) -> f64 {
        let space = self.form.space(P2::default(), side);
        let long = if level(side) {
            space.high.x - space.low.x
        } else {
            space.high.y - space.low.y
        };
        long + APART
    }

    fn strip(&self, row: &Row, at: f64) -> Box2 {
        let deep = row.spots.iter().map(|spot| spot.numbers.len()).max();
        let form = self.form.many(deep.unwrap_or(1));
        let mut own = form.space(put(row.side, at, 0.0), row.side);
        match row.side {
            Side::Top => own.high.y = own.high.y.max(self.area.high.y + APART),
            Side::Bottom => own.low.y = own.low.y.min(self.area.low.y - APART),
            Side::Left | Side::Right => own = self.form.space(put(row.side, at, 0.0), row.side),
        }
        own
    }

    fn past(&self, side: Side) -> f64 {
        let out = self.form.out(side);
        let flat = self.dims.iter().filter(|(a, b)| {
            (a.y - b.y).abs() < 1e-6 && a.to(*b) > MOST * (self.area.high.x - self.area.low.x)
        });
        let line = self.line(side);
        match side {
            Side::Top => flat.map(|dim| dim.0.y + out).fold(line, f64::max),
            Side::Bottom => flat.map(|dim| dim.0.y - out).fold(line, f64::min),
            Side::Left | Side::Right => line,
        }
    }

    fn lines(&self, row: &Row, rest: &Rest) -> Vec<Line> {
        let outer = self.past(row.side);
        let mut all = vec![outer];
        if level(row.side) && !self.outlines.is_empty() {
            let out = self.form.out(row.side);
            let edge = body(row.side, self.area, self.outlines);
            let near = if row.side == Side::Top {
                edge + out
            } else {
                edge - out
            };
            if near.is_finite() && (near - outer).abs() > 1.0 {
                all.push(near);
            }
        }
        let each = all.into_iter().map(|at| {
            let strip = self.strip(row, at);
            let (low, high) = if level(row.side) {
                (strip.low.x, strip.high.x)
            } else {
                (-strip.high.y, -strip.low.y)
            };
            let long = Box2 {
                low: if level(row.side) {
                    P2::new(-1e5, strip.low.y)
                } else {
                    P2::new(strip.low.x, -1e5)
                },
                high: if level(row.side) {
                    P2::new(1e5, strip.high.y)
                } else {
                    P2::new(strip.high.x, 1e5)
                },
            };
            let grown = |from: f64, to: f64| (from.min(to) - high, from.max(to) - low);
            let rules = self.rules.iter().filter_map(|(a, b)| {
                let (a, b) = clipped((*a, *b), long, level(row.side))?;
                Some(grown(along(row.side, a), along(row.side, b)))
            });
            let boxes = self.texts.iter().map(Plate::bounds);
            let boxes = boxes.chain(rest.boxes.iter().copied());
            let boxes = boxes
                .filter(|own| own.meets(long))
                .map(|own| grown(along(row.side, own.low), along(row.side, own.high)));
            Line {
                at,
                shut: rules.chain(boxes).collect(),
            }
        });
        each.collect()
    }

    fn places(&self, row: &Row, line: &Line, start: f64, pitch: f64, last: f64) -> Option<Vec<P2>> {
        let mut at = start;
        let mut out = Vec::with_capacity(row.spots.len());
        for spot in &row.spots {
            while line.blocked(at) {
                at += pitch;
                if at > last {
                    return None;
                }
            }
            if at > last {
                return None;
            }
            out.push(put(row.side, line.at, at));
            at += pitch;
            if !level(row.side) {
                at += self.many(spot).deep();
            }
        }
        Some(out)
    }

    fn cost(&self, row: &Row, places: &[P2], rest: &Rest) -> f64 {
        let pairs: Vec<(Seg, Box2)> = row
            .spots
            .iter()
            .zip(places)
            .map(|(spot, at)| (self.lead(spot, *at), self.many(spot).space(*at, row.side)))
            .collect();
        let mut sum = 0.0;
        for (index, (lead, _)) in pairs.iter().enumerate() {
            let later = pairs.iter().skip(index + 1).map(|own| &own.0);
            let later = later.chain(&rest.leads);
            sum += CROSS * tally(later.filter(|other| crossed(*lead, **other)));
            let own = pairs.iter().enumerate().filter(|(slot, _)| *slot != index);
            let boxes = own.map(|(_, own)| &own.1).chain(&rest.boxes);
            sum += COVER * tally(boxes.filter(|own| seg_hits_box(lead.0, lead.1, **own)));
            sum += SIZE * tally(self.dims.iter().filter(|dim| crossed(*lead, **dim)));
            let texts = self.texts.iter().map(Plate::bounds);
            sum += COVER * tally(texts.filter(|own| seg_hits_box(lead.0, lead.1, *own)));
            sum += lean(row.side, *lead) + lead.0.to(lead.1);
        }
        sum
    }

    fn order(&self, row: &mut Row, places: &[P2]) -> bool {
        let mut any = false;
        for _ in 0..row.spots.len() {
            let mut still = true;
            for index in 1..row.spots.len() {
                let (Some(one), Some(two), Some(a), Some(b)) = (
                    row.spots.get(index - 1),
                    row.spots.get(index),
                    places.get(index - 1),
                    places.get(index),
                ) else {
                    continue;
                };
                let now = crossed(self.lead(one, *a), self.lead(two, *b));
                if now && !crossed(self.lead(one, *b), self.lead(two, *a)) {
                    row.spots.swap(index - 1, index);
                    (still, any) = (false, true);
                }
            }
            if still {
                break;
            }
        }
        any
    }

    fn nearest(&self, row: &mut Row, places: &[P2], rest: &Rest, wishes: &[Wish]) -> bool {
        let mut any = false;
        for index in 0..row.spots.len() {
            let (Some(spot), Some(at)) = (row.spots.get(index), places.get(index)) else {
                continue;
            };
            let [number] = spot.numbers.as_slice() else {
                continue;
            };
            let others: Vec<Seg> = row
                .spots
                .iter()
                .zip(places)
                .enumerate()
                .filter(|(slot, _)| *slot != index)
                .map(|(_, (spot, at))| self.lead(spot, *at))
                .chain(rest.leads.iter().copied())
                .collect();
            let form = self.many(spot);
            let cost = |tip: P2, beside: &[P2]| {
                let lead = (tip, form.end(*at, tip));
                let way = lead.0.way(lead.1);
                let hit = |rules: &[Seg]| tally(rules.iter().filter(|own| crossed(lead, **own)));
                let texts = self.texts.iter().map(Plate::bounds);
                let struck = texts.filter(|own| seg_hits_box(lead.0, lead.1, *own));
                let alike = beside.iter().filter(|own| own.dot(way).abs() > ALIKE);
                CROSS * hit(&others)
                    + COVER * tally(struck)
                    + SIZE * (hit(self.dims) + tally(alike))
                    + EDGE * hit(self.outlines)
                    + lean(row.side, lead)
                    + lead.0.to(lead.1)
            };
            let own = wishes.iter().filter(|wish| wish.numbers == [*number]);
            let tips = own.flat_map(|wish| &wish.tips);
            let now = tips.clone().find(|tip| tip.at.to(spot.tip) < 1e-6);
            let now = cost(spot.tip, now.map_or(&[][..], |tip| tip.beside.as_slice()));
            let best = tips
                .map(|tip| (cost(tip.at, &tip.beside), tip.at))
                .min_by(|a, b| a.0.total_cmp(&b.0));
            if let Some((_, tip)) = best.filter(|best| best.0 < now - 1.0)
                && let Some(spot) = row.spots.get_mut(index)
            {
                spot.tip = tip;
                any = true;
            }
        }
        any
    }

    fn best(&self, row: &Row, rest: &Rest, line: &Line) -> Option<(f64, Vec<P2>)> {
        let (one, two) = (
            along(row.side, self.area.low),
            along(row.side, self.area.high),
        );
        let (low, high) = (one.min(two), one.max(two));
        let count = row.spots.iter().skip(1).fold(0.0, |sum, _| sum + 1.0);
        let extra: f64 = if level(row.side) {
            0.0
        } else {
            row.spots.iter().map(|spot| self.many(spot).deep()).sum()
        };
        let unit = self.unit(row.side);
        let most = ((high - low - extra) / f64::max(count, 1.0)).max(unit);
        let mut found: Option<(f64, Vec<P2>)> = None;
        let mut pitch = unit;
        while pitch <= most + 1e-9 {
            let long = pitch.mul_add(count, extra);
            let (mut start, last) = ((low - unit).min(high - long), (high + unit - long).max(low));
            while start <= last {
                let places = self.places(row, line, start, pitch, high + unit);
                if let Some(places) = places {
                    let cost = self.cost(row, &places, rest);
                    if found.as_ref().is_none_or(|best| cost < best.0 - 1e-9) {
                        found = Some((cost, places));
                    }
                }
                start += START;
            }
            pitch += PITCH;
        }
        found
    }

    fn lined(&self, row: &Row, rest: &Rest, wishes: &[Wish]) -> Option<(Row, Vec<P2>)> {
        let lines = self.lines(row, rest);
        let now: Vec<P2> = row.spots.iter().map(|spot| spot.center).collect();
        let shut = |line: &Line| tally(now.iter().filter(|at| line.blocked(along(row.side, **at))));
        let before = self.cost(row, &now, rest) + COVER * lines.first().map_or(0.0, shut);
        let mut kept: Option<(f64, Row, Vec<P2>)> = None;
        for line in &lines {
            let mut own = Row {
                side: row.side,
                spots: row.spots.clone(),
            };
            let Some(mut found) = self.best(&own, rest, line) else {
                continue;
            };
            for _ in 0..3 {
                let turned = self.order(&mut own, &found.1);
                if !self.nearest(&mut own, &found.1, rest, wishes) && !turned {
                    break;
                }
                let Some(next) = self.best(&own, rest, line) else {
                    break;
                };
                found = next;
            }
            let cost = found.0;
            if kept.as_ref().is_none_or(|kept| cost < kept.0 + COVER / 2.0) {
                kept = Some((cost, own, found.1));
            }
        }
        kept.filter(|kept| kept.0 < before + COVER / 2.0)
            .map(|(_, row, places)| (row, places))
    }
}

fn tally<T>(items: impl Iterator<Item = T>) -> f64 {
    items.fold(0.0, |sum, _| sum + 1.0)
}

pub(crate) fn taken(side: Side, area: Box2, form: Form, dims: &[Seg]) -> bool {
    let ground = Ground {
        area,
        form,
        texts: &[],
        rules: &[],
        dims,
        outlines: &[],
        shut: [false; 4],
    };
    let line = ground.line(side);
    let long = (along(side, area.high) - along(side, area.low)).abs();
    let across = |p: P2| if level(side) { p.y } else { p.x };
    dims.iter().any(|(a, b)| {
        [a, b]
            .iter()
            .all(|p| (across(**p) - line).abs() < form.half() + APART)
            && (along(side, *a) - along(side, *b)).abs() > long / 2.0
    })
}

fn around(ground: &Ground<'_>, rows: &[Row], placed: &[Vec<P2>], index: usize) -> Rest {
    let mut rest = Rest {
        boxes: Vec::new(),
        leads: Vec::new(),
    };
    let others = rows.iter().zip(placed).enumerate();
    for (_, (row, places)) in others.filter(|(slot, _)| *slot != index) {
        for (spot, at) in row.spots.iter().zip(places) {
            rest.boxes.push(ground.many(spot).space(*at, row.side));
            rest.leads.push(ground.lead(spot, *at));
        }
    }
    rest
}

fn settle(
    ground: &Ground<'_>,
    (rows, placed): (&mut Vec<Row>, &mut Vec<Vec<P2>>),
    index: usize,
    wishes: &[Wish],
) -> bool {
    let rest = around(ground, rows, placed, index);
    let found = rows
        .get(index)
        .filter(|row| !row.spots.is_empty())
        .and_then(|row| ground.lined(row, &rest, wishes));
    if let Some((own, places)) = found
        && let (Some(row), Some(slot)) = (rows.get_mut(index), placed.get_mut(index))
    {
        *row = own;
        *slot = places;
        return true;
    }
    false
}

fn grade(ground: &Ground<'_>, rows: &[Row], placed: &[Vec<P2>]) -> f64 {
    let each = rows.iter().zip(placed).enumerate();
    each.map(|(index, (row, places))| {
        let rest = around(ground, rows, placed, index);
        let leads = row.spots.iter().zip(places);
        let struck = leads.map(|(spot, at)| {
            let lead = ground.lead(spot, *at);
            EDGE * tally(ground.outlines.iter().filter(|own| crossed(lead, **own)))
        });
        ground.cost(row, places, &rest) + struck.sum::<f64>()
    })
    .sum()
}

fn roam(
    ground: &Ground<'_>,
    (rows, placed): (&mut Vec<Row>, &mut Vec<Vec<P2>>),
    wishes: &[Wish],
) -> bool {
    let mut far: Vec<(f64, usize, usize)> = Vec::new();
    for (index, (row, places)) in rows.iter().zip(placed.iter()).enumerate() {
        for (slot, (spot, at)) in row.spots.iter().zip(places).enumerate() {
            let lead = ground.lead(spot, *at);
            let long = lead.0.to(lead.1);
            if long > FAR && spot.numbers.len() == 1 {
                far.push((long, index, slot));
            }
        }
    }
    far.sort_by(|a, b| b.0.total_cmp(&a.0));
    let now = grade(ground, rows, placed);
    for (_, from, slot) in far.into_iter().take(TRIES) {
        let mut best: Option<(f64, Vec<Row>, Vec<Vec<P2>>)> = None;
        for to in (0..rows.len()).filter(|to| *to != from) {
            let (mut next, mut at) = (rows.clone(), placed.clone());
            let (Some(row), Some(places)) = (next.get_mut(from), at.get_mut(from)) else {
                continue;
            };
            let mut spot = row.spots.remove(slot);
            places.remove(slot);
            let Some(row) = next.get_mut(to).filter(|row| ground.open(row.side)) else {
                continue;
            };
            spot.up = row.side == Side::Top;
            spot.center = put(row.side, ground.line(row.side), along(row.side, spot.tip));
            let own = along(row.side, spot.tip);
            let before = |other: &Spot| along(row.side, other.tip) < own;
            let place = row.spots.iter().filter(|other| before(other)).count();
            if let Some(places) = at.get_mut(to) {
                places.insert(place, spot.center);
            }
            row.spots.insert(place, spot);
            if !settle(ground, (&mut next, &mut at), to, wishes) {
                continue;
            }
            settle(ground, (&mut next, &mut at), from, wishes);
            let cost = grade(ground, &next, &at);
            if cost < best.as_ref().map_or(now - FAR, |best| best.0) {
                best = Some((cost, next, at));
            }
        }
        if let Some((_, next, at)) = best {
            (*rows, *placed) = (next, at);
            return true;
        }
    }
    false
}

pub(crate) fn ranked(spots: Vec<Spot>, ground: &Ground<'_>, wishes: &[Wish]) -> Vec<Spot> {
    let mut rows: Vec<Row> = SIDES
        .into_iter()
        .map(|side| Row {
            side,
            spots: Vec::new(),
        })
        .collect();
    for spot in spots {
        let side = ground.side(&spot);
        if let Some(row) = rows.iter_mut().find(|row| row.side == side) {
            row.spots.push(spot);
        }
    }
    let mut placed: Vec<Vec<P2>> = Vec::new();
    for row in &mut rows {
        let side = row.side;
        row.spots
            .sort_by(|a, b| along(side, a.center).total_cmp(&along(side, b.center)));
        placed.push(row.spots.iter().map(|spot| spot.center).collect());
    }
    for index in 0..rows.len() {
        settle(ground, (&mut rows, &mut placed), index, wishes);
    }
    for _ in 0..MOVES {
        if !roam(ground, (&mut rows, &mut placed), wishes) {
            break;
        }
    }
    let mut out = Vec::new();
    for (row, places) in rows.into_iter().zip(placed) {
        let each = row
            .spots
            .into_iter()
            .zip(places)
            .map(|(spot, center)| Spot { center, ..spot });
        let mut each: Vec<Spot> = each.collect();
        if matches!(row.side, Side::Left | Side::Bottom) {
            each.reverse();
        }
        out.extend(each);
    }
    out
}

#[cfg(test)]
mod tests;
