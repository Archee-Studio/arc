use crate::ink::flat::P2;
use crate::layout::table::block::mark::rank::{EDGE, Ground, Rest, Row, along, put, tally};
use crate::project::part::ring::{Side, Spot, Wish, crossed};

const FAR: f64 = 45.0;
const GAIN: f64 = 20.0;
const TRIES: usize = 4;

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

pub(super) fn settle(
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

pub(super) fn roam(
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
            let gate = if next.get(to).is_some_and(|row| row.side == Side::Top) {
                GAIN
            } else {
                FAR
            };
            if cost < best.as_ref().map_or(now - gate, |best| best.0) {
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
