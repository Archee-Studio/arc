pub(crate) use crate::ink::flat::{Box2, P2};
use crate::project::part::ring::index::Index;
use crate::project::part::ring::{APART, Field, Pick, bounded_with, tight, total_with};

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

fn moved<'w>(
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

pub(crate) fn apart<'w>(
    mut picks: Vec<Pick<'w>>,
    field: &Field<'_>,
    index: &Index<'_>,
) -> Vec<Pick<'w>> {
    for _ in 0..ROUNDS {
        let mut still = true;
        for pair in close(&picks) {
            if let Some(next) = moved(&picks, pair, field, index) {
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
