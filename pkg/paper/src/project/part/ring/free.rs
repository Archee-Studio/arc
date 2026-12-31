pub(crate) use crate::layout::check::clash::Rule;
pub(crate) use crate::layout::check::clash::map::seg_hits_box;
pub(crate) use crate::ink::flat::{Box2, Ink, P2};
use crate::project::part::ring::cache::{HitCache, Memo};
use crate::project::part::ring::index::Index;
use crate::project::part::ring::row::even as evened;
use crate::project::part::ring::weigh::{coincident_outline, covers, struck};
use crate::project::part::ring::{
    APART, Field, Pick, SIDES, STRUCK, Side, bounded_memo, crossed, part_in, settle,
};

const ROUNDS: usize = 4;
const SLACK: f64 = STRUCK / 2.0;
const THROUGH: f64 = 2.0 * STRUCK;
const STEPS: [f64; 10] = [4.0, -4.0, 8.0, -8.0, 12.0, -12.0, 18.0, -18.0, 26.0, -26.0];
const FIELD_RINGS: u32 = 24;
const FIELD_TURNS: u32 = 24;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Layout {
    Even,
    Raw,
}

const fn same_or_adjacent(a: Side, b: Side) -> bool {
    !matches!(
        (a, b),
        (Side::Top, Side::Bottom)
            | (Side::Bottom, Side::Top)
            | (Side::Left, Side::Right)
            | (Side::Right, Side::Left)
    )
}

fn crosses_text(pick: &Pick<'_>, index: &Index<'_>) -> bool {
    let (a, b) = pick.leader();
    let leader = Rule {
        a,
        b,
        ink: Ink::Dim,
    };
    index.texts_in(Box2::spanned(a, b).padded(1.0), |text| {
        text.span(&leader, 0.25).is_some()
    })
}

fn fits(space: Box2, bound: Box2) -> bool {
    space.low.x >= bound.low.x - 1e-6
        && space.high.x <= bound.high.x + 1e-6
        && space.low.y >= bound.low.y - 1e-6
        && space.high.y <= bound.high.y + 1e-6
}

