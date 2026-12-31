use std::collections::HashMap;

pub(crate) use crate::ink::flat::P2;
pub(crate) use crate::ink::flat::cell_coord;
use crate::project::part::ring::{Form, Stand, Wish};

const STACK_LIMIT: usize = 4;
const TOUCH_LIMIT: usize = 8;
pub(crate) const GROUP_THRESHOLD: usize = 12;
pub(crate) const COAXIAL_TOL: f64 = 2.0;
pub(crate) const CIRCLE_THRESHOLD: usize = 1;
pub(crate) const CIRCLE_TOL: f64 = 6.0;
const CIRCLE_CENTROID_TOL: f64 = 2.5;
const SMALL_PART_DIA: f64 = 22.0;
const CIRCLE_STACK_CAP: usize = 3;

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

fn wish_geom(wish: &Wish) -> Option<(P2, f64)> {
    let first = wish.tips.first()?.at;
    let (mut min_x, mut max_x) = (first.x, first.x);
    let (mut min_y, mut max_y) = (first.y, first.y);
    let (mut sx, mut sy, mut count) = (0.0_f64, 0.0_f64, 0.0_f64);
    for tip in &wish.tips {
        let p = tip.at;
        min_x = min_x.min(p.x);
        max_x = max_x.max(p.x);
        min_y = min_y.min(p.y);
        max_y = max_y.max(p.y);
        sx += p.x;
        sy += p.y;
        count += 1.0;
    }
    let diag = (max_x - min_x).hypot(max_y - min_y);
    Some((P2::new(sx / count, sy / count), diag))
}

fn nearest_tip_dist(a: &Wish, b: &Wish) -> f64 {
    let mut best = f64::INFINITY;
    for ta in &a.tips {
        for tb in &b.tips {
            let d = ta.at.to(tb.at);
            if d < best {
                best = d;
            }
        }
    }
    best
}

pub(crate) fn stack_circle_pairs(wishes: &[Wish]) -> Vec<Wish> {
    let mut ordered = wishes.to_vec();
    ordered.sort_by_key(min_number);
    let mut groups: Vec<Wish> = Vec::with_capacity(ordered.len());
    let mut geoms: Vec<Option<(P2, f64)>> = Vec::with_capacity(ordered.len());
    for wish in ordered {
        let wg = wish_geom(&wish);
        let mut chosen: Option<(f64, usize)> = None;
        for (gi, group) in groups.iter().enumerate() {
            let extra = wish
                .numbers
                .iter()
                .filter(|n| !group.numbers.contains(n))
                .count();
            if group.numbers.len() + extra > CIRCLE_STACK_CAP {
                continue;
            }
            let Some(gg) = geoms.get(gi).copied().flatten() else {
                continue;
            };
            let Some(wg_val) = wg else {
                continue;
            };
            let c_dist = gg.0.to(wg_val.0);
            let small_ok = gg.1 <= SMALL_PART_DIA && wg_val.1 <= SMALL_PART_DIA;
            if !small_ok && c_dist > CIRCLE_CENTROID_TOL {
                continue;
            }
            let d = nearest_tip_dist(group, &wish);
            if d <= CIRCLE_TOL && chosen.is_none_or(|(best_d, _)| d < best_d) {
                chosen = Some((d, gi));
            }
        }
        match chosen {
            Some((_, gi)) => {
                if let Some(group) = groups.get_mut(gi) {
                    merge_into(group, wish);
                    if let Some(slot) = geoms.get_mut(gi) {
                        *slot = wish_geom(group);
                    }
                }
            }
            None => {
                geoms.push(wg);
                groups.push(wish);
            }
        }
    }
    groups.sort_by_key(min_number);
    groups
}

pub(crate) fn stack_for_form(wishes: &[Wish], form: Form) -> Vec<Wish> {
    if form.stand == Stand::Circle {
        if wishes.len() <= CIRCLE_THRESHOLD {
            return wishes.to_vec();
        }
        return stack_circle_pairs(wishes);
    }
    stack_coaxial_fasteners(wishes, (COAXIAL_TOL, form.rule.touch > 0.0), GROUP_THRESHOLD)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::part::ring::Tip;

    fn tip(x: f64, y: f64) -> Tip {
        Tip {
            at: P2::new(x, y),
            beside: Vec::new(),
        }
    }

    #[test]
    fn pairs_concentric_bolt_and_washer_with_different_radii() {
        let bolt = Wish {
            numbers: vec![1],
            tips: vec![tip(96.0, 50.0), tip(104.0, 50.0), tip(100.0, 54.0)],
        };
        let washer = Wish {
            numbers: vec![2],
            tips: vec![tip(92.0, 50.0), tip(108.0, 50.0), tip(100.0, 58.0)],
        };
        let frame = Wish {
            numbers: vec![3],
            tips: vec![tip(0.0, 0.0), tip(200.0, 0.0), tip(200.0, 120.0), tip(0.0, 120.0)],
        };
        let out = stack_circle_pairs(&[bolt, washer, frame]);
        assert_eq!(out.len(), 2);
        assert!(out.iter().any(|w| w.numbers == [1, 2]));
        assert!(out.iter().any(|w| w.numbers == [3]));
    }

    #[test]
    fn never_pairs_large_housing_with_nearby_bolt() {
        let housing = Wish {
            numbers: vec![1],
            tips: vec![tip(0.0, 0.0), tip(120.0, 0.0), tip(120.0, 80.0), tip(0.0, 80.0)],
        };
        let bolt = Wish {
            numbers: vec![2],
            tips: vec![tip(4.0, 4.0), tip(10.0, 4.0), tip(7.0, 10.0)],
        };
        let out = stack_circle_pairs(&[housing, bolt]);
        assert_eq!(out.len(), 2);
    }
}
