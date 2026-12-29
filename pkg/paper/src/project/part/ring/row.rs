pub(crate) use crate::layout::check::clash::map::seg_hits_box;
pub(crate) use crate::ink::flat::{Box2, P2};
pub(crate) use crate::ink::norm::Number;
use crate::project::part::ring::index::Index;
use crate::project::part::ring::weigh::covers;
use crate::project::part::ring::{Field, Form, Pick, SIDES, Side};

pub(crate) const MIN_GAP: f64 = 0.5;
pub(crate) const FRAME_PAD: f64 = 5.0;
const CLEAR_STEPS: [f64; 10] = [2.0, 4.0, 6.0, 9.0, 12.0, 16.0, 21.0, 27.0, 34.0, 42.0];

pub(crate) fn inset_frame(inner: Box2) -> Box2 {
    let mid_x = f64::midpoint(inner.low.x, inner.high.x);
    let mid_y = f64::midpoint(inner.low.y, inner.high.y);
    let lx = (inner.low.x + FRAME_PAD).min(mid_x);
    let hx = (inner.high.x - FRAME_PAD).max(mid_x);
    let ly = (inner.low.y + FRAME_PAD).min(mid_y);
    let hy = (inner.high.y - FRAME_PAD).max(mid_y);
    Box2 {
        low: P2::new(lx, ly),
        high: P2::new(hx, hy),
    }
}

fn fits_inside(space: Box2, bound: Box2) -> bool {
    space.low.x >= bound.low.x - 1e-6
        && space.high.x <= bound.high.x + 1e-6
        && space.low.y >= bound.low.y - 1e-6
        && space.high.y <= bound.high.y + 1e-6
}

fn clamp_center_to(center: P2, form: Form, side: Side, bound: Box2) -> P2 {
    let rel = form.space(P2::default(), side);
    let min_x = bound.low.x - rel.low.x;
    let max_x = bound.high.x - rel.high.x;
    let min_y = bound.low.y - rel.low.y;
    let max_y = bound.high.y - rel.high.y;
    let x = if min_x <= max_x {
        center.x.clamp(min_x, max_x)
    } else {
        f64::midpoint(min_x, max_x)
    };
    let y = if min_y <= max_y {
        center.y.clamp(min_y, max_y)
    } else {
        f64::midpoint(min_y, max_y)
    };
    P2::new(x, y)
}

const fn fallback_sides(side: Side) -> [Side; 3] {
    match side {
        Side::Top => [Side::Bottom, Side::Right, Side::Left],
        Side::Bottom => [Side::Top, Side::Right, Side::Left],
        Side::Left => [Side::Right, Side::Top, Side::Bottom],
        Side::Right => [Side::Left, Side::Top, Side::Bottom],
    }
}

fn spot_side(spot: &crate::project::part::ring::Spot, area: Box2) -> Side {
    let mid_x = f64::midpoint(area.low.x, area.high.x);
    let mid_y = f64::midpoint(area.low.y, area.high.y);
    if spot.center.y >= area.high.y - 1e-6 && spot.up {
        Side::Top
    } else if spot.center.y <= area.low.y + 1e-6 {
        Side::Bottom
    } else if spot.center.x <= area.low.x + 1e-6 {
        Side::Left
    } else if spot.center.x >= area.high.x - 1e-6 {
        Side::Right
    } else if (spot.center.y - mid_y).abs() >= (spot.center.x - mid_x).abs() {
        if spot.up { Side::Top } else { Side::Bottom }
    } else if spot.center.x < mid_x {
        Side::Left
    } else {
        Side::Right
    }
}

