use std::collections::HashMap;

pub(crate) use crate::ink::flat::P2;
pub(crate) use crate::ink::flat::cell_coord;
use crate::project::part::ring::Wish;

const STACK_LIMIT: usize = 4;
const TOUCH_LIMIT: usize = 8;
pub(crate) const GROUP_THRESHOLD: usize = 12;
pub(crate) const COAXIAL_TOL: f64 = 2.0;

fn cell_key(x: f64, y: f64, size: f64) -> Option<(i64, i64)> {
    Some((cell_coord(x, size)?, cell_coord(y, size)?))
}

fn min_number(wish: &Wish) -> usize {
    wish.numbers.iter().copied().min().unwrap_or(usize::MAX)
}

fn can_merge(group: &Wish, wish: &Wish, touch: bool) -> bool {
    let unique_more = wish
        .numbers
        .iter()
        .filter(|n| !group.numbers.contains(n))
        .count();
    let held = |at: P2| group.tips.iter().any(|tip| tip.at.to(at) <= COAXIAL_TOL);
    let count = group.numbers.len() + unique_more;
    if touch {
        count <= TOUCH_LIMIT
    } else {
        count <= STACK_LIMIT && wish.tips.iter().all(|tip| held(tip.at))
    }
}

fn probe_bucket(
    groups: &[Wish],
    bucket: &[(usize, usize)],
    wish: &Wish,
    at: P2,
    (tol, touch): (f64, bool),
    best: &mut Option<usize>,
) {
    for &(gi, ti) in bucket {
        if best.is_some_and(|known| gi >= known) {
            continue;
        }
        let Some(group) = groups.get(gi) else {
            continue;
        };
        let Some(other) = group.tips.get(ti) else {
            continue;
        };
        if other.at.to(at) <= tol && can_merge(group, wish, touch) {
            *best = Some(gi);
        }
    }
}

fn find_host(
    groups: &[Wish],
    grid: &HashMap<(i64, i64), Vec<(usize, usize)>>,
    wish: &Wish,
    near: (f64, bool),
    cell: f64,
) -> Option<usize> {
    let mut best: Option<usize> = None;
    for tip in &wish.tips {
        let Some((cx, cy)) = cell_key(tip.at.x, tip.at.y, cell) else {
            continue;
        };
        for dx in -1_i64..=1 {
            for dy in -1_i64..=1 {
                if let Some(bucket) = grid.get(&(cx + dx, cy + dy)) {
                    probe_bucket(groups, bucket, wish, tip.at, near, &mut best);
                }
            }
        }
    }
    best
}

fn register_tips(
    grid: &mut HashMap<(i64, i64), Vec<(usize, usize)>>,
    gi: usize,
    group: &Wish,
    start: usize,
    cell: f64,
) {
    for (ti, tip) in group.tips.iter().enumerate().skip(start) {
        if let Some(key) = cell_key(tip.at.x, tip.at.y, cell) {
            grid.entry(key).or_default().push((gi, ti));
        }
    }
}

fn merge_into(target: &mut Wish, extra: Wish) {
    for number in extra.numbers {
        if !target.numbers.contains(&number) {
            target.numbers.push(number);
        }
    }
    target.numbers.sort_unstable();
    for tip in extra.tips {
        if !target.tips.iter().any(|kept| kept.at.to(tip.at) < 1e-6) {
            target.tips.push(tip);
        }
    }
}

pub(crate) fn stack_coaxial_fasteners(
    wishes: &[Wish],
    (tol, touch): (f64, bool),
    threshold: usize,
) -> Vec<Wish> {
    if wishes.len() <= threshold || tol < 0.0 {
        return wishes.to_vec();
    }
    let mut ordered = wishes.to_vec();
    ordered.sort_by_key(min_number);
    let mut groups: Vec<Wish> = Vec::with_capacity(ordered.len());
    let mut grid: HashMap<(i64, i64), Vec<(usize, usize)>> = HashMap::new();
    let cell = tol.max(1e-3);
    for wish in ordered {
        match find_host(&groups, &grid, &wish, (tol, touch), cell) {
            Some(gi) => {
                if let Some(group) = groups.get_mut(gi) {
                    let before = group.tips.len();
                    merge_into(group, wish);
                    register_tips(&mut grid, gi, group, before, cell);
                }
            }
            None => {
                let gi = groups.len();
                register_tips(&mut grid, gi, &wish, 0, cell);
                groups.push(wish);
            }
        }
    }
    groups.sort_by_key(min_number);
    groups
}
