use crate::project::part::ring::index::Index;
use crate::project::part::ring::weigh::leader_cost;
use crate::project::part::ring::{Field, P2, Pick, Side, Wish};

const MAX_HUNGARIAN: usize = 64;
const INF: f64 = 1e12;
const SLOT_STEP: f64 = 12.0;
const CROWD_SIDE: f64 = 35.0;
const SECTOR_BIAS: f64 = 0.25;

fn hungarian(cost: &[Vec<f64>]) -> Vec<usize> {
    let n = cost.len();
    let m = cost.first().map_or(0, Vec::len);
    if n == 0 || m < n {
        return (0..n).collect();
    }
    let mut u = vec![0.0_f64; n + 1];
    let mut v = vec![0.0_f64; m + 1];
    let mut p = vec![0_usize; m + 1];
    let mut way = vec![0_usize; m + 1];
    for i in 1..=n {
        if let Some(p0) = p.get_mut(0) {
            *p0 = i;
        }
        let mut j0 = 0_usize;
        let mut minv = vec![f64::INFINITY; m + 1];
        let mut used = vec![false; m + 1];
        loop {
            if let Some(flag) = used.get_mut(j0) {
                *flag = true;
            }
            let i0 = p.get(j0).copied().unwrap_or(0);
            let mut delta = f64::INFINITY;
            let mut j1 = 0_usize;
            for j in 1..=m {
                if used.get(j).copied().unwrap_or(true) {
                    continue;
                }
                let cell = cost
                    .get(i0.saturating_sub(1))
                    .and_then(|row| row.get(j.saturating_sub(1)))
                    .copied()
                    .unwrap_or(INF);
                let cur = cell - u.get(i0).copied().unwrap_or(0.0) - v.get(j).copied().unwrap_or(0.0);
                if cur < minv.get(j).copied().unwrap_or(f64::INFINITY) {
                    if let Some(mv) = minv.get_mut(j) {
                        *mv = cur;
                    }
                    if let Some(w) = way.get_mut(j) {
                        *w = j0;
                    }
                }
                let mv = minv.get(j).copied().unwrap_or(f64::INFINITY);
                if mv < delta {
                    delta = mv;
                    j1 = j;
                }
            }
            if !delta.is_finite() {
                break;
            }
            for j in 0..=m {
                if used.get(j).copied().unwrap_or(false) {
                    let pj = p.get(j).copied().unwrap_or(0);
                    if let Some(ui) = u.get_mut(pj) {
                        *ui += delta;
                    }
                    if let Some(vj) = v.get_mut(j) {
                        *vj -= delta;
                    }
                } else if let Some(mv) = minv.get_mut(j) {
                    *mv -= delta;
                }
            }
            j0 = j1;
            if p.get(j0).copied().unwrap_or(0) == 0 {
                break;
            }
        }
        loop {
            let j1 = way.get(j0).copied().unwrap_or(0);
            let pj1 = p.get(j1).copied().unwrap_or(0);
            if let Some(pj0) = p.get_mut(j0) {
                *pj0 = pj1;
            }
            j0 = j1;
            if j0 == 0 {
                break;
            }
        }
    }
    let mut assign = vec![0_usize; n];
    for j in 1..=m {
        let i = p.get(j).copied().unwrap_or(0);
        if i > 0
            && let Some(slot) = assign.get_mut(i - 1)
        {
            *slot = j - 1;
        }
    }
    assign
}