pub(crate) fn clamp_picks_to(picks: &mut [Pick<'_>], field: &Field<'_>, bound: Box2) {
    let open = field.open();
    for pick in picks.iter_mut() {
        if fits_inside(pick.space(), bound) {
            continue;
        }
        let mut flipped = None;
        for alt in fallback_sides(pick.side) {
            if !open.contains(&alt) {
                continue;
            }
            let cand = field.straight(alt, pick.tip);
            let clamped = clamp_center_to(cand, pick.form, alt, bound);
            if fits_inside(pick.form.space(cand, alt), bound) {
                flipped = Some((alt, cand));
                break;
            }
            if flipped.is_none() && fits_inside(pick.form.space(clamped, alt), bound) {
                flipped = Some((alt, clamped));
            }
        }
        if let Some((alt, center)) = flipped {
            pick.side = alt;
            pick.center = center;
        } else {
            pick.center = clamp_center_to(pick.center, pick.form, pick.side, bound);
        }
    }
    part_in(picks, Some(bound));
    for pick in picks.iter_mut() {
        pick.center = clamp_center_to(pick.center, pick.form, pick.side, bound);
    }
}

pub(crate) fn clamp_spots_to(
    spots: &mut [crate::project::part::ring::Spot],
    area: Box2,
    form: Form,
    bound: Box2,
) {
    for spot in spots.iter_mut() {
        let side = spot_side(spot, area);
        let form = form.many(spot.numbers.len());
        spot.center = clamp_center_to(spot.center, form, side, bound);
        spot.up = matches!(side, Side::Top);
    }
}

pub(crate) fn axis_span(form: Form, side: Side) -> (f64, f64) {
    let space = form.space(P2::default(), side);
    if side.level() {
        (-space.low.x, space.high.x)
    } else {
        (-space.low.y, space.high.y)
    }
}

fn space_blocked(space: Box2, index: &Index<'_>) -> bool {
    index.texts_in(space, |text| covers(space, text))
        || index.rules_in(space, |rule| seg_hits_box(rule.0, rule.1, space))
}

pub(crate) fn spread_for(
    wanted: &[f64],
    forms: &[Form],
    (low, high): (f64, f64),
    side: Side,
) -> Vec<f64> {
    let Some(first) = forms.first().copied() else {
        return Vec::new();
    };
    let n = forms.len();
    if n == 1 {
        let (neg, pos) = axis_span(first, side);
        let lo = low + neg;
        let hi = high - pos;
        let place = wanted.first().copied().unwrap_or(f64::midpoint(low, high));
        let clamped = if lo <= hi {
            place.clamp(lo, hi)
        } else {
            f64::midpoint(low, high)
        };
        return vec![clamped];
    }
    let spans: Vec<(f64, f64)> = forms.iter().map(|form| axis_span(*form, side)).collect();
    let uniform = spans.iter().all(|span| {
        spans
            .first()
            .is_some_and(|head| (span.0 - head.0).abs() < 1e-9 && (span.1 - head.1).abs() < 1e-9)
    });
    if uniform {
        let (neg, pos) = spans.first().copied().unwrap_or((0.0, 0.0));
        let count = wanted.iter().fold(0.0, |sum, _| sum + 1.0);
        let middle = wanted.iter().sum::<f64>() / f64::max(count, 1.0);
        let mean = (count - 1.0) / 2.0;
        let places = || {
            wanted.iter().scan(-1.0, |at, want| {
                *at += 1.0;
                Some((*at - mean, want - middle))
            })
        };
        let spread_sum: f64 = places().map(|(at, _)| at * at).sum();
        let lean: f64 = places().map(|(at, want)| at * want).sum();
        let most = (high - low) / (count - 1.0).max(1.0);
        let Number {
            step,
            widest,
            least,
            ..
        } = first.rule;
        let by = first.height();
        let min_step = (neg + pos + MIN_GAP).max(by * least);
        let wish = (lean / spread_sum.max(1e-9)).clamp(by * step, by * widest);
        let pitch = wish.min(most).floor().max(min_step);
        let half = pitch * mean;
        let start = if 2.0 * half > high - low {
            f64::midpoint(low, high)
        } else {
            middle.clamp(low + half, high - half)
        };
        return places().map(|(at, _)| at.mul_add(pitch, start)).collect();
    }
    let mut places = wanted.to_vec();
    for idx in 1..n {
        let (Some(prev_span), Some(curr_span)) = (spans.get(idx - 1), spans.get(idx)) else {
            continue;
        };
        let min_dist = prev_span.1 + MIN_GAP + curr_span.0;
        let prev_pos = places.get(idx - 1).copied();
        if let (Some(prev_pos), Some(curr_pos)) = (prev_pos, places.get_mut(idx))
            && *curr_pos < prev_pos + min_dist
        {
            *curr_pos = prev_pos + min_dist;
        }
    }
    let want_mid = wanted.iter().sum::<f64>() / f64::from(u32::try_from(n).unwrap_or(1));
    let got_mid = places.iter().sum::<f64>() / f64::from(u32::try_from(n).unwrap_or(1));
    let mut shift = want_mid - got_mid;
    let first_neg = spans.first().map_or(0.0, |s| s.0);
    let last_pos = spans.last().map_or(0.0, |s| s.1);
    let lo_edge = places.first().map_or(low, |p| p - first_neg);
    let hi_edge = places.last().map_or(high, |p| p + last_pos);
    let total_span = hi_edge - lo_edge;
    if total_span <= high - low {
        let min_shift = low - lo_edge;
        let max_shift = high - hi_edge;
        shift = shift.clamp(min_shift, max_shift);
    } else {
        shift = low - lo_edge;
    }
    for pos in &mut places {
        *pos += shift;
    }
    places
}

fn slot_blocked(center: P2, form: Form, side: Side, tip: P2, index: &Index<'_>) -> bool {
    space_blocked(form.space(center, side), index)
        || form.own((tip, form.end(center, tip)), center, side)
}

pub(crate) fn clear_along(
    places: &mut [f64],
    forms: &[Form],
    tips: &[P2],
    area: Box2,
    side: Side,
    index: &Index<'_>,
) {
    let (low, high) = side.span(area);
    let spans: Vec<(f64, f64)> = forms.iter().map(|form| axis_span(*form, side)).collect();
    for idx in 0..places.len() {
        let (Some(&cur), Some(&form), Some(&tip), Some(&span)) = (
            places.get(idx),
            forms.get(idx),
            tips.get(idx),
            spans.get(idx),
        ) else {
            continue;
        };
        let center = side.place(area, cur, form.out(side));
        if !slot_blocked(center, form, side, tip, index) {
            continue;
        }
        let lower_bound = if idx > 0 {
            let prev_pos = places.get(idx - 1).copied().unwrap_or(low);
            let prev_hi = spans.get(idx - 1).map_or(0.0, |s| s.1);
            prev_pos + prev_hi + MIN_GAP + span.0
        } else {
            low + span.0
        };
        let upper_bound = if idx + 1 < places.len() {
            let next_pos = places.get(idx + 1).copied().unwrap_or(high);
            let next_lo = spans.get(idx + 1).map_or(0.0, |s| s.0);
            next_pos - next_lo - MIN_GAP - span.1
        } else {
            high - span.1
        };
        if lower_bound > upper_bound {
            continue;
        }
        let mut chosen = None;
        for step in CLEAR_STEPS {
            for candidate in [cur + step, cur - step] {
                if candidate < lower_bound || candidate > upper_bound {
                    continue;
                }
                let at = side.place(area, candidate, form.out(side));
                if !slot_blocked(at, form, side, tip, index) {
                    chosen = Some(candidate);
                    break;
                }
            }
            if chosen.is_some() {
                break;
            }
        }
        if let (Some(better), Some(slot)) = (chosen, places.get_mut(idx)) {
            *slot = better;
        }
    }
}

pub(crate) fn even(picks: &mut [Pick<'_>], area: Box2, side: Side, index: &Index<'_>) {
    let mut order: Vec<usize> = picks
        .iter()
        .enumerate()
        .filter(|(_, pick)| pick.side == side)
        .map(|(idx, _)| idx)
        .collect();
    if order.is_empty() {
        return;
    }
    order.sort_by(|&a, &b| {
        let (Some(pa), Some(pb)) = (picks.get(a), picks.get(b)) else {
            return std::cmp::Ordering::Equal;
        };
        side.along(pa.center)
            .total_cmp(&side.along(pb.center))
            .then(side.along(pa.tip).total_cmp(&side.along(pb.tip)))
    });
    let wanted: Vec<f64> = order
        .iter()
        .filter_map(|&idx| picks.get(idx))
        .map(|pick| side.along(pick.tip) + pick.form.lean(side))
        .collect();
    let forms: Vec<Form> = order
        .iter()
        .filter_map(|&idx| picks.get(idx))
        .map(|pick| pick.form)
        .collect();
    let tips: Vec<P2> = order
        .iter()
        .filter_map(|&idx| picks.get(idx))
        .map(|pick| pick.tip)
        .collect();
    let mut places = spread_for(&wanted, &forms, side.span(area), side);
    clear_along(&mut places, &forms, &tips, area, side, index);
    for (idx, place) in order.into_iter().zip(places) {
        if let Some(pick) = picks.get_mut(idx) {
            pick.center = side.place(area, place, pick.form.out(side));
        }
    }
}

pub(crate) fn settle(picks: &mut [Pick<'_>], area: Box2, index: &Index<'_>) {
    for side in SIDES {
        even(picks, area, side, index);
    }
    part_in(picks, Some(area));
}

fn part_axis(picks: &mut [Pick<'_>], side: Side, area: Option<Box2>) {
    let mut order: Vec<usize> = picks
        .iter()
        .enumerate()
        .filter(|(_, pick)| pick.side == side)
        .map(|(idx, _)| idx)
        .collect();
    if order.len() < 2 {
        return;
    }
    let level = side.level();
    order.sort_by(|&a, &b| {
        let (Some(pa), Some(pb)) = (picks.get(a), picks.get(b)) else {
            return std::cmp::Ordering::Equal;
        };
        side.along(pa.center)
            .total_cmp(&side.along(pb.center))
            .then(side.along(pa.tip).total_cmp(&side.along(pb.tip)))
    });
    let orig_first_low = order
        .first()
        .and_then(|&idx| picks.get(idx))
        .map_or(0.0, |pick| {
            let s = pick.space();
            if level { s.low.x } else { s.low.y }
        });
    let (mut row_lo, mut row_hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for &idx in &order {
        if let Some(pick) = picks.get(idx) {
            let s = pick.space();
            let (lo, hi) = if level {
                (s.low.y, s.high.y)
            } else {
                (s.low.x, s.high.x)
            };
            row_lo = row_lo.min(lo);
            row_hi = row_hi.max(hi);
        }
    }
    let lower_side = if level { Side::Left } else { Side::Bottom };
    let neighbor_floor = picks
        .iter()
        .filter(|other| other.side == lower_side)
        .filter_map(|other| {
            let s = other.space();
            let (other_lo, other_hi, other_end) = if level {
                (s.low.y, s.high.y, s.high.x)
            } else {
                (s.low.x, s.high.x, s.high.y)
            };
            let cross_overlaps = other_lo < row_hi + MIN_GAP && other_hi > row_lo - MIN_GAP;
            (cross_overlaps && other_end <= orig_first_low + 1e-6).then_some(other_end + MIN_GAP)
        })
        .reduce(f64::max);

    let mut prev_high: Option<f64> = None;
    let mut max_over = 0.0_f64;
    for &idx in &order {
        let Some(pick) = picks.get_mut(idx) else {
            continue;
        };
        let orig = side.along(pick.center);
        let space = pick.space();
        let low = if level { space.low.x } else { space.low.y };
        if let Some(limit) = prev_high {
            let needed = limit + MIN_GAP;
            if low < needed {
                let delta = needed - low;
                if level {
                    pick.center.x += delta;
                } else {
                    pick.center.y += delta;
                }
            }
        }
        let moved = side.along(pick.center);
        max_over = max_over.max(moved - orig);
        let updated = pick.space();
        prev_high = Some(if level {
            updated.high.x
        } else {
            updated.high.y
        });
    }
    if max_over > 0.0 {
        let first_low = order
            .first()
            .and_then(|&idx| picks.get(idx))
            .map_or(0.0, |pick| {
                let s = pick.space();
                if level { s.low.x } else { s.low.y }
            });
        let area_floor = area.map_or(orig_first_low, |bounds| {
            let bound = if level { bounds.low.x } else { bounds.low.y };
            bound.min(orig_first_low)
        });
        let floor = neighbor_floor.map_or(area_floor, |n| n.max(area_floor));
        let max_drop = (first_low - floor).max(0.0);
        let shift = (max_over / 2.0).min(max_drop);
        if shift > 0.0 {
            for &idx in &order {
                if let Some(pick) = picks.get_mut(idx) {
                    if level {
                        pick.center.x -= shift;
                    } else {
                        pick.center.y -= shift;
                    }
                }
            }
        }
    }
}

pub(crate) fn part_in(picks: &mut [Pick<'_>], area: Option<Box2>) {
    for side in SIDES {
        part_axis(picks, side, area);
    }
}
