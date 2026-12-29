mod apart;
mod cache;
mod form;
mod free;
mod group;
mod index;
mod rail;
mod row;
mod weigh;

use crate::part::ring::cache::{FastMap, Memo, best_tips as precompute_tips, merge_into};
pub(crate) use crate::part::ring::form::{Form, Stand};
use crate::part::ring::group::{COAXIAL_TOL, GROUP_THRESHOLD, stack_coaxial_fasteners as stacked};
pub(crate) use crate::part::ring::index::HatchRegion;
use crate::part::ring::index::Index;
pub(crate) use crate::part::ring::row::inset_frame;
use crate::part::ring::row::{part_in, settle};
pub(crate) use crate::part::ring::weigh::COINCIDENT_OVERLAP;
use crate::part::ring::weigh::{
    bad_route, bounded_memo, bounded_with, leader_cost, leader_cost_memo_capped, struck, total_with,
};

pub(crate) use crate::check::clash::Plate;
pub(crate) use crate::ink::flat::{Box2, P2, near};
pub(crate) use crate::view::share::share;

const ROOM: f64 = 20.0;
const ROUNDS: usize = 6;
const STEEP: f64 = 0.35;
const CLOSE: f64 = 0.06;
const APART: f64 = 3.0;
const STRUCK: f64 = 2000.0;
const FEW: usize = 2;
const LONG: f64 = 2.0;
const SLIDES: [f64; 14] = [
    -3.0, 3.0, -6.0, 6.0, -10.0, 10.0, -15.0, 15.0, -22.0, 22.0, -30.0, 30.0, -40.0, 40.0,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Side {
    Top,
    Bottom,
    Left,
    Right,
}

const SIDES: [Side; 4] = [Side::Top, Side::Right, Side::Left, Side::Bottom];

#[derive(Clone, Debug)]
pub(crate) struct Tip {
    pub(crate) at: P2,
    pub(crate) beside: Vec<P2>,
}

#[derive(Clone, Debug)]
pub(crate) struct Wish {
    pub(crate) numbers: Vec<usize>,
    pub(crate) tips: Vec<Tip>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Spot {
    pub(crate) numbers: Vec<usize>,
    pub(crate) up: bool,
    pub(crate) tip: P2,
    pub(crate) center: P2,
}

pub(crate) struct Field<'a> {
    pub(crate) area: Box2,
    pub(crate) rules: &'a [(P2, P2)],
    pub(crate) outlines: &'a [(P2, P2)],
    pub(crate) texts: &'a [Plate],
    pub(crate) hatched: bool,
    pub(crate) form: Form,
    pub(crate) shut: [bool; 4],
}

impl Side {
    const fn slot(self) -> usize {
        match self {
            Self::Top => 0,
            Self::Right => 1,
            Self::Left => 2,
            Self::Bottom => 3,
        }
    }
    const fn level(self) -> bool {
        matches!(self, Self::Top | Self::Bottom)
    }
    const fn along(self, p: P2) -> f64 {
        if self.level() { p.x } else { p.y }
    }
    fn place(self, area: Box2, s: f64, out: f64) -> P2 {
        match self {
            Self::Top => P2::new(s, area.high.y + out),
            Self::Bottom => P2::new(s, area.low.y - out),
            Self::Left => P2::new(area.low.x - out, s),
            Self::Right => P2::new(area.high.x + out, s),
        }
    }
    fn span(self, area: Box2) -> (f64, f64) {
        (self.along(area.low), self.along(area.high))
    }
    fn room(self, area: Box2) -> f64 {
        let (low, high) = self.span(area);
        ((high - low) / ROOM).floor().max(1.0)
    }
}

fn turn(a: P2, b: P2, c: P2) -> f64 {
    (b.x - a.x).mul_add(c.y - a.y, -((b.y - a.y) * (c.x - a.x)))
}

pub(crate) fn crossed((a, b): (P2, P2), (c, d): (P2, P2)) -> bool {
    turn(a, b, c) * turn(a, b, d) < 0.0 && turn(c, d, a) * turn(c, d, b) < 0.0
}

fn gap((a, b): (P2, P2), p: P2) -> f64 {
    near(a, b, p)
}

fn tight(one: (P2, P2), two: (P2, P2)) -> f64 {
    let free = gap(one, two.0).min(gap(two, one.0));
    if one.0.to(two.0) < 1e-6 {
        return 0.0;
    }
    (APART - free).max(0.0) * 100.0
}

impl Field<'_> {
    fn open(&self) -> Vec<Side> {
        let sides = SIDES.into_iter().zip(self.shut);
        sides.filter(|own| !own.1).map(|own| own.0).collect()
    }

    fn cost_for(&self, tip: &Tip, center: P2, form: Form, side: Side, index: &Index<'_>) -> f64 {
        leader_cost(self, tip, center, form, side, index)
    }

    fn reach(&self, tip: P2) -> f64 {
        let sides = SIDES.into_iter().zip(self.shut).filter(|own| !own.1);
        let near = sides.map(|(side, _)| tip.to(self.straight(side, tip)));
        near.fold(f64::INFINITY, f64::min)
    }

    fn straight(&self, side: Side, tip: P2) -> P2 {
        let (low, high) = side.span(self.area);
        let along = (side.along(tip) + self.form.lean(side)).clamp(low, high);
        side.place(self.area, along, self.form.out(side))
    }
}

