pub(crate) use crate::layout::check::clash::{Plate, Rule};
pub(crate) use crate::ink::flat::{Box2, Ink, P2};
use crate::project::part::ring::index::Index;
use crate::project::part::ring::{CLOSE, Field, Form, LONG, Pick, SIDES, STRUCK, Side, Tip, crossed, tight};

const OPEN: f64 = 300.0;
const CUT: f64 = 450.0;
const DIM_CUT: f64 = 1800.0;
const OUTLINE_CUT: f64 = 450.0;
const INSIDE: f64 = 2.0;
const INNER: f64 = 1.5;
const AXIS_PAD: f64 = 0.104_528_463_267_653_46;
const AXIS_COST: f64 = 45.0;
const BAD_REACH: f64 = 1.8;
const BAD_CROSS: usize = 2;
const COINCIDENT: f64 = 900.0;
const COINCIDENT_CROSS: f64 = 0.05;
const COINCIDENT_DIST: f64 = 0.8;
const HATCH_CROSS: f64 = 650.0;
const HATCH_MM: f64 = 6.0;
const HATCH_MIN_LEN: f64 = 0.5;
pub(crate) const COINCIDENT_OVERLAP: f64 = 8.0;

pub(crate) fn coincident_outline(leader: (P2, P2), rule: (P2, P2)) -> bool {
    let (a, b) = leader;
    let (c, d) = rule;
    let len1 = a.to(b);
    let len2 = c.to(d);
    if len1 < COINCIDENT_OVERLAP || len2 < COINCIDENT_OVERLAP {
        return false;
    }
    let d1 = P2::new((b.x - a.x) / len1, (b.y - a.y) / len1);
    let d2 = P2::new((d.x - c.x) / len2, (d.y - c.y) / len2);
    if d1.x.mul_add(d2.y, -(d1.y * d2.x)).abs() >= COINCIDENT_CROSS {
        return false;
    }
    let p0 = (c.x - a.x).mul_add(d1.x, (c.y - a.y) * d1.y);
    let p1 = (d.x - a.x).mul_add(d1.x, (d.y - a.y) * d1.y);
    let lo = p0.min(p1).max(0.0);
    let hi = p0.max(p1).min(len1);
    if hi - lo < COINCIDENT_OVERLAP {
        return false;
    }
    let mid = a.along(d1, 0.5 * (lo + hi));
    let dist = (mid.x - c.x).mul_add(-d2.y, (mid.y - c.y) * d2.x).abs();
    dist <= COINCIDENT_DIST
}

fn inside_length((a, b): (P2, P2), area: Box2) -> f64 {
    let mut lo = 0.0_f64;
    let mut hi = 1.0_f64;
    for (from, by, low, high) in [
        (a.x, b.x - a.x, area.low.x, area.high.x),
        (a.y, b.y - a.y, area.low.y, area.high.y),
    ] {
        if by.abs() < 1e-9 {
            if from < low || from > high {
                return 0.0;
            }
            continue;
        }
        let (s, t) = ((low - from) / by, (high - from) / by);
        lo = lo.max(s.min(t));
        hi = hi.min(s.max(t));
        if lo >= hi {
            return 0.0;
        }
    }
    (hi - lo) * a.to(b)
}

pub(crate) fn axis_penalty(way: P2) -> f64 {
    let hv = way.x.abs().min(way.y.abs());
    if hv < AXIS_PAD {
        AXIS_COST * (1.0 - hv / AXIS_PAD)
    } else {
        0.0
    }
}

