use crate::ink::flat::{Box2, P2};
use crate::layout::check::clash::Plate;
use crate::layout::check::clash::map::seg_hits_box;
use crate::project::part::ring::{Form, Side, Spot, crossed};

const SIDES: [Side; 4] = [Side::Left, Side::Top, Side::Right, Side::Bottom];
const APART: f64 = 0.5;
const PITCH: f64 = 2.0;
const START: f64 = 3.0;
const CROSS: f64 = 2000.0;
const COVER: f64 = 1000.0;
const SIZE: f64 = 40.0;
const FLAT: f64 = 0.35;
const LEAN: f64 = 60.0;

type Seg = (P2, P2);

pub(crate) struct Ground<'a> {
    pub(crate) area: Box2,
    pub(crate) form: Form,
    pub(crate) texts: &'a [Plate],
    pub(crate) rules: &'a [Seg],
    pub(crate) dims: &'a [Seg],
}

struct Row<'a> {
    side: Side,
    spots: Vec<&'a Spot>,
}

struct Rest {
    boxes: Vec<Box2>,
    leads: Vec<Seg>,
}

fn level(side: Side) -> bool {
    matches!(side, Side::Top | Side::Bottom)
}

fn along(side: Side, p: P2) -> f64 {
    if level(side) { p.x } else { -p.y }
}

