pub(crate) use crate::ink::flat::{Box2, P2};
use crate::project::part::ring::cache::Memo;
use crate::project::part::ring::index::Index;
use crate::project::part::ring::weigh::{pair_cost, pick_unary_memo};
use crate::project::part::ring::{APART, Field, Pick, tight};

const ROUNDS: usize = 4;

fn leader_box((a, b): (P2, P2)) -> Box2 {
    Box2 {
        low: P2::new(a.x.min(b.x) - APART, a.y.min(b.y) - APART),
        high: P2::new(a.x.max(b.x) + APART, a.y.max(b.y) + APART),
    }
}

fn close(picks: &[Pick<'_>]) -> Vec<(usize, usize)> {
    let mut entries: Vec<(usize, (P2, P2), Box2)> = picks
        .iter()
        .enumerate()
        .map(|(index, pick)| {
            let lead = pick.leader();
            (index, lead, leader_box(lead))
        })
        .collect();
    entries.sort_unstable_by(|a, b| a.2.low.x.total_cmp(&b.2.low.x));
    let mut out = Vec::new();
    for (pos, &(index, one, one_box)) in entries.iter().enumerate() {
        for &(other, two, two_box) in entries.iter().skip(pos + 1) {
            if two_box.low.x >= one_box.high.x {
                break;
            }
            if one_box.meets(two_box) && tight(one, two) > 0.0 {
                out.push(if index < other {
                    (index, other)
                } else {
                    (other, index)
                });
            }
        }
    }
    out
}

#[derive(Clone)]
struct TipEntry {
    at: P2,
    area: Box2,
    leader: (P2, P2),
    space: Box2,
    cost: f64,
}

type FixedItem = (usize, Box2, (P2, P2), Box2);

fn fixed_pairs_cost(
    cand: &Pick<'_>,
    geom: (Box2, (P2, P2), Box2),
    picks: &[Pick<'_>],
    fixed: &[FixedItem],
) -> f64 {
    let mut sum = 0.0;
    for &(idx, area, leader, space) in fixed {
        if let Some(other) = picks.get(idx) {
            sum += pair_cost((cand, geom.0, geom.1, geom.2), (other, area, leader, space));
        }
    }
    sum
}

struct EvalCtx<'a, 'b, 'f, 'i> {
    picks: &'a [Pick<'b>],
    fixed: &'a [FixedItem],
    field: &'a Field<'f>,
    index: &'a Index<'i>,
}

fn build_entry(
    base: &Pick<'_>,
    at: P2,
    ctx: &EvalCtx<'_, '_, '_, '_>,
    memo: &mut Memo<'_>,
    limit: f64,
) -> Option<TipEntry> {
    let mut cand = base.clone();
    cand.tip = at;
    let area = cand.area();
    let leader = cand.leader();
    let space = cand.space();
    let others = fixed_pairs_cost(&cand, (area, leader, space), ctx.picks, ctx.fixed);
    if others >= limit {
        return None;
    }
    let unary_limit = if limit.is_finite() {
        (limit - others) + 1e-6
    } else {
        f64::INFINITY
    };
    let unary = pick_unary_memo(&cand, (leader, space), ctx.field, ctx.index, memo, unary_limit);
    if !unary.is_finite() {
        return None;
    }
    let cost = others + unary;
    if cost >= limit {
        return None;
    }
    Some(TipEntry {
        at,
        area,
        leader,
        space,
        cost,
    })
}

fn build_candidates(
    base: &Pick<'_>,
    base_entry: &TipEntry,
    ctx: &EvalCtx<'_, '_, '_, '_>,
    memo: &mut Memo<'_>,
    limit: f64,
) -> Vec<TipEntry> {
    let mut out = Vec::with_capacity(base.wish.tips.len());
    let mut seen: Vec<P2> = Vec::with_capacity(base.wish.tips.len());
    for tip in &base.wish.tips {
        if seen.contains(&tip.at) {
            continue;
        }
        seen.push(tip.at);
        if tip.at == base_entry.at {
            out.push(base_entry.clone());
            continue;
        }
        if let Some(entry) = build_entry(base, tip.at, ctx, memo, limit) {
            out.push(entry);
        }
    }
    out
}

fn moved<'w>(
    picks: &[Pick<'w>],
    pair: (usize, usize),
    field: &Field<'_>,
    index: &Index<'_>,
    memo: &mut Memo<'_>,
) -> Option<Vec<Pick<'w>>> {
    if pair.0 == pair.1 {
        return None;
    }
    let (one, two) = (picks.get(pair.0)?, picks.get(pair.1)?);
    let fixed: Vec<FixedItem> = picks
        .iter()
        .enumerate()
        .filter(|&(idx, _)| idx != pair.0 && idx != pair.1)
        .map(|(idx, pick)| (idx, pick.area(), pick.leader(), pick.space()))
        .collect();
    let ctx = EvalCtx {
        picks,
        fixed: &fixed,
        field,
        index,
    };
    let entry_a0 = build_entry(one, one.tip, &ctx, memo, f64::INFINITY)?;
    let entry_b0 = build_entry(two, two.tip, &ctx, memo, f64::INFINITY)?;
    let mut cand_a = one.clone();
    let mut cand_b = two.clone();
    let initial_pair = pair_cost(
        (&cand_a, entry_a0.area, entry_a0.leader, entry_a0.space),
        (&cand_b, entry_b0.area, entry_b0.leader, entry_b0.space),
    );
    let mut best: (f64, Option<(P2, P2)>) =
        (entry_a0.cost + entry_b0.cost + initial_pair - 1e-9, None);
    let cands_a = build_candidates(one, &entry_a0, &ctx, memo, best.0);
    let min_a = cands_a
        .iter()
        .map(|entry| entry.cost)
        .fold(f64::INFINITY, f64::min);
    if !min_a.is_finite() || min_a >= best.0 {
        return None;
    }
    let limit_b = (best.0 - min_a) + 1e-6;
    let cands_b = build_candidates(two, &entry_b0, &ctx, memo, limit_b);
    let min_b = cands_b
        .iter()
        .map(|entry| entry.cost)
        .fold(f64::INFINITY, f64::min);
    if !min_b.is_finite() || min_a + min_b >= best.0 {
        return None;
    }
    for a in &cands_a {
        if a.cost + min_b >= best.0 {
            continue;
        }
        cand_a.tip = a.at;
        for b in &cands_b {
            let sum = a.cost + b.cost;
            if sum >= best.0 {
                continue;
            }
            cand_b.tip = b.at;
            let total = sum
                + pair_cost(
                    (&cand_a, a.area, a.leader, a.space),
                    (&cand_b, b.area, b.leader, b.space),
                );
            if total < best.0 {
                best = (total, Some((a.at, b.at)));
            }
        }
    }
    let (best_a, best_b) = best.1?;
    let mut next = picks.to_vec();
    if let Some(pick) = next.get_mut(pair.0) {
        pick.tip = best_a;
    }
    if let Some(pick) = next.get_mut(pair.1) {
        pick.tip = best_b;
    }
    Some(next)
}

