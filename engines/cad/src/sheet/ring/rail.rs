use super::index::Index;
use super::row::{MIN_GAP, axis_span, clear_along, spread_for};
use super::untangle::met;
use super::{Field, Pick, Side, Spot, crossed};
use crate::clash::Rule;
use crate::flat::{Box2, Ink};

fn other_boxes(picks: &[Pick<'_>], side: Side) -> Vec<Box2> {
    picks
        .iter()
        .filter(|pick| pick.side != side)
        .map(Pick::space)
        .collect()
}

fn other_leaders(picks: &[Pick<'_>], side: Side) -> Vec<(crate::flat::P2, crate::flat::P2)> {
    picks
        .iter()
        .filter(|pick| pick.side != side)
        .map(Pick::leader)
        .collect()
}

fn dim_crossings(lead: (crate::flat::P2, crate::flat::P2), index: &Index<'_>) -> usize {
    let lbox = Box2 {
        low: crate::flat::P2::new(lead.0.x.min(lead.1.x) - 1.0, lead.0.y.min(lead.1.y) - 1.0),
        high: crate::flat::P2::new(lead.0.x.max(lead.1.x) + 1.0, lead.0.y.max(lead.1.y) + 1.0),
    };
    let mut count = 0_usize;
    index.dims_in(lbox, |rule| {
        if crossed(lead, rule) {
            count += 1;
        }
        false
    });
    count
}

fn rule_crossings(lead: (crate::flat::P2, crate::flat::P2), index: &Index<'_>) -> usize {
    let lbox = Box2 {
        low: crate::flat::P2::new(lead.0.x.min(lead.1.x) - 1.0, lead.0.y.min(lead.1.y) - 1.0),
        high: crate::flat::P2::new(lead.0.x.max(lead.1.x) + 1.0, lead.0.y.max(lead.1.y) + 1.0),
    };
    let mut count = 0_usize;
    index.rules_in(lbox, |rule| {
        if crossed(lead, rule) {
            count += 1;
        }
        false
    });
    index.dims_in(lbox, |rule| {
        if crossed(lead, rule) {
            count += 1;
        }
        false
    });
    let line = Rule {
        a: lead.0,
        b: lead.1,
        ink: Ink::Dim,
    };
    index.texts_in(lbox, |text| {
        count += usize::from(text.span(&line, 0.25).is_some());
        false
    });
    count
}

fn try_flatten_side(
    side_picks: &[&Pick<'_>],
    side: Side,
    field: &Field<'_>,
    index: &Index<'_>,
    all_picks: &[Pick<'_>],
) -> Option<Vec<Spot>> {
    if !side.level() || !side_picks.iter().any(|pick| pick.wish.numbers.len() > 1) {
        return None;
    }
    let mut ordered: Vec<&Pick<'_>> = side_picks.to_vec();
    ordered.sort_by(|a, b| {
        side.along(a.center)
            .total_cmp(&side.along(b.center))
            .then(side.along(a.tip).total_cmp(&side.along(b.tip)))
    });
    let mut entries: Vec<(usize, crate::flat::P2)> = Vec::new();
    for pick in &ordered {
        let mut nums = pick.wish.numbers.clone();
        nums.sort_unstable();
        for num in nums {
            entries.push((num, pick.tip));
        }
    }
    let single_form = field.form.many(1);
    let (neg, pos) = axis_span(single_form, side);
    let unit = neg + pos + MIN_GAP;
    let count = entries.len();
    if count < 2 {
        return None;
    }
    let (low, high) = side.span(field.area);
    let needed = unit.mul_add(f64::from(u32::try_from(count).unwrap_or(0)), -MIN_GAP);
    let span_limit = 2.0f64.mul_add(unit, high - low);
    if needed > span_limit {
        return None;
    }
    let wanted: Vec<f64> = entries
        .iter()
        .map(|(_, tip)| side.along(*tip) + single_form.lean(side))
        .collect();
    let forms = vec![single_form; count];
    let tips: Vec<crate::flat::P2> = entries.iter().map(|(_, tip)| *tip).collect();
    let mut places = spread_for(&wanted, &forms, (low, high), side);
    clear_along(&mut places, &forms, &tips, field.area, side, index);
    let out = single_form.out(side);
    let spots: Vec<Spot> = entries
        .into_iter()
        .zip(places)
        .map(|((num, tip), at)| Spot {
            numbers: vec![num],
            up: side == Side::Top,
            tip,
            center: side.place(field.area, at, out),
        })
        .collect();
    if spots.iter().any(|spot| {
        single_form.own(
            (spot.tip, single_form.end(spot.center, spot.tip)),
            spot.center,
            side,
        )
    }) {
        return None;
    }
    let neighbors = other_boxes(all_picks, side);
    if spots.iter().any(|spot| {
        let space = single_form.space(spot.center, side);
        neighbors.iter().any(|other| space.meets(*other))
    }) {
        return None;
    }
    let now: Vec<_> = ordered.iter().map(|pick| pick.leader()).collect();
    let then: Vec<_> = spots
        .iter()
        .map(|spot| (spot.tip, single_form.end(spot.center, spot.tip)))
        .collect();
    if met(&then).len() > met(&now).len() {
        return None;
    }
    let others = other_leaders(all_picks, side);
    let old_cross = ordered
        .iter()
        .map(|pick| pick.leader())
        .filter(|lead| others.iter().any(|other| crossed(*lead, *other)))
        .count();
    let new_cross = spots
        .iter()
        .map(|spot| (spot.tip, single_form.end(spot.center, spot.tip)))
        .filter(|lead| others.iter().any(|other| crossed(*lead, *other)))
        .count();
    let old_dims: usize = ordered
        .iter()
        .map(|pick| dim_crossings(pick.leader(), index))
        .sum();
    let new_dims: usize = spots
        .iter()
        .map(|spot| dim_crossings((spot.tip, single_form.end(spot.center, spot.tip)), index))
        .sum();
    let old_rules: usize = ordered
        .iter()
        .map(|pick| rule_crossings(pick.leader(), index))
        .sum();
    let new_rules: usize = spots
        .iter()
        .map(|spot| rule_crossings((spot.tip, single_form.end(spot.center, spot.tip)), index))
        .sum();
    (new_cross <= old_cross && new_dims <= old_dims && new_rules <= old_rules).then_some(spots)
}

pub(super) fn flatten(picks: Vec<Pick<'_>>, field: &Field<'_>, index: &Index<'_>) -> Vec<Spot> {
    let mut out = Vec::with_capacity(picks.len());
    for side in [Side::Left, Side::Top, Side::Right, Side::Bottom] {
        let mut side_picks: Vec<&Pick<'_>> = picks.iter().filter(|p| p.side == side).collect();
        side_picks.sort_by(|a, b| a.turn().1.total_cmp(&b.turn().1));
        if let Some(flat) = try_flatten_side(&side_picks, side, field, index, &picks) {
            out.extend(flat);
        } else {
            out.extend(side_picks.into_iter().map(|pick| Spot {
                numbers: pick.wish.numbers.clone(),
                up: pick.side == Side::Top,
                tip: pick.tip,
                center: pick.center,
            }));
        }
    }
    out
}

#[cfg(test)]
#[path = "rail.test.rs"]
mod tests;
