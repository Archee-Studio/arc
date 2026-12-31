use crate::ink::flat::P2;
#[cfg(test)]
use crate::layout::check::clash::Plate;
#[cfg(test)]
use crate::layout::check::clash::map::seg_hits_box;
use crate::layout::table::block::mark::rank::grid::RankGrid;
use crate::layout::table::block::mark::rank::{EDGE, Ground, Rest, Row, along, put};
use crate::project::part::ring::{Side, Spot, Wish};

const FAR: f64 = 45.0;
const GAIN: f64 = 20.0;
const TRIES: usize = 4;
#[cfg(test)]
const TEXT_PAD: f64 = 1.2;
#[cfg(test)]
const TIP_PAD: f64 = 2.0;
pub(super) const TIP_NEAR: f64 = 250.0;
const FLAT_SLOPE: f64 = 0.25;
const FLAT_LEN: f64 = 10.0;
const FLAT_COST: f64 = 650.0;

#[cfg(test)]
pub(super) fn text_cost(texts: &[Plate], lead: (P2, P2), cover: f64) -> f64 {
    let mut sum = 0.0;
    for plate in texts {
        let own = plate.bounds();
        if seg_hits_box(lead.0, lead.1, own.padded(TEXT_PAD)) {
            sum += cover;
        } else if own.padded(TIP_PAD).holds(lead.0) {
            sum += TIP_NEAR;
        }
    }
    sum
}

pub(super) fn flat_cost(side: Side, lead: (P2, P2)) -> f64 {
    if !matches!(side, Side::Top | Side::Bottom) {
        return 0.0;
    }
    if lead.0.to(lead.1) <= FLAT_LEN {
        return 0.0;
    }
    let steep = lead.0.way(lead.1).y.abs();
    if steep < FLAT_SLOPE {
        FLAT_COST * (FLAT_SLOPE - steep) / FLAT_SLOPE
    } else {
        0.0
    }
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

pub(super) fn settle(
    ground: &Ground<'_>,
    grid: &RankGrid,
    (rows, placed): (&mut Vec<Row>, &mut Vec<Vec<P2>>),
    index: usize,
    wishes: &[Wish],
) -> bool {
    let rest = around(ground, rows, placed, index);
    let found = rows
        .get(index)
        .filter(|row| !row.spots.is_empty())
        .and_then(|row| ground.lined(row, &rest, wishes, grid));
    if let Some((own, places)) = found
        && let (Some(row), Some(slot)) = (rows.get_mut(index), placed.get_mut(index))
    {
        *row = own;
        *slot = places;
        return true;
    }
    false
}

fn grade(ground: &Ground<'_>, grid: &RankGrid, rows: &[Row], placed: &[Vec<P2>]) -> f64 {
    let each = rows.iter().zip(placed).enumerate();
    each.map(|(index, (row, places))| {
        let rest = around(ground, rows, placed, index);
        let leads = row.spots.iter().zip(places);
        let struck = leads.map(|(spot, at)| {
            let lead = ground.lead(spot, *at);
            EDGE * grid.outlines_crossed(ground.outlines, lead)
        });
        ground.cost(row, places, &rest, grid) + struck.sum::<f64>()
    })
    .sum()
}

pub(super) fn roam(
    ground: &Ground<'_>,
    grid: &RankGrid,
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
    let now = grade(ground, grid, rows, placed);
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
            let rail = if ground.form.stand == crate::project::part::ring::Stand::Circle {
                ground.past(row.side)
            } else {
                ground.line(row.side)
            };
            spot.center = put(row.side, rail, along(row.side, spot.tip));
            let own = along(row.side, spot.tip);
            let before = |other: &Spot| along(row.side, other.tip) < own;
            let place = row.spots.iter().filter(|other| before(other)).count();
            if let Some(places) = at.get_mut(to) {
                places.insert(place, spot.center);
            }
            row.spots.insert(place, spot);
            if !settle(ground, grid, (&mut next, &mut at), to, wishes) {
                continue;
            }
            settle(ground, grid, (&mut next, &mut at), from, wishes);
            let cost = grade(ground, grid, &next, &at);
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ink::flat::{Ink, P2};
    use crate::ink::paper::{Anchor, Words};

    #[test]
    fn flat_cost_penalizes_near_horizontal_level_leaders_only() {
        let flat = (P2::new(343.07, 32.99), P2::new(374.23, 32.59));
        let slanted = (P2::new(343.07, 48.0), P2::new(374.23, 32.59));
        let short = (P2::new(0.0, 0.0), P2::new(8.0, 0.2));
        assert!(flat_cost(Side::Top, flat) > 600.0);
        assert!(flat_cost(Side::Bottom, flat) > 600.0);
        assert_eq!(flat_cost(Side::Top, slanted), 0.0);
        assert_eq!(flat_cost(Side::Left, flat), 0.0);
        assert_eq!(flat_cost(Side::Right, flat), 0.0);
        assert_eq!(flat_cost(Side::Top, short), 0.0);
    }

    #[test]
    fn text_cost_clears_leader_dot_halo_around_fit_labels() {
        let words = Words {
            at: P2::new(423.835, 672.182),
            text: "⌀95 H7/k6".to_owned(),
            height: 5.0,
            turn: 0.0,
            anchor: Anchor::Middle,
            ink: Ink::Dim,
        };
        let texts = [Plate::new(&words)];
        let grazing_tip = (P2::new(428.349, 675.962), P2::new(615.378, 731.78));
        let near_tip = (P2::new(428.349, 677.5), P2::new(615.378, 731.78));
        let clear_tip = (P2::new(428.349, 694.0), P2::new(615.378, 731.78));
        assert!(text_cost(&texts, grazing_tip, 1000.0) >= 1000.0);
        assert!(text_cost(&texts, near_tip, 1000.0) >= TIP_NEAR);
        assert_eq!(text_cost(&texts, clear_tip, 1000.0), 0.0);
    }
}
