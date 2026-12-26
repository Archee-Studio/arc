use super::row::part_in;
use super::{Pick, crossed};
use crate::flat::{Box2, P2};

fn swap_overlaps(picks: &[Pick<'_>], i: usize, j: usize) -> bool {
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

pub(super) fn untangle(picks: &mut [Pick<'_>], area: Box2) -> bool {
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
                if swap_overlaps(&trial, i, j) {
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