fn build_slots(n: usize, field: &Field<'_>) -> Vec<(Side, P2, f64)> {
    let open = field.open();
    if open.is_empty() || n == 0 {
        return Vec::new();
    }
    let lengths: Vec<f64> = open
        .iter()
        .map(|side| {
            let (lo, hi) = side.span(field.area);
            (hi - lo).max(1.0)
        })
        .collect();
    let total_len: f64 = lengths.iter().sum::<f64>().max(1.0);
    let n_f = f64::from(u32::try_from(n).unwrap_or(0));
    let mut slots = Vec::with_capacity(n.saturating_mul(2));
    for (side, &len) in open.iter().zip(&lengths) {
        let (lo, hi) = side.span(field.area);
        let share_f = (n_f * len / total_len).round().max(1.0);
        let cap = n.saturating_mul(2).max(2);
        let mut primary = 0_usize;
        while primary < cap && f64::from(u32::try_from(primary).unwrap_or(0)) < share_f {
            primary += 1;
        }
        let primary = primary.max(1);
        let want_f = (len / SLOT_STEP).ceil().max(2.0);
        let mut want = 0_usize;
        while want < cap && f64::from(u32::try_from(want).unwrap_or(0)) < want_f {
            want += 1;
        }
        let extra = want.max(primary).saturating_sub(primary);
        let out = field.form.out(*side);
        let p_denom = f64::from(u32::try_from(primary).unwrap_or(1));
        for idx in 0..primary {
            let frac = (f64::from(u32::try_from(idx).unwrap_or(0)) + 0.5) / p_denom;
            slots.push((
                *side,
                side.place(field.area, (hi - lo).mul_add(frac, lo), out),
                0.0,
            ));
        }
        let e_denom = f64::from(u32::try_from(extra.max(1)).unwrap_or(1));
        for idx in 0..extra {
            let frac = (f64::from(u32::try_from(idx).unwrap_or(0)) + 0.5) / e_denom;
            let rank = f64::from(u32::try_from(idx + 1).unwrap_or(1));
            let penalty = if n >= 6 {
                CROWD_SIDE * rank * rank
            } else {
                0.0
            };
            slots.push((
                *side,
                side.place(field.area, (hi - lo).mul_add(frac, lo), out),
                penalty,
            ));
        }
    }
    let mut extra = 0_usize;
    while slots.len() < n {
        let idx = extra % open.len();
        extra += 1;
        let Some(&side) = open.get(idx) else {
            break;
        };
        let (lo, hi) = side.span(field.area);
        let out = field.form.out(side);
        slots.push((
            side,
            side.place(field.area, f64::midpoint(lo, hi), out),
            0.0,
        ));
    }
    slots
}

fn sector_penalty(tip: P2, side: Side, area: crate::ink::flat::Box2) -> f64 {
    let dist = match side {
        Side::Top => (area.high.y - tip.y).max(0.0),
        Side::Bottom => (tip.y - area.low.y).max(0.0),
        Side::Left => (tip.x - area.low.x).max(0.0),
        Side::Right => (area.high.x - tip.x).max(0.0),
    };
    let nearest = (area.high.y - tip.y)
        .max(0.0)
        .min((tip.y - area.low.y).max(0.0))
        .min((tip.x - area.low.x).max(0.0))
        .min((area.high.x - tip.x).max(0.0));
    SECTOR_BIAS * (dist - nearest)
}

pub(super) fn pick_initial<'w>(
    wishes: &'w [Wish],
    field: &Field<'_>,
    index: &Index<'_>,
) -> Vec<Pick<'w>> {
    if field.form.stand == crate::project::part::ring::Stand::Circle
        && let Some(found) = assign_circle(wishes, field, index)
    {
        return found;
    }
    crate::project::part::ring::sides(wishes, field, index)
}

fn assign_circle<'w>(
    wishes: &'w [Wish],
    field: &Field<'_>,
    index: &Index<'_>,
) -> Option<Vec<Pick<'w>>> {
    let n = wishes.len();
    if n == 0 || n > MAX_HUNGARIAN {
        return None;
    }
    let slots = build_slots(n, field);
    if slots.len() < n {
        return None;
    }
    let mut matrix: Vec<Vec<f64>> = Vec::with_capacity(n);
    let mut best_tips: Vec<Vec<Option<P2>>> = Vec::with_capacity(n);
    for wish in wishes {
        let form = field.form.many(wish.numbers.len());
        let mut row = Vec::with_capacity(slots.len());
        let mut tip_row = Vec::with_capacity(slots.len());
        for &(side, center, penalty) in &slots {
            let found = wish
                .tips
                .iter()
                .map(|tip| {
                    let cost = leader_cost(field, tip, center, form, side, index)
                        + penalty
                        + sector_penalty(tip.at, side, field.area);
                    (cost, tip.at)
                })
                .min_by(|a, b| a.0.total_cmp(&b.0));
            match found {
                Some((cost, at)) => {
                    row.push(cost);
                    tip_row.push(Some(at));
                }
                None => {
                    row.push(INF);
                    tip_row.push(None);
                }
            }
        }
        matrix.push(row);
        best_tips.push(tip_row);
    }
    let chosen = hungarian(&matrix);
    let mut out = Vec::with_capacity(n);
    for (i, wish) in wishes.iter().enumerate() {
        let j = chosen.get(i).copied()?;
        let &(side, center, _) = slots.get(j)?;
        let tip = best_tips.get(i)?.get(j).copied().flatten()?;
        let form = field.form.many(wish.numbers.len());
        out.push(Pick {
            wish,
            side,
            tip,
            center,
            form,
        });
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::hungarian;

    #[test]
    fn hungarian_finds_global_minimum_assignment() {
        let cost = vec![
            vec![10.0, 1.0, 9.0],
            vec![2.0, 9.0, 10.0],
            vec![9.0, 10.0, 3.0],
        ];
        assert_eq!(hungarian(&cost), vec![1, 0, 2]);
    }
}