fn try_field<'w>(
    picks: &[Pick<'w>],
    slot: usize,
    pick: &Pick<'w>,
    field: &Field<'_>,
    next: &mut Vec<Pick<'w>>,
    mut eval: impl FnMut(Layout, &mut Vec<Pick<'w>>) -> bool,
) -> bool {
    let mut won = false;
    for (center, side) in field_places(pick, field) {
        next.clone_from_slice(picks);
        if let Some(own) = next.get_mut(slot) {
            (own.center, own.side) = (center, side);
            won |= eval(Layout::Raw, next);
        }
    }
    won
}

fn field_places(pick: &Pick<'_>, field: &Field<'_>) -> Vec<(P2, Side)> {
    if field.form.stand == crate::project::part::ring::Stand::Circle {
        return Vec::new();
    }
    let size = pick.space();
    let step = (size.high.x - size.low.x).max(size.high.y - size.low.y) * 1.25;
    let mut out = Vec::new();
    for ring in 0..FIELD_RINGS {
        let radius = step * f64::from(ring + 1);
        for turn in 0..FIELD_TURNS {
            let angle = std::f64::consts::TAU * f64::from(turn) / f64::from(FIELD_TURNS);
            let center = pick.tip.along(P2::new(angle.cos(), angle.sin()), radius);
            let side = if center.x >= pick.tip.x {
                Side::Right
            } else {
                Side::Left
            };
            if fits(pick.form.space(center, side), field.area) {
                out.push((center, side));
            }
        }
    }
    out
}

fn rule_hits_count(
    slot: usize,
    pick: &Pick<'_>,
    leader: (crate::ink::flat::P2, crate::ink::flat::P2),
    index: &Index<'_>,
    hits: &mut HitCache,
) -> usize {
    let key = (
        [
            leader.0.x.to_bits(),
            leader.0.y.to_bits(),
            leader.1.x.to_bits(),
            leader.1.y.to_bits(),
            pick.center.x.to_bits(),
            pick.center.y.to_bits(),
        ],
        slot,
        u8::try_from(pick.side.slot()).unwrap_or(0),
    );
    hits.get_or(key, || {
        let lbox = Box2::spanned(leader.0, leader.1).padded(2.0);
        let mut count = usize::from(pick.form.own(leader, pick.center, pick.side)) * 10;
        index.rules_in(lbox, |rule| {
            if crossed(leader, rule) || pick.holds(rule) {
                count += 1;
            }
            false
        });
        index.outlines_in(lbox, |rule| {
            if coincident_outline(leader, rule) {
                count += 2;
            }
            false
        });
        let seg = Rule {
            a: leader.0,
            b: leader.1,
            ink: Ink::Dim,
        };
        index.texts_in(lbox, |text| {
            if text.span(&seg, 0.25).is_some() {
                count += 10;
            }
            false
        });
        count
    })
}

fn own(picks: &[Pick<'_>], slot: usize, index: &Index<'_>, hits: &mut HitCache) -> usize {
    let Some(pick) = picks.get(slot) else {
        return 0;
    };
    let leader = pick.leader();
    let cut = rule_hits_count(slot, pick, leader, index, hits);
    let others = picks.iter().enumerate().filter(|(other, _)| *other != slot);
    let met = others.filter(|(_, other)| crossed(leader, other.leader()));
    cut + 2 * met.count()
}

fn crossings_cached(picks: &[Pick<'_>], index: &Index<'_>, hits: &mut HitCache) -> usize {
    (0..picks.len()).map(|slot| own(picks, slot, index, hits)).sum()
}

fn part(picks: &[Pick<'_>], changed: &[bool], index: &Index<'_>, hits: &mut HitCache) -> usize {
    let mut sum = 0;
    for (slot, pick) in picks.iter().enumerate() {
        if changed.get(slot) != Some(&true) {
            continue;
        }
        let leader = pick.leader();
        sum += rule_hits_count(slot, pick, leader, index, hits);
        let counted = |other: usize| changed.get(other) != Some(&true) || other > slot;
        let others = picks
            .iter()
            .enumerate()
            .filter(|(other, _)| *other != slot && counted(*other));
        sum += 4 * others
            .filter(|(_, other)| crossed(leader, other.leader()))
            .count();
    }
    sum
}

fn overlaps(picks: &[Pick<'_>]) -> bool {
    if picks.len() < 2 {
        return false;
    }
    let mut boxes: Vec<Box2> = picks.iter().map(Pick::space).collect();
    boxes.sort_unstable_by(|a, b| a.low.x.total_cmp(&b.low.x));
    for (slot, &a) in boxes.iter().enumerate() {
        for &b in boxes.iter().skip(slot + 1) {
            if b.low.x >= a.high.x {
                break;
            }
            if a.meets(b) {
                return true;
            }
        }
    }
    false
}

fn pick_hits(pick: &Pick<'_>, index: &Index<'_>) -> bool {
    let raw = pick.space();
    let padded = Box2 {
        low: raw.low.shift(-0.6, -0.6),
        high: raw.high.shift(0.6, 0.6),
    };
    index.texts_in(padded, |text| covers(padded, text))
        || index.rules_in(raw, |rule| seg_hits_box(rule.0, rule.1, raw))
}

fn obstacle_hits(picks: &[Pick<'_>], index: &Index<'_>) -> usize {
    picks.iter().filter(|pick| pick_hits(pick, index)).count()
}

fn around<'w>(pick: &Pick<'w>, field: &Field<'_>, index: &Index<'_>) -> Vec<Pick<'w>> {
    if !struck(pick, index) {
        return Vec::new();
    }
    let mut out = Vec::new();
    for tip in &pick.wish.tips {
        for side in field.open() {
            let (lo, hi) = side.span(field.area);
            let from = side.along(field.straight(side, tip.at));
            out.extend(STEPS.map(|step| {
                let along = (from + step).clamp(lo, hi);
                Pick {
                    side,
                    tip: tip.at,
                    center: side.place(field.area, along, pick.form.out(side)),
                    ..pick.clone()
                }
            }));
        }
    }
    out
}

type BestPick<'w> = ((usize, usize, Layout, f64), usize, Vec<Pick<'w>>);

pub(crate) fn free<'w>(
    mut picks: Vec<Pick<'w>>,
    field: &Field<'_>,
    index: &Index<'_>,
) -> Vec<Pick<'w>> {
    let mut memo = Memo::default();
    let mut hit_cache = HitCache::default();
    let mut now_cross = crossings_cached(&picks, index, &mut hit_cache);
    let mut now_total = bounded_memo(&picks, field, index, f64::MAX, &mut memo);
    let mut base_hits: Vec<bool> = picks.iter().map(|pick| pick_hits(pick, index)).collect();
    let mut now_hits = base_hits.iter().filter(|&&h| h).count();
    for _ in 0..ROUNDS {
        if now_cross == 0 && now_hits == 0 {
            break;
        }
        let mut moved = false;
        for slot in 0..picks.len() {
            if now_cross == 0 && now_hits == 0 {
                break;
            }
            if own(&picks, slot, index, &mut hit_cache) == 0
                && !base_hits.get(slot).copied().unwrap_or(false)
            {
                continue;
            }
            let mut best: Option<BestPick<'w>> = None;
            let mut next = picks.clone();
            let Some(pick) = picks.get(slot) else {
                continue;
            };
            let pick_side = pick.side;
            let pick_leader = pick.leader();
            let reach = Box2::spanned(pick_leader.0, pick_leader.1)
                .padded(pick_leader.0.to(pick_leader.1).max(APART) * 2.0);
            let mut diff = vec![false; picks.len()];
            let mut eval = |layout: Layout, slack: f64, next: &mut Vec<Pick<'w>>| -> bool {
                let mut any_changed = false;
                for (flag, (a, b)) in diff.iter_mut().zip(picks.iter().zip(next.iter())) {
                    let changed = a.tip != b.tip || a.center != b.center || a.side != b.side;
                    *flag = changed;
                    any_changed |= changed;
                }
                if !any_changed || overlaps(next) {
                    return false;
                }
                let mut hits = now_hits;
                for (idx, &changed) in diff.iter().enumerate() {
                    if !changed {
                        continue;
                    }
                    if base_hits.get(idx).copied().unwrap_or(false) {
                        hits = hits.saturating_sub(1);
                    }
                    if next.get(idx).is_some_and(|p| pick_hits(p, index)) {
                        hits += 1;
                    }
                }
                if hits > now_hits {
                    return false;
                }
                let count = (now_cross + part(next, &diff, index, &mut hit_cache))
                    .saturating_sub(part(&picks, &diff, index, &mut hit_cache));
                let improves = count < now_cross || (count == now_cross && hits < now_hits);
                if !improves
                    || best
                        .as_ref()
                        .is_some_and(|(known, _, _)| (count, hits) > (known.0, known.1))
                {
                    return false;
                }
                let cost = bounded_memo(next, field, index, now_total + slack, &mut memo);
                if cost >= now_total + slack {
                    return false;
                }
                let wins = best
                    .as_ref()
                    .is_none_or(|(known, _, _)| (count, hits, layout, cost) < *known);
                if wins {
                    best = Some(((count, hits, layout, cost), hits, next.clone()));
                }
                wins
            };
            let mut won = false;
            let open = field.open();
            let base_center = pick.center;
            for tip in &pick.wish.tips {
                next.clone_from_slice(&picks);
                if let Some(own) = next.get_mut(slot) {
                    own.tip = tip.at;
                }
                won |= eval(Layout::Even, SLACK, &mut next);
                for &side in &open {
                    next.clone_from_slice(&picks);
                    if let Some(own) = next.get_mut(slot) {
                        (own.tip, own.side) = (tip.at, side);
                        own.center = field.straight(side, tip.at);
                    }
                    won |= eval(Layout::Raw, SLACK, &mut next);
                    settle(&mut next, field.area, index);
                    won |= eval(Layout::Even, SLACK, &mut next);
                }
            }
            let (lo, hi) = pick_side.span(field.area);
            let cur = pick_side.along(base_center);
            for step in STEPS {
                let pos = (cur + step).clamp(lo, hi);
                next.clone_from_slice(&picks);
                if let Some(own) = next.get_mut(slot) {
                    own.center = pick_side.place(field.area, pos, own.form.out(pick_side));
                }
                won |= eval(Layout::Raw, SLACK, &mut next);
            }
            let field_eval = |layout, next: &mut Vec<Pick<'w>>| eval(layout, SLACK, next);
            won |= crosses_text(pick, index)
                && try_field(&picks, slot, pick, field, &mut next, field_eval);
            for (other, cand) in picks.iter().enumerate() {
                if other == slot {
                    continue;
                }
                let cand_leader = cand.leader();
                if !crossed(pick_leader, cand_leader)
                    && !(same_or_adjacent(pick_side, cand.side)
                        && Box2::spanned(cand_leader.0, cand_leader.1).meets(reach))
                {
                    continue;
                }
                next.clone_from_slice(&picks);
                let ends = next.get(slot).zip(next.get(other));
                let Some(((one, one_side), (two, two_side))) =
                    ends.map(|(a, b)| ((a.center, a.side), (b.center, b.side)))
                else {
                    continue;
                };
                if let Some(own) = next.get_mut(slot) {
                    (own.center, own.side) = (two, two_side);
                }
                if let Some(own) = next.get_mut(other) {
                    (own.center, own.side) = (one, one_side);
                }
                part_in(&mut next, Some(field.area));
                won |= eval(Layout::Even, SLACK, &mut next);
            }
            let wide = (!won).then(|| around(pick, field, index));
            for own in wide.into_iter().flatten() {
                next.clone_from_slice(&picks);
                if let Some(old) = next.get_mut(slot) {
                    *old = own;
                }
                eval(Layout::Raw, THROUGH, &mut next);
            }
            if let Some(((count, _, _, cost), hits, next)) = best {
                picks = next;
                base_hits = picks.iter().map(|pick| pick_hits(pick, index)).collect();
                now_cross = count;
                now_total = cost;
                now_hits = hits;
                moved = true;
            }
        }
        if !moved {
            break;
        }
    }
    let base_cross = now_cross;
    let base_hits = now_hits;
    let mut level = picks.clone();
    settle(&mut level, field.area, index);
    if !overlaps(&level)
        && obstacle_hits(&level, index) <= base_hits
        && crossings_cached(&level, index, &mut hit_cache) <= base_cross
    {
        return level;
    }
    let mut best_cross = base_cross;
    let mut best_hits = base_hits;
    for side in SIDES {
        let mut row = picks.clone();
        evened(&mut row, field.area, side, index);
        part_in(&mut row, Some(field.area));
        let c = crossings_cached(&row, index, &mut hit_cache);
        let h = obstacle_hits(&row, index);
        if !overlaps(&row) && h <= best_hits && c <= best_cross {
            best_cross = c;
            best_hits = h;
            picks = row;
        }
    }
    if overlaps(&picks) {
        part_in(&mut picks, Some(field.area));
    }
    picks
}