type Choice = (f64, Side, P2);

#[derive(Clone)]
struct Pick<'w> {
    wish: &'w Wish,
    side: Side,
    tip: P2,
    center: P2,
    form: Form,
}

impl Pick<'_> {
    fn leader(&self) -> (P2, P2) {
        (self.tip, self.form.end(self.center, self.tip))
    }
    fn holds(&self, leader: (P2, P2)) -> bool {
        self.form.near(leader, self.center, self.side)
    }
    fn space(&self) -> Box2 {
        self.form.space(self.center, self.side)
    }
    fn area(&self) -> Box2 {
        let (tip, end) = self.leader();
        let all = Box2 {
            low: P2::new(tip.x.min(end.x), tip.y.min(end.y)),
            high: P2::new(tip.x.max(end.x), tip.y.max(end.y)),
        }
        .joined(self.space());
        Box2 {
            low: all.low.shift(-APART, -APART),
            high: all.high.shift(APART, APART),
        }
    }

    const fn turn(&self) -> (u8, f64) {
        match self.side {
            Side::Left => (0, self.center.y),
            Side::Top => (1, self.center.x),
            Side::Right => (2, -self.center.y),
            Side::Bottom => (3, -self.center.x),
        }
    }
}

fn sides<'w>(wishes: &'w [Wish], field: &Field<'_>, index: &Index<'_>) -> Vec<Pick<'w>> {
    let best = |wish: &Wish, side: Side| {
        let form = field.form.many(wish.numbers.len());
        wish.tips
            .iter()
            .map(|tip| {
                (
                    field.cost_for(tip, field.straight(side, tip.at), form, side, index),
                    tip.at,
                )
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
    };
    let mut open: Vec<(&Wish, Vec<Choice>)> = wishes
        .iter()
        .map(|wish| {
            let found = field
                .open()
                .into_iter()
                .filter_map(|side| best(wish, side).map(|(cost, tip)| (cost, side, tip)));
            let mut found: Vec<_> = found.collect();
            found.sort_by(|a, b| a.0.total_cmp(&b.0));
            (wish, found)
        })
        .filter(|(_, found)| !found.is_empty())
        .collect();
    let regret = |found: &[Choice]| match found {
        [first, second, ..] => second.0 - first.0,
        _ => f64::INFINITY,
    };
    open.sort_by(|a, b| regret(&b.1).total_cmp(&regret(&a.1)));
    let mut held = [0.0_f64; 4];
    let mut out = Vec::new();
    for (wish, found) in open {
        let crowd = |side: Side, held: &[f64; 4]| {
            let count = SIDES
                .iter()
                .zip(held)
                .find(|(known, _)| **known == side)
                .map_or(0.0, |(_, count)| *count);
            (count + 1.0 - side.room(field.area)).max(0.0) * ROOM * 2.0
        };
        let best = found
            .into_iter()
            .min_by(|a, b| (a.0 + crowd(a.1, &held)).total_cmp(&(b.0 + crowd(b.1, &held))));
        let Some((_, side, tip)) = best else { continue };
        for (known, count) in SIDES.iter().zip(&mut held) {
            if *known == side {
                *count += 1.0;
            }
        }
        out.push(Pick {
            wish,
            side,
            tip,
            center: field.straight(side, tip),
            form: field.form.many(wish.numbers.len()),
        });
    }
    out
}

fn untangle(picks: &mut [Pick<'_>], area: Box2) -> bool {
    let n = picks.len();
    if n < 2 {
        return false;
    }
    let mut leaders: Vec<(P2, P2)> = picks.iter().map(Pick::leader).collect();
    let mut dirty = vec![true; n];
    let mut swaps = 0usize;
    let limit = n.saturating_mul(4).max(16);
    let mut any = false;
    let mut cursor = 0usize;
    while swaps < limit {
        let mut checked = 0usize;
        let mut swapped = false;
        while checked < n {
            let i = (cursor + checked) % n;
            checked += 1;
            if !dirty.get(i).copied().unwrap_or(false) {
                continue;
            }
            let Some(a_tip) = picks.get(i).map(|p| p.tip) else {
                continue;
            };
            let Some(a_center) = picks.get(i).map(|p| p.center) else {
                continue;
            };
            let Some(&a_lead) = leaders.get(i) else {
                continue;
            };
            let mut found = None;
            for j in 0..n {
                if j == i {
                    continue;
                }
                let (Some(b), Some(&b_lead)) = (picks.get(j), leaders.get(j)) else {
                    continue;
                };
                if !crossed(a_lead, b_lead) {
                    continue;
                }
                let now = a_tip.to(a_center) + b.tip.to(b.center);
                let then = a_tip.to(b.center) + b.tip.to(a_center);
                if then < now - 1e-9 {
                    found = Some((j, a_center, b.center, b.side));
                    break;
                }
            }
            if let Some((j, first, second, two)) = found {
                let one = picks.get(i).map(|p| p.side);
                let mut trial = picks.to_vec();
                if let Some(pick) = trial.get_mut(i) {
                    (pick.center, pick.side) = (second, two);
                }
                if let (Some(one), Some(pick)) = (one, trial.get_mut(j)) {
                    (pick.center, pick.side) = (first, one);
                }
                part_in(&mut trial, Some(area));
                if apart::swap_overlaps(&trial, i, j) {
                    if let Some(flag) = dirty.get_mut(i) {
                        *flag = false;
                    }
                    continue;
                }
                picks.clone_from_slice(&trial);
                for (slot, pick) in leaders.iter_mut().zip(picks.iter()) {
                    *slot = pick.leader();
                }
                dirty.fill(true);
                cursor = i;
                swaps += 1;
                any = true;
                swapped = true;
                break;
            }
            if let Some(flag) = dirty.get_mut(i) {
                *flag = false;
            }
        }
        if !swapped {
            break;
        }
    }
    any
}

fn slide(picks: &mut [Pick<'_>], field: &Field<'_>, index: &Index<'_>, memo: &mut Memo<'_>) {
    for side in SIDES {
        if !picks.iter().any(|pick| pick.side == side) {
            continue;
        }
        let start: Vec<P2> = picks.iter().map(|pick| pick.center).collect();
        let put = |picks: &mut [Pick<'_>], by: f64| {
            for (pick, start) in picks.iter_mut().zip(&start) {
                if pick.side == side {
                    pick.center = if side.level() {
                        start.shift(by, 0.0)
                    } else {
                        start.shift(0.0, by)
                    };
                }
            }
        };
        let mut best = (
            bounded_memo(picks, field, index, f64::MAX, memo) - 50.0,
            0.0,
        );
        for by in SLIDES {
            put(picks, by);
            let cost = bounded_memo(picks, field, index, best.0, memo) + by.abs();
            if cost < best.0 {
                best = (cost, by);
            }
        }
        put(picks, best.1);
    }
}

fn better(
    picks: &mut [Pick<'_>],
    field: &Field<'_>,
    index: &Index<'_>,
    memo: &mut Memo<'_>,
) -> bool {
    let mut changed = false;
    for slot in 0..picks.len() {
        let Some(pick) = picks.get(slot) else {
            continue;
        };
        let old_tip = pick.tip;
        let others: Vec<((P2, P2), P2, Form, Side)> = picks
            .iter()
            .enumerate()
            .filter(|(other, _)| *other != slot)
            .map(|(_, pick)| (pick.leader(), pick.center, pick.form, pick.side))
            .collect();
        let mut best = (f64::MAX, None);
        for tip in &pick.wish.tips {
            let leader = (tip.at, pick.form.end(pick.center, tip.at));
            let way = leader.0.way(leader.1);
            let steep = if pick.side.level() { way.y } else { way.x };
            let flat = (STEEP - steep.abs()).max(0.0) * 200.0;
            let mut sum = flat + leader.0.to(leader.1);
            if sum >= best.0 {
                continue;
            }
            let mut pair_penalty = 0.0;
            for other in &others {
                if sum + pair_penalty >= best.0 {
                    break;
                }
                if crossed(leader, other.0) {
                    pair_penalty += STRUCK;
                }
                pair_penalty += tight(leader, other.0);
                if sum + pair_penalty < best.0 && other.2.near(leader, other.1, other.3) {
                    pair_penalty += STRUCK;
                }
            }
            if sum + pair_penalty >= best.0 {
                continue;
            }
            let budget = if best.0.is_finite() {
                best.0 - flat - pair_penalty
            } else {
                f64::INFINITY
            };
            let lc = leader_cost_memo_capped(
                field,
                tip,
                (pick.center, pick.form, pick.side),
                index,
                memo,
                budget,
            );
            if lc >= budget {
                continue;
            }
            sum = flat + pair_penalty + lc;
            if sum < best.0 {
                best = (sum, Some(tip.at));
            }
        }
        if let (Some(tip), Some(pick)) = (best.1, picks.get_mut(slot)) {
            if tip != old_tip {
                changed = true;
            }
            pick.tip = tip;
        }
    }
    changed
}

fn seat(picks: &mut [Pick<'_>], field: &Field<'_>, index: &Index<'_>, memo: &mut Memo<'_>) {
    for round in 0..ROUNDS {
        settle(picks, field.area, index);
        let u = untangle(picks, field.area);
        let b = better(picks, field, index, memo);
        if round > 0 && !u && !b {
            break;
        }
    }
    untangle(picks, field.area);
    part_in(picks, Some(field.area));
    slide(picks, field, index, memo);
}

fn turned<'w>(picks: Vec<Pick<'w>>, field: &Field<'_>, index: &Index<'_>) -> Vec<Pick<'w>> {
    let mut cost = total_with(&picks, field, index);
    let mut best = picks;
    let open = field.open();
    let mut shared = FastMap::default();
    let mut seed_memo = Memo::default();
    let best_tips = precompute_tips(&best, &open, field, index, &mut seed_memo);
    merge_into(&mut shared, seed_memo.into_local());
    for _ in 0..ROUNDS {
        let mut counts = [0_usize; 4];
        for pick in &best {
            if let Some(c) = counts.get_mut(pick.side.slot()) {
                *c += 1;
            }
        }
        let mut rows = counts.map(|c| c <= FEW);
        for pick in &best {
            let idx = pick.side.slot();
            if rows.get(idx).copied() == Some(false)
                && struck(pick, index)
                && let Some(flag) = rows.get_mut(idx)
            {
                *flag = true;
            }
        }
        let mut jobs: Vec<(usize, Side)> = Vec::new();
        for (slot, own) in best.iter().enumerate() {
            if rows.get(own.side.slot()) != Some(&true) && !bad_route(own, field, index) {
                continue;
            }
            for &side in &open {
                if side != own.side {
                    jobs.push((slot, side));
                }
            }
        }
        let try_one = |slot: usize, side: Side, limit: f64, base: &FastMap<_, _>| {
            let mut memo = Memo::with_base(base);
            let mut next = best.clone();
            if let Some(pick) = next.get_mut(slot) {
                pick.side = side;
                if let Some(tip) = best_tips
                    .get(slot)
                    .and_then(|r| r.get(side.slot()))
                    .copied()
                    .flatten()
                {
                    pick.tip = tip;
                }
                pick.center = field.straight(side, pick.tip);
            }
            seat(&mut next, field, index, &mut memo);
            let sum = bounded_memo(&next, field, index, limit, &mut memo);
            let hit = (sum < limit - 1e-9).then_some((sum, next));
            (hit, memo.into_local())
        };
        let results = if jobs.len() >= 4 {
            share(&jobs, |&(slot, side)| try_one(slot, side, cost, &shared))
        } else {
            jobs.iter()
                .map(|&(slot, side)| try_one(slot, side, cost, &shared))
                .collect()
        };
        let mut found = None;
        for (cand, local) in results {
            merge_into(&mut shared, local);
            if let Some((sum, next)) = cand
                && sum < cost - 1e-9
            {
                cost = sum;
                found = Some(next);
            }
        }
        let Some(next) = found else { break };
        best = next;
    }
    best
}

fn seated<'w>(wishes: &'w [Wish], field: &Field<'_>, index: &Index<'_>) -> Vec<Pick<'w>> {
    let mut picks = sides(wishes, field, index);
    let mut memo = Memo::default();
    seat(&mut picks, field, index, &mut memo);
    picks
}

fn closed(wishes: &[Wish], field: &Field<'_>, index: &Index<'_>) -> [bool; 4] {
    let [top, right, left, bottom] = field.shut;
    let cost = |shut: &[bool; 4]| {
        let field = Field {
            shut: *shut,
            ..*field
        };
        total_with(&seated(wishes, &field, index), &field, index)
    };
    let tries: Vec<[bool; 4]> = if field.form.short {
        [
            [true, right, left, bottom],
            [top, right, left, true],
            [true, right, left, true],
        ]
    } else {
        [
            [top, true, left, bottom],
            [top, right, true, bottom],
            [top, true, true, bottom],
        ]
    }
    .into_iter()
    .filter(|shut| shut.iter().any(|&s| !s))
    .collect();
    if tries.is_empty() {
        return field.shut;
    }
    let costs = share(&tries, cost);
    let best = tries.into_iter().zip(costs);
    best.min_by(|a, b| a.1.total_cmp(&b.1))
        .map_or(field.shut, |(shut, _)| shut)
}

fn run_ring(
    wishes: &[Wish],
    field: &Field<'_>,
    hatches: &[HatchRegion],
    dims: &[(P2, P2)],
    bound: Option<Box2>,
) -> Vec<Spot> {
    let grouped = stacked(
        wishes,
        (COAXIAL_TOL, field.form.rule.touch > 0.0),
        GROUP_THRESHOLD,
    );
    let wishes = grouped.as_slice();
    let index = Index::new(field.rules, field.outlines, field.texts)
        .with_dims(dims)
        .with_hatches(hatches);
    let shut = if field.form.narrow || field.form.short {
        closed(wishes, field, &index)
    } else {
        field.shut
    };
    let field = &Field { shut, ..*field };
    let mut picks = free::free(
        apart::apart(
            turned(seated(wishes, field, &index), field, &index),
            field,
            &index,
        ),
        field,
        &index,
    );
    if let Some(bound) = bound {
        row::clamp_picks_to(&mut picks, field, bound);
    }
    let mut spots = rail::flatten(picks, field, &index);
    if let Some(bound) = bound {
        row::clamp_spots_to(&mut spots, field.area, field.form, bound);
    }
    spots
}

pub(crate) fn ring_in(wishes: &[Wish], field: &Field<'_>, inner: Box2) -> Vec<Spot> {
    run_ring(wishes, field, &[], &[], Some(row::inset_frame(inner)))
}

pub(crate) fn ring_hatched(
    wishes: &[Wish],
    field: &Field<'_>,
    hatches: &[HatchRegion],
    dims: &[(P2, P2)],
    inner: Option<Box2>,
) -> Vec<Spot> {
    run_ring(wishes, field, hatches, dims, inner.map(row::inset_frame))
}
