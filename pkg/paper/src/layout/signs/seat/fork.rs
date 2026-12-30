pub(crate) use crate::ink::flat::P2;
pub(crate) use crate::ink::paper::{ARROW, Lead, Sign};
use crate::layout::signs::draw::finish;
use crate::layout::signs::read::Mark;
use crate::layout::signs::seat::{Foot, Seat};

const FORK_REACH: [f64; 7] = [8.0, 12.0, 16.0, 22.0, 30.0, 40.0, 52.0];
const MAX_PAIRS: usize = 6;

fn vertical(foot: &Foot) -> bool {
    foot.way.is_some_and(|way| way.x.abs() > 0.7)
}

fn horizontal(foot: &Foot) -> bool {
    foot.way.is_some_and(|way| way.y.abs() > 0.7)
}

fn pair_score(a: &Foot, b: &Foot) -> f64 {
    if vertical(a) && vertical(b) {
        (a.at.y - b.at.y).abs()
    } else if horizontal(a) && horizontal(b) {
        (a.at.x - b.at.x).abs()
    } else {
        a.at.to(b.at)
    }
}

fn best_pairs(first: &[Foot], second: &[Foot]) -> Vec<(Foot, Foot, f64)> {
    let mut ranked = Vec::new();
    for a in first {
        for b in second {
            if a.at.to(b.at) < 0.5 {
                continue;
            }
            ranked.push((*a, *b, pair_score(a, b)));
        }
    }
    ranked.sort_by(|p, q| p.2.total_cmp(&q.2));
    let mut kept: Vec<(Foot, Foot, f64)> = Vec::new();
    for (a, b, score) in ranked {
        let too_close = kept
            .iter()
            .any(|(pa, pb, _)| pa.at.to(a.at) < 1.5 && pb.at.to(b.at) < 1.5);
        if !too_close {
            kept.push((a, b, score));
            if kept.len() >= MAX_PAIRS {
                break;
            }
        }
    }
    kept
}

fn fork_dirs(a: &Foot, b: &Foot) -> [(f64, f64, f64); 4] {
    if vertical(a) && vertical(b) {
        [
            (0.0, 1.0, 0.0),
            (0.0, -1.0, 0.0),
            (1.0, 0.0, 6.0),
            (-1.0, 0.0, 6.0),
        ]
    } else if horizontal(a) && horizontal(b) {
        [
            (1.0, 0.0, 0.0),
            (-1.0, 0.0, 0.0),
            (0.0, 1.0, 4.0),
            (0.0, -1.0, 4.0),
        ]
    } else {
        [
            (0.0, 1.0, 0.0),
            (0.0, -1.0, 0.0),
            (1.0, 0.0, 2.0),
            (-1.0, 0.0, 2.0),
        ]
    }
}

#[derive(Clone, Copy)]
enum ShelfSide {
    Left,
    Right,
}

pub(crate) fn fork_options(seat: &Seat<'_>, mark: &Mark) -> Vec<(Sign, f64)> {
    let first = seat.feet_of(&mark.site, crate::layout::signs::seat::FootMode::Feature);
    if first.is_empty() {
        return Vec::new();
    }
    let mut others = Vec::with_capacity(mark.also.len());
    for site in &mark.also {
        let group = seat.feet_of(site, crate::layout::signs::seat::FootMode::Feature);
        if group.is_empty() {
            return Vec::new();
        }
        others.push(group);
    }
    let Some((second, rest)) = others.split_first() else {
        return Vec::new();
    };
    let pairs = best_pairs(&first, second);
    let mut out = Vec::new();
    for (pair_idx, (a, b, _)) in pairs.into_iter().enumerate() {
        let pair_bump = f64::from(u32::try_from(pair_idx).unwrap_or(0)) * 1.5;
        let mid = a.at.mix(b.at, 0.5);
        let span = a.at.to(b.at).max(1.0);
        let extras: Vec<Foot> = rest
            .iter()
            .filter_map(|group| {
                group
                    .iter()
                    .copied()
                    .min_by(|p, q| p.at.to(mid).total_cmp(&q.at.to(mid)))
            })
            .collect();
        for (dx, dy, dir_bump) in fork_dirs(&a, &b) {
            for reach in FORK_REACH {
                let fork = mid.shift(dx * reach, dy * reach);
                let va = fork.way(a.at);
                let vb = fork.way(b.at);
                if va.dot(vb).abs() > 0.995 {
                    continue;
                }
                let balance = (fork.to(a.at) - fork.to(b.at)).abs() / span;
                for side in [ShelfSide::Right, ShelfSide::Left] {
                    let long = finish(&mark.look, fork, 0.0).map_or(0.0, |(_, width)| width);
                    let (foot, shelf_end) = shelf_anchor(fork, long, side);
                    let Some((mut sign, _)) = finish(&mark.look, foot, 0.0) else {
                        continue;
                    };
                    let mut leads = Vec::with_capacity(2 + extras.len());
                    leads.push(Lead {
                        points: vec![a.at, fork, shelf_end],
                        dot: false,
                        arrow: ARROW,
                    });
                    leads.push(Lead {
                        points: vec![b.at, fork],
                        dot: false,
                        arrow: ARROW,
                    });
                    for extra in &extras {
                        leads.push(Lead {
                            points: vec![extra.at, fork],
                            dot: false,
                            arrow: ARROW,
                        });
                    }
                    sign.leads = leads;
                    let cost = reach + dir_bump + balance * 4.0 + pair_bump;
                    out.push((sign, cost));
                }
            }
        }
    }
    out
}

fn shelf_anchor(fork: P2, long: f64, side: ShelfSide) -> (P2, P2) {
    match side {
        ShelfSide::Left => (fork.shift(-long, 0.0), fork.shift(-(long + 4.0), 0.0)),
        ShelfSide::Right => (fork.shift(4.0, 0.0), fork.shift(8.0, 0.0)),
    }
}