pub(crate) fn seg_penalty((a, b): (P2, P2), index: &Index<'_>) -> f64 {
    let mut cost = 0.0;
    let lbox = Box2::spanned(a, b).padded(1.0);
    index.outlines_in(lbox, |rule| {
        if coincident_outline((a, b), rule) {
            cost += COINCIDENT;
        }
        if crossed((a, b), rule) {
            cost += OUTLINE_CUT;
        }
        false
    });
    let leader = Rule {
        a,
        b,
        ink: Ink::Dim,
    };
    index.texts_in(lbox, |text| {
        if text.span(&leader, -0.8).is_some() {
            cost += STRUCK;
        }
        false
    });
    index.rules_in(lbox, |rule| {
        if crossed((a, b), rule) {
            cost += CUT;
        }
        false
    });
    index.dims_in(lbox, |rule| {
        if crossed((a, b), rule) {
            cost += DIM_CUT;
        }
        false
    });
    index.hatches_in(Box2::spanned(a, b).padded(0.0), |region| {
        let len = region.crossed_len(a, b);
        if len > HATCH_MIN_LEN {
            cost += HATCH_MM.mul_add(len, HATCH_CROSS);
        }
        false
    });
    cost
}

pub(crate) fn leader_cost_memo(
    field: &Field<'_>,
    tip: &Tip,
    place: P2,
    form: Form,
    side: Side,
    index: &Index<'_>,
    memo: &mut crate::project::part::ring::cache::Memo<'_>,
) -> f64 {
    leader_cost_memo_capped(field, tip, (place, form, side), index, memo, f64::INFINITY)
}

pub(crate) fn leader_cost_memo_capped(
    field: &Field<'_>,
    tip: &Tip,
    (place, form, side): (P2, Form, Side),
    index: &Index<'_>,
    memo: &mut crate::project::part::ring::cache::Memo<'_>,
    limit: f64,
) -> f64 {
    let end = form.end(place, tip.at);
    let way = tip.at.way(end);
    let length = tip.at.to(end);
    let reach = field.reach(tip.at);
    let inside = inside_length((tip.at, end), field.area);
    let inside_excess = (inside - reach).max(0.0);
    let mut cost = LONG.mul_add((length - reach).max(0.0), length)
        + INSIDE * inside_excess
        + INNER * inside
        + axis_penalty(way);
    if form.own((tip.at, end), place, side) {
        cost += STRUCK;
    }
    for along in &tip.beside {
        cost += 12.0;
        if way.dot(along.left()).abs() < CLOSE {
            cost += 60.0;
        }
    }
    if field.hatched && (way.x.abs() - way.y.abs()).abs() < 0.12 {
        cost += 25.0;
    }
    if cost >= limit {
        return f64::MAX;
    }
    cost + memo.penalty(tip.at, end, index)
}

pub(crate) fn leader_cost(
    field: &Field<'_>,
    tip: &Tip,
    place: P2,
    form: Form,
    side: Side,
    index: &Index<'_>,
) -> f64 {
    leader_cost_capped(field, tip, place, form, side, index, f64::INFINITY)
}

pub(crate) fn leader_cost_capped(
    field: &Field<'_>,
    tip: &Tip,
    place: P2,
    form: Form,
    side: Side,
    index: &Index<'_>,
    limit: f64,
) -> f64 {
    let end = form.end(place, tip.at);
    let way = tip.at.way(end);
    let length = tip.at.to(end);
    let reach = field.reach(tip.at);
    let inside = inside_length((tip.at, end), field.area);
    let inside_excess = (inside - reach).max(0.0);
    let mut cost = LONG.mul_add((length - reach).max(0.0), length)
        + INSIDE * inside_excess
        + INNER * inside
        + axis_penalty(way);
    if form.own((tip.at, end), place, side) {
        cost += STRUCK;
    }
    for along in &tip.beside {
        cost += 12.0;
        if way.dot(along.left()).abs() < CLOSE {
            cost += 60.0;
        }
    }
    if field.hatched && (way.x.abs() - way.y.abs()).abs() < 0.12 {
        cost += 25.0;
    }
    if cost >= limit {
        return f64::MAX;
    }
    let lbox = Box2::spanned(tip.at, end).padded(1.0);
    if index.outlines_in(lbox, |rule| {
        if coincident_outline((tip.at, end), rule) {
            cost += COINCIDENT;
        }
        if crossed((tip.at, end), rule) {
            cost += OUTLINE_CUT;
        }
        cost >= limit
    }) {
        return f64::MAX;
    }
    let leader = Rule {
        a: tip.at,
        b: end,
        ink: Ink::Dim,
    };
    if index.texts_in(lbox, |text| {
        if text.span(&leader, -0.8).is_some() {
            cost += STRUCK;
            return cost >= limit;
        }
        false
    }) {
        return f64::MAX;
    }
    if index.rules_in(lbox, |rule| {
        if crossed((tip.at, end), rule) {
            cost += CUT;
            return cost >= limit;
        }
        false
    }) {
        return f64::MAX;
    }
    if index.dims_in(lbox, |rule| {
        if crossed((tip.at, end), rule) {
            cost += DIM_CUT;
            return cost >= limit;
        }
        false
    }) {
        return f64::MAX;
    }
    if index.hatches_in(Box2::spanned(tip.at, end).padded(0.0), |region| {
        let len = region.crossed_len(tip.at, end);
        if len > HATCH_MIN_LEN {
            cost += HATCH_MM.mul_add(len, HATCH_CROSS);
            return cost >= limit;
        }
        false
    }) {
        return f64::MAX;
    }
    cost
}