impl Ground<'_> {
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

    fn put(&self, side: Side, at: f64) -> P2 {
        if level(side) {
            P2::new(at, self.line(side))
        } else {
            P2::new(self.line(side), -at)
        }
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

    fn places(&self, row: &Row<'_>, start: f64, pitch: f64) -> Vec<P2> {
        let mut at = start;
        let mut out = Vec::with_capacity(row.spots.len());
        for spot in &row.spots {
            out.push(self.put(row.side, at));
            at += pitch;
            if !level(row.side) {
                at += self.many(spot).deep();
            }
        }
        out
    }

    fn cost(&self, row: &Row<'_>, places: &[P2], rest: &Rest) -> f64 {
        let leads: Vec<Seg> = row
            .spots
            .iter()
            .zip(places)
            .map(|(spot, at)| self.lead(spot, *at))
            .collect();
        let mut sum = 0.0;
        for (index, (lead, (spot, at))) in
            leads.iter().zip(row.spots.iter().zip(places)).enumerate()
        {
            let later = leads.iter().skip(index + 1).chain(&rest.leads);
            sum += CROSS * tally(later.filter(|other| crossed(*lead, **other)));
            let own = self.many(spot).space(*at, row.side);
            let held = |other: &&Box2| own.meets(**other);
            sum += CROSS * tally(rest.boxes.iter().filter(held));
            let through = |other: &&Box2| seg_hits_box(lead.0, lead.1, **other);
            sum += COVER * tally(rest.boxes.iter().filter(through));
            let others = row.spots.iter().zip(places).enumerate();
            let struck = others.filter(|(slot, (spot, at))| {
                *slot != index
                    && seg_hits_box(lead.0, lead.1, self.many(spot).space(**at, row.side))
            });
            sum += COVER * tally(struck);
            let blocked = |rule: &&Seg| seg_hits_box(rule.0, rule.1, own);
            sum += COVER * tally(self.rules.iter().filter(blocked));
            let inked = |text: &&Plate| over(text, own);
            sum += COVER * tally(self.texts.iter().filter(inked));
            sum += SIZE * tally(self.dims.iter().filter(|dim| crossed(*lead, **dim)));
            let way = lead.0.way(lead.1);
            let steep = if level(row.side) { way.y } else { way.x };
            sum += LEAN * (FLAT - steep.abs()).max(0.0) + lead.0.to(lead.1);
        }
        sum
    }

    fn order(&self, row: &mut Row<'_>, places: &[P2]) -> bool {
        let mut any = false;
        for _ in 0..row.spots.len() {
            let mut still = true;
            for index in 1..row.spots.len() {
                let (Some(one), Some(two), Some(a), Some(b)) = (
                    row.spots.get(index - 1).copied(),
                    row.spots.get(index).copied(),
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

    fn best(&self, row: &Row<'_>, rest: &Rest) -> Option<(f64, Vec<P2>)> {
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
                let places = self.places(row, start, pitch);
                let cost = self.cost(row, &places, rest);
                if found.as_ref().is_none_or(|best| cost < best.0 - 1e-9) {
                    found = Some((cost, places));
                }
                start += START;
            }
            pitch += PITCH;
        }
        found
    }

    fn lined(&self, row: &mut Row<'_>, rest: &Rest) -> Option<Vec<P2>> {
        let now: Vec<P2> = row.spots.iter().map(|spot| spot.center).collect();
        let before = self.cost(row, &now, rest);
        let mut found = self.best(row, rest)?;
        for _ in 0..3 {
            if !self.order(row, &found.1) {
                break;
            }
            found = self.best(row, rest)?;
        }
        (found.0 < before + COVER / 2.0).then_some(found.1)
    }
}

fn tally<T>(items: impl Iterator<Item = T>) -> f64 {
    items.fold(0.0, |sum, _| sum + 1.0)
}

fn over(text: &Plate, own: Box2) -> bool {
    let (low, high) = (own.low, own.high);
    let corners = [low, P2::new(high.x, low.y), high, P2::new(low.x, high.y)];
    corners
        .iter()
        .zip(corners.iter().cycle().skip(1))
        .any(|(a, b)| {
            let line = crate::layout::check::clash::Rule {
                a: *a,
                b: *b,
                ink: crate::ink::flat::Ink::Dim,
            };
            text.span(&line, 0.25).is_some()
        })
}

pub(crate) fn taken(side: Side, area: Box2, form: Form, dims: &[Seg]) -> bool {
    let ground = Ground {
        area,
        form,
        texts: &[],
        rules: &[],
        dims,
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

pub(crate) fn ranked(spots: Vec<Spot>, ground: &Ground<'_>) -> Vec<Spot> {
    let mut rows: Vec<Row<'_>> = SIDES
        .into_iter()
        .map(|side| Row {
            side,
            spots: spots
                .iter()
                .filter(|spot| ground.side(spot) == side)
                .collect(),
        })
        .collect();
    let mut placed: Vec<Vec<P2>> = Vec::new();
    for row in &mut rows {
        row.spots
            .sort_by(|a, b| along(row.side, a.center).total_cmp(&along(row.side, b.center)));
        placed.push(row.spots.iter().map(|spot| spot.center).collect());
    }
    for index in 0..rows.len() {
        let mut rest = Rest {
            boxes: Vec::new(),
            leads: Vec::new(),
        };
        for (slot, (row, places)) in rows.iter().zip(&placed).enumerate() {
            if slot == index {
                continue;
            }
            for (spot, at) in row.spots.iter().zip(places) {
                rest.boxes.push(ground.many(spot).space(*at, row.side));
                rest.leads.push(ground.lead(spot, *at));
            }
        }
        let Some(row) = rows.get_mut(index).filter(|row| row.spots.len() > 1) else {
            continue;
        };
        let held = row.spots.clone();
        match (ground.lined(row, &rest), placed.get_mut(index)) {
            (Some(found), Some(places)) => *places = found,
            _ => row.spots = held,
        }
    }
    let mut out = Vec::with_capacity(spots.len());
    for (row, places) in rows.iter().zip(&placed) {
        let each = row.spots.iter().zip(places).map(|(spot, at)| Spot {
            center: *at,
            ..(*spot).clone()
        });
        if matches!(row.side, Side::Left | Side::Bottom) {
            let mut turned: Vec<Spot> = each.collect();
            turned.reverse();
            out.extend(turned);
        } else {
            out.extend(each);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ink::norm::Number;
    use crate::project::part::ring::Stand;

    #[test]
    fn numbers_stand_in_one_even_row_and_leaders_do_not_cross() {
        let area = Box2 {
            low: P2::new(0.0, 0.0),
            high: P2::new(200.0, 100.0),
        };
        let form = Form::new(Stand::Shelf, Number::USUAL);
        let top = area.high.y + form.out(Side::Top);
        let spot = |number: usize, tip: f64, at: f64| Spot {
            numbers: vec![number],
            up: true,
            tip: P2::new(tip, 80.0),
            center: P2::new(at, top),
        };
        let spots = vec![
            spot(1, 90.0, 20.0),
            spot(2, 30.0, 45.0),
            spot(3, 120.0, 130.0),
            spot(4, 170.0, 150.0),
        ];
        let ground = Ground {
            area,
            form,
            texts: &[],
            rules: &[],
            dims: &[],
        };
        let out = ranked(spots, &ground);
        let steps: Vec<f64> = out
            .iter()
            .zip(out.iter().skip(1))
            .map(|(a, b)| b.center.x - a.center.x)
            .collect();
        let first = steps.first().copied().unwrap_or_default();
        assert!(first > 0.0 && steps.iter().all(|step| (step - first).abs() < 1e-6));
        let leads: Vec<Seg> = out.iter().map(|own| ground.lead(own, own.center)).collect();
        for (index, one) in leads.iter().enumerate() {
            assert!(leads.iter().skip(index + 1).all(|two| !crossed(*one, *two)));
        }
    }
}