pub(crate) fn apart<'w>(
    mut picks: Vec<Pick<'w>>,
    field: &Field<'_>,
    index: &Index<'_>,
) -> Vec<Pick<'w>> {
    let mut memo = Memo::default();
    for _ in 0..ROUNDS {
        let mut still = true;
        for pair in close(&picks) {
            if let Some(next) = moved(&picks, pair, field, index, &mut memo) {
                picks = next;
                still = false;
            }
        }
        if still {
            break;
        }
    }
    picks
}

pub(crate) fn swap_overlaps(picks: &[Pick<'_>], i: usize, j: usize) -> bool {
    [i, j].into_iter().any(|slot| {
        picks.get(slot).is_some_and(|pick| {
            let space = pick.space();
            picks
                .iter()
                .enumerate()
                .any(|(other, c)| other != slot && space.meets(c.space()))
        })
    })
}

#[cfg(test)]
mod tests {
    use super::{ROUNDS, apart, close};
    use crate::ink::flat::{Box2, Ink, P2};
    use crate::ink::norm::Number;
    use crate::ink::paper::{Anchor, Words};
    use crate::layout::check::clash::Plate;
    use crate::project::part::ring::index::{HatchRegion, Index};
    use crate::project::part::ring::weigh::{bounded_with, total_with};
    use crate::project::part::ring::{Field, Form, Pick, Side, Stand, Tip, Wish};

    fn moved_naive<'w>(
        picks: &[Pick<'w>],
        pair: (usize, usize),
        field: &Field<'_>,
        index: &Index<'_>,
    ) -> Option<Vec<Pick<'w>>> {
        let (one, two) = (picks.get(pair.0)?, picks.get(pair.1)?);
        let mut best = (total_with(picks, field, index) - 1e-9, None);
        let mut next = picks.to_vec();
        for a in &one.wish.tips {
            for b in &two.wish.tips {
                for (slot, tip) in [(pair.0, a), (pair.1, b)] {
                    if let Some(pick) = next.get_mut(slot) {
                        pick.tip = tip.at;
                    }
                }
                let cost = bounded_with(&next, field, index, best.0);
                if cost < best.0 {
                    best = (cost, Some(next.clone()));
                }
            }
        }
        best.1
    }

    fn apart_naive<'w>(
        mut picks: Vec<Pick<'w>>,
        field: &Field<'_>,
        index: &Index<'_>,
    ) -> Vec<Pick<'w>> {
        for _ in 0..ROUNDS {
            let mut still = true;
            for pair in close(&picks) {
                if let Some(next) = moved_naive(&picks, pair, field, index) {
                    picks = next;
                    still = false;
                }
            }
            if still {
                break;
            }
        }
        picks
    }

    fn tip(x: f64, y: f64) -> Tip {
        Tip {
            at: P2::new(x, y),
            beside: Vec::new(),
        }
    }

    #[test]
    fn apart_delta_matches_naive_bounded_with() {
        let area = Box2 {
            low: P2::new(0.0, 0.0),
            high: P2::new(100.0, 80.0),
        };
        let rules = [
            (P2::new(10.0, 35.0), P2::new(90.0, 35.0)),
            (P2::new(50.0, 5.0), P2::new(50.0, 75.0)),
        ];
        let outlines = [(P2::new(20.0, 20.0), P2::new(80.0, 20.0))];
        let texts = [Plate::new(&Words {
            at: P2::new(42.0, 52.0),
            text: "M12".to_owned(),
            height: 3.5,
            turn: 0.0,
            anchor: Anchor::Middle,
            ink: Ink::Text,
        })];
        let dims = [(P2::new(30.0, 10.0), P2::new(30.0, 70.0))];
        let hatch_loop = vec![
            (P2::new(55.0, 40.0), 0.0),
            (P2::new(72.0, 40.0), 0.0),
            (P2::new(72.0, 62.0), 0.0),
            (P2::new(55.0, 62.0), 0.0),
        ];
        let hatches: Vec<HatchRegion> = HatchRegion::from_loops(&[hatch_loop])
            .into_iter()
            .collect();
        let form = Form::new(Stand::Circle, Number::USUAL);
        let field = Field {
            area,
            rules: &rules,
            outlines: &outlines,
            texts: &texts,
            hatched: true,
            form,
            shut: [false; 4],
        };
        let index = Index::new(&rules, &outlines, &texts)
            .with_dims(&dims)
            .with_hatches(&hatches);

        let wishes = [
            Wish {
                numbers: vec![1],
                tips: vec![
                    tip(40.0, 60.0),
                    tip(28.0, 64.0),
                    tip(34.0, 58.0),
                    tip(40.0, 60.0),
                    tip(22.0, 68.0),
                ],
            },
            Wish {
                numbers: vec![2],
                tips: vec![
                    tip(41.0, 59.0),
                    tip(54.0, 65.0),
                    tip(46.0, 62.0),
                    tip(62.0, 66.0),
                ],
            },
            Wish {
                numbers: vec![3],
                tips: vec![tip(60.0, 26.0), tip(68.0, 30.0), tip(74.0, 22.0)],
            },
            Wish {
                numbers: vec![4],
                tips: vec![tip(61.0, 27.0), tip(48.0, 18.0), tip(72.0, 14.0)],
            },
            Wish {
                numbers: vec![5],
                tips: vec![tip(18.0, 40.0), tip(16.0, 48.0)],
            },
            Wish {
                numbers: vec![6],
                tips: vec![tip(84.0, 44.0), tip(82.0, 32.0)],
            },
        ];

        let pick_specs = [
            (0usize, Side::Top, 40.0_f64, 60.0_f64, 36.0_f64),
            (1, Side::Top, 41.0, 59.0, 48.0),
            (2, Side::Bottom, 60.0, 26.0, 56.0),
            (3, Side::Bottom, 61.0, 27.0, 68.0),
            (4, Side::Left, 18.0, 40.0, 40.0),
            (5, Side::Right, 84.0, 44.0, 44.0),
        ];
        let initial: Vec<Pick<'_>> = pick_specs
            .into_iter()
            .filter_map(|(w, side, tx, ty, along)| {
                let wish = wishes.get(w)?;
                Some(Pick {
                    wish,
                    side,
                    tip: P2::new(tx, ty),
                    center: side.place(area, along, form.out(side)),
                    form,
                })
            })
            .collect();
        assert_eq!(initial.len(), 6);
        assert!(!close(&initial).is_empty());

        let fast = apart(initial.clone(), &field, &index);
        let naive = apart_naive(initial, &field, &index);

        let fast_cost = total_with(&fast, &field, &index);
        let naive_cost = total_with(&naive, &field, &index);
        assert!(
            (fast_cost - naive_cost).abs() <= 1e-9,
            "cost mismatch: fast={fast_cost}, naive={naive_cost}"
        );
        for (f, n) in fast.iter().zip(naive.iter()) {
            assert_eq!(f.tip, n.tip);
            assert_eq!(f.center, n.center);
            assert_eq!(f.side, n.side);
        }
    }
}