pub(crate) fn struck(pick: &Pick<'_>, index: &Index<'_>) -> bool {
    let (a, b) = pick.leader();
    let leader = Rule {
        a,
        b,
        ink: Ink::Dim,
    };
    index.texts_in(Box2::spanned(a, b).padded(1.0), |text| {
        text.span(&leader, -0.8).is_some()
    })
}

pub(crate) fn bad_route(pick: &Pick<'_>, field: &Field<'_>, index: &Index<'_>) -> bool {
    let (a, b) = pick.leader();
    if a.to(b) > BAD_REACH * field.reach(a) {
        return true;
    }
    let lbox = Box2::spanned(a, b).padded(1.0);
    if index.outlines_in(lbox, |rule| coincident_outline((a, b), rule)) {
        return true;
    }
    if index.hatches_in(Box2::spanned(a, b).padded(0.0), |region| {
        region.crossed_len(a, b) > HATCH_MIN_LEN
    }) {
        return true;
    }
    if index.dims_in(lbox, |rule| crossed((a, b), rule)) {
        return true;
    }
    let mut cuts = 0_usize;
    index.rules_in(lbox, |rule| {
        if crossed((a, b), rule) {
            cuts += 1;
        }
        cuts >= BAD_CROSS
    })
}

pub(crate) fn covers(space: Box2, text: &Plate) -> bool {
    let (low, high) = (space.low, space.high);
    let corners = [low, P2::new(high.x, low.y), high, P2::new(low.x, high.y)];
    let next = corners.iter().cycle().skip(1);
    let mut edges = corners.iter().zip(next).map(|(a, b)| Rule {
        a: *a,
        b: *b,
        ink: Ink::Dim,
    });
    let middle = P2::new(f64::midpoint(low.x, high.x), f64::midpoint(low.y, high.y));
    text.holds(middle, 0.0) || edges.any(|edge| text.span(&edge, 0.0).is_some())
}

pub(crate) fn pick_hits_obstacle(
    pick: &Pick<'_>,
    leader: (P2, P2),
    space: Box2,
    index: &Index<'_>,
) -> bool {
    let lbox = Box2::spanned(leader.0, leader.1).padded(2.0);
    let pad = 0.8 + 1e-6;
    let qbox = Box2 {
        low: P2::new(
            lbox.low.x.max(space.low.x - pad),
            lbox.low.y.max(space.low.y - pad),
        ),
        high: P2::new(
            lbox.high.x.min(space.high.x + pad),
            lbox.high.y.min(space.high.y + pad),
        ),
    };
    let hits_rule = qbox.low.x <= qbox.high.x
        && qbox.low.y <= qbox.high.y
        && index.rules_in(qbox, |rule| pick.holds(rule));
    hits_rule || index.texts_in(space, |text| covers(space, text))
}

pub(crate) fn pair_cost(
    a: (&Pick<'_>, Box2, (P2, P2), Box2),
    b: (&Pick<'_>, Box2, (P2, P2), Box2),
) -> f64 {
    if !a.1.meets(b.1) {
        return 0.0;
    }
    let near = b.0.holds(a.2) || a.0.holds(b.2);
    let over = a.3.meets(b.3);
    let hit = if near || over || crossed(a.2, b.2) {
        STRUCK
    } else {
        0.0
    };
    hit + tight(a.2, b.2)
}

pub(crate) fn pick_unary_memo(
    pick: &Pick<'_>,
    (leader, space): ((P2, P2), Box2),
    field: &Field<'_>,
    index: &Index<'_>,
    memo: &mut crate::project::part::ring::cache::Memo<'_>,
    limit: f64,
) -> f64 {
    let tip = pick.wish.tips.iter().find(|tip| tip.at == pick.tip);
    let extra = tip.map_or(0.0, |tip| {
        leader_cost_memo_capped(
            field,
            tip,
            (pick.center, pick.form, pick.side),
            index,
            memo,
            limit,
        )
    });
    if extra >= limit {
        return f64::MAX;
    }
    let obstacle = if pick_hits_obstacle(pick, leader, space, index) {
        STRUCK
    } else {
        0.0
    };
    extra + obstacle
}

pub(crate) fn total_with(picks: &[Pick<'_>], field: &Field<'_>, index: &Index<'_>) -> f64 {
    bounded_with(picks, field, index, f64::MAX)
}

pub(crate) fn bounded_with(
    picks: &[Pick<'_>],
    field: &Field<'_>,
    index: &Index<'_>,
    most: f64,
) -> f64 {
    bounded_inner(picks, field, index, most, None)
}

pub(crate) fn bounded_memo(
    picks: &[Pick<'_>],
    field: &Field<'_>,
    index: &Index<'_>,
    most: f64,
    memo: &mut crate::project::part::ring::cache::Memo<'_>,
) -> f64 {
    bounded_inner(picks, field, index, most, Some(memo))
}

fn bounded_inner(
    picks: &[Pick<'_>],
    field: &Field<'_>,
    index: &Index<'_>,
    most: f64,
    mut memo: Option<&mut crate::project::part::ring::cache::Memo<'_>>,
) -> f64 {
    let mut used = [false; 4];
    for pick in picks {
        for (slot, side) in used.iter_mut().zip(SIDES) {
            if pick.side == side {
                *slot = true;
            }
        }
    }
    let open_cost = if field.form.stand == crate::project::part::ring::Stand::Circle {
        0.0
    } else {
        OPEN
    };
    let mut sum = used.iter().filter(|u| **u).fold(0.0, |sum, _| sum + open_cost);
    let mut cache: Vec<(Box2, (P2, P2), Box2)> = Vec::with_capacity(picks.len());
    for pick in picks {
        let leader = pick.leader();
        let space = pick.space();
        let area = pick.area();
        cache.push((area, leader, space));
    }
    for (idx, pick) in picks.iter().enumerate() {
        if sum > most {
            return f64::MAX;
        }
        let Some(&(area, leader, space)) = cache.get(idx) else {
            continue;
        };
        let tip = pick.wish.tips.iter().find(|tip| tip.at == pick.tip);
        let limit = if most.is_finite() {
            most - sum
        } else {
            f64::INFINITY
        };
        let extra = tip.map_or(0.0, |tip| match memo.as_deref_mut() {
            Some(memo) => leader_cost_memo_capped(
                field,
                tip,
                (pick.center, pick.form, pick.side),
                index,
                memo,
                limit,
            ),
            None => leader_cost_capped(field, tip, pick.center, pick.form, pick.side, index, limit),
        });
        if extra >= limit {
            return f64::MAX;
        }
        sum += extra;
        if pick_hits_obstacle(pick, leader, space, index) {
            sum += STRUCK;
        }
        for (other, &(other_area, other_leader, other_space)) in
            picks.iter().zip(&cache).skip(idx + 1)
        {
            sum += pair_cost(
                (pick, area, leader, space),
                (other, other_area, other_leader, other_space),
            );
        }
    }
    sum
}
