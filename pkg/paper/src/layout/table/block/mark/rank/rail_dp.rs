use crate::ink::flat::P2;
use crate::layout::table::block::mark::rank::grid::RankGrid;
use crate::layout::table::block::mark::rank::roam::settle;
use crate::layout::table::block::mark::rank::{Ground, Line, Rest, Row, along, level, put};
use crate::project::part::ring::{Side, Spot, Wish, crossed};

const MIN_EXTRA_PITCH: f64 = 1.5;
const PREF_PITCH_FACTOR: f64 = 1.25;
const PREF_PITCH_FLOOR: f64 = 10.0;
const MAX_PITCH_FACTOR: f64 = 1.75;
const WIDE_PITCH_FACTOR: f64 = 2.2;
const PITCH_STEP: f64 = 0.5;
const START_STEP: f64 = 2.0;
const SPREAD_WEIGHT: f64 = 8.0;
const CENTROID_WEIGHT: f64 = 0.4;
const SHALLOW_SIN: f64 = 0.258_819_045_102_520_74;
const SHALLOW_WEIGHT: f64 = 120.0;
const BLOCK_PENALTY: f64 = 2000.0;
const GAP_SPLIT_MM: f64 = 60.0;
const MIN_REBALANCE_TOTAL: usize = 6;
const MIN_CROWD_TOTAL: usize = 8;
const CROWD_SHARE: f64 = 0.55;

fn sort_canonical(row: &mut Row, side: Side, line_at: f64) {
    let depth = |p: P2| {
        if level(side) {
            (p.y - line_at).abs()
        } else {
            (p.x - line_at).abs()
        }
    };
    row.spots.sort_by(|a, b| {
        along(side, a.tip)
            .total_cmp(&along(side, b.tip))
            .then_with(|| depth(b.tip).total_cmp(&depth(a.tip)))
    });
}

fn train_places(ground: &Ground<'_>, row: &Row, line_at: f64, start: f64, pitch: f64) -> Vec<P2> {
    let mut at = start;
    let mut out = Vec::with_capacity(row.spots.len());
    for spot in &row.spots {
        out.push(put(row.side, line_at, at));
        if level(row.side) {
            at += pitch;
        } else {
            at += pitch + ground.many(spot).deep();
        }
    }
    out
}

fn train_cost(
    ground: &Ground<'_>,
    row: &Row,
    line: &Line,
    places: &[P2],
    rest: &Rest,
    grid: &RankGrid,
    (pitch, pref, mean_t, most): (f64, f64, f64, f64),
) -> Option<f64> {
    let count = f64::from(u32::try_from(row.spots.len()).unwrap_or(0));
    let spread = SPREAD_WEIGHT * (pitch - pref) * (pitch - pref) * count;
    let first = places.first().copied().unwrap_or_default();
    let last = places.last().copied().unwrap_or_default();
    let mid = 0.5 * (along(row.side, first) + along(row.side, last));
    let cent = CENTROID_WEIGHT * (mid - mean_t).abs();
    let mut blocked = 0.0;
    for at in places {
        if line.blocked(along(row.side, *at)) {
            blocked += BLOCK_PENALTY;
        }
    }
    let mut shallow = 0.0;
    for (spot, at) in row.spots.iter().zip(places) {
        let lead = ground.lead(spot, *at);
        let way = lead.0.way(lead.1);
        let sin_h = way.x.abs().min(way.y.abs());
        if sin_h < SHALLOW_SIN && lead.0.to(lead.1) > 8.0 {
            shallow += SHALLOW_WEIGHT * (SHALLOW_SIN - sin_h) / SHALLOW_SIN;
        }
    }
    let pre = spread + cent + blocked + shallow;
    if pre >= most {
        return None;
    }
    let body = ground.under(row, places, rest, grid, most - pre)?;
    Some(pre + body)
}

fn search_band(
    ground: &Ground<'_>,
    row: &Row,
    rest: &Rest,
    line: &Line,
    grid: &RankGrid,
    (min_p, max_p, pref, mean_t): (f64, f64, f64, f64),
) -> Option<(f64, Vec<P2>)> {
    let n = row.spots.len();
    if n == 0 {
        return None;
    }
    let d = ground.form.rule.circle.max(1.0);
    let (one, two) = (
        along(row.side, ground.area.low),
        along(row.side, ground.area.high),
    );
    let (low, high) = (one.min(two) - 1.5 * d, one.max(two) + 1.5 * d);
    let gaps = f64::from(u32::try_from(n.saturating_sub(1)).unwrap_or(0));
    let extra: f64 = if level(row.side) {
        0.0
    } else {
        row.spots
            .iter()
            .take(n.saturating_sub(1))
            .map(|spot| ground.many(spot).deep())
            .sum()
    };
    let mut found: Option<(f64, Vec<P2>)> = None;
    let mut pitch = min_p;
    while pitch <= max_p + 1e-9 {
        let total_len = pitch.mul_add(gaps, extra);
        let centered = mean_t - 0.5 * total_len;
        let start_lo = low.min(centered - d);
        let start_hi = (high - total_len).max(low).max(centered + d);
        let mut start = start_lo;
        while start <= start_hi + 1e-9 {
            let places = train_places(ground, row, line.at, start, pitch);
            let most = found.as_ref().map_or(f64::INFINITY, |best| best.0 - 1e-9);
            if let Some(cost) =
                train_cost(ground, row, line, &places, rest, grid, (pitch, pref, mean_t, most))
            {
                found = Some((cost, places));
            }
            start += START_STEP;
        }
        pitch += PITCH_STEP;
    }
    found
}

pub(super) fn best_rail(
    ground: &Ground<'_>,
    row: &Row,
    rest: &Rest,
    line: &Line,
    grid: &RankGrid,
) -> Option<(f64, Vec<P2>)> {
    let n = row.spots.len();
    if n == 0 {
        return None;
    }
    let d = ground.form.rule.circle.max(1.0);
    let min_p = d + MIN_EXTRA_PITCH;
    let pref = (PREF_PITCH_FACTOR * d).max(PREF_PITCH_FLOOR);
    let max_p = (MAX_PITCH_FACTOR * d).max(min_p);
    let wide_p = (WIDE_PITCH_FACTOR * d).max(max_p);
    let sum_t: f64 = row.spots.iter().map(|s| along(row.side, s.tip)).sum();
    let mean_t = sum_t / f64::from(u32::try_from(n).unwrap_or(1));
    let mut best = search_band(ground, row, rest, line, grid, (min_p, max_p, pref, mean_t));
    let clean = best
        .as_ref()
        .is_some_and(|(cost, _)| *cost < BLOCK_PENALTY * 0.5);
    if !clean && n > 1 {
        let wide = search_band(
            ground,
            row,
            rest,
            line,
            grid,
            (max_p + PITCH_STEP, wide_p, pref, mean_t),
        );
        if let Some(cand) = wide
            && best.as_ref().is_none_or(|cur| cand.0 < cur.0)
        {
            best = Some(cand);
        }
    }
    best
}

pub(super) fn prepare_row(ground: &Ground<'_>, row: &mut Row) {
    let line_at = ground.past(row.side);
    sort_canonical(row, row.side, line_at);
}

fn adjacent_indices(side: Side) -> [usize; 2] {
    match side {
        Side::Left | Side::Right => [1, 3],
        Side::Top | Side::Bottom => [0, 2],
    }
}

fn count_crossings(ground: &Ground<'_>, rows: &[Row], placed: &[Vec<P2>]) -> usize {
    let leads: Vec<(P2, P2)> = rows
        .iter()
        .zip(placed)
        .flat_map(|(row, places)| row.spots.iter().zip(places).map(|(s, p)| ground.lead(s, *p)))
        .collect();
    let mut total = 0_usize;
    for (i, a) in leads.iter().enumerate() {
        for b in leads.iter().skip(i + 1) {
            if crossed(*a, *b) {
                total += 1;
            }
        }
    }
    total
}

fn count_dim_hits(ground: &Ground<'_>, grid: &RankGrid, rows: &[Row], placed: &[Vec<P2>]) -> usize {
    let mut hits = 0_usize;
    for (row, places) in rows.iter().zip(placed) {
        for (spot, at) in row.spots.iter().zip(places) {
            let lead = ground.lead(spot, *at);
            if grid.dims_crossed(ground.dims, lead) > 0.0
                || grid.text_cost(ground.texts, lead, 1.0, 0.0) > 0.0
            {
                hits += 1;
            }
        }
    }
    hits
}

fn try_move_indices(
    ground: &Ground<'_>,
    grid: &RankGrid,
    rows: &[Row],
    placed: &[Vec<P2>],
    (from, to): (usize, usize),
    move_indices: &[usize],
    wishes: &[Wish],
) -> Option<(Vec<Row>, Vec<Vec<P2>>)> {
    let to_side = rows.get(to)?.side;
    if !ground.open(to_side) || move_indices.is_empty() {
        return None;
    }
    let mut next = rows.to_vec();
    let mut at = placed.to_vec();
    let mut moved: Vec<Spot> = Vec::with_capacity(move_indices.len());
    let mut descending = move_indices.to_vec();
    descending.sort_unstable_by(|a, b| b.cmp(a));
    for idx in descending {
        if let (Some(src), Some(src_p)) = (next.get_mut(from), at.get_mut(from))
            && idx < src.spots.len()
        {
            moved.push(src.spots.remove(idx));
            if idx < src_p.len() {
                src_p.remove(idx);
            }
        }
    }
    let dst_line = ground.past(to_side);
    for mut spot in moved {
        spot.up = to_side == Side::Top;
        spot.center = put(to_side, dst_line, along(to_side, spot.tip));
        if let (Some(dst), Some(dst_p)) = (next.get_mut(to), at.get_mut(to)) {
            dst.spots.push(spot.clone());
            dst_p.push(spot.center);
        }
    }
    if let Some(dst) = next.get_mut(to) {
        sort_canonical(dst, to_side, dst_line);
    }
    if let (Some(src), Some(src_p)) = (next.get_mut(from), at.get_mut(from))
        && !src.spots.is_empty()
    {
        let src_line = ground.past(src.side);
        sort_canonical(src, src.side, src_line);
        *src_p = src.spots.iter().map(|s| s.center).collect();
    }
    settle(ground, grid, (&mut next, &mut at), to, wishes);
    if next.get(from).is_some_and(|r| !r.spots.is_empty()) {
        settle(ground, grid, (&mut next, &mut at), from, wishes);
    }
    Some((next, at))
}

fn nearest_adj(ground: &Ground<'_>, side: Side, rows: &[Row], tip: P2) -> Vec<usize> {
    let mut adj: Vec<(f64, usize)> = adjacent_indices(side)
        .into_iter()
        .filter_map(|idx| {
            let row = rows.get(idx)?;
            if !ground.open(row.side) {
                return None;
            }
            let line = ground.past(row.side);
            let dist = if level(row.side) {
                (tip.y - line).abs()
            } else {
                (tip.x - line).abs()
            };
            Some((dist, idx))
        })
        .collect();
    adj.sort_by(|a, b| a.0.total_cmp(&b.0));
    adj.into_iter().map(|(_, idx)| idx).collect()
}

pub(super) fn rebalance_rows(
    ground: &Ground<'_>,
    grid: &RankGrid,
    (rows, placed): (&mut Vec<Row>, &mut Vec<Vec<P2>>),
    wishes: &[Wish],
) {
    let total: usize = rows.iter().map(|r| r.spots.len()).sum();
    if total < MIN_REBALANCE_TOTAL {
        return;
    }
    let mut base_cross = count_crossings(ground, rows, placed);
    let mut base_dims = count_dim_hits(ground, grid, rows, placed);
    for from in 0..rows.len() {
        let Some((side, single_tip)) = rows.get(from).and_then(|r| {
            if r.spots.len() == 1 {
                Some((r.side, r.spots.first()?.tip))
            } else {
                None
            }
        }) else {
            continue;
        };
        for to in nearest_adj(ground, side, rows, single_tip) {
            if rows.get(to).is_none_or(|r| r.spots.is_empty()) {
                continue;
            }
            if let Some((next, at)) =
                try_move_indices(ground, grid, rows, placed, (from, to), &[0], wishes)
            {
                let c = count_crossings(ground, &next, &at);
                let d = count_dim_hits(ground, grid, &next, &at);
                if c <= base_cross && d <= base_dims {
                    (*rows, *placed) = (next, at);
                    base_cross = c;
                    base_dims = d;
                    break;
                }
            }
        }
    }
    for from in 0..rows.len() {
        let Some(row) = rows.get(from) else {
            continue;
        };
        if level(row.side) || row.spots.len() < 4 {
            continue;
        }
        let side = row.side;
        let coords: Vec<f64> = row.spots.iter().map(|s| along(side, s.tip)).collect();
        let mut best_gap = (0.0_f64, 0_usize);
        for (idx, pair) in coords.windows(2).enumerate() {
            if let [a, b] = pair {
                let g = (b - a).abs();
                if g > best_gap.0 {
                    best_gap = (g, idx + 1);
                }
            }
        }
        if best_gap.0 <= GAP_SPLIT_MM {
            continue;
        }
        let split = best_gap.1;
        let len = row.spots.len();
        let cluster: Vec<usize> = if split <= len - split {
            (0..split).collect()
        } else {
            (split..len).collect()
        };
        let Some(anchor_tip) = cluster
            .first()
            .and_then(|idx| row.spots.get(*idx))
            .map(|s| s.tip)
        else {
            continue;
        };
        for to in nearest_adj(ground, side, rows, anchor_tip) {
            if let Some((next, at)) =
                try_move_indices(ground, grid, rows, placed, (from, to), &cluster, wishes)
            {
                let c = count_crossings(ground, &next, &at);
                let d = count_dim_hits(ground, grid, &next, &at);
                if c <= base_cross && d <= base_dims {
                    (*rows, *placed) = (next, at);
                    base_cross = c;
                    base_dims = d;
                    break;
                }
            }
        }
    }
    if total >= MIN_CROWD_TOTAL {
        let max_side = f64::from(u32::try_from(total).unwrap_or(0)) * CROWD_SHARE;
        for _ in 0..4 {
            let mut moved = false;
            for from in 0..rows.len() {
                let Some(row) = rows.get(from) else {
                    continue;
                };
                if f64::from(u32::try_from(row.spots.len()).unwrap_or(0)) <= max_side {
                    continue;
                }
                let side = row.side;
                let last_idx = row.spots.len().saturating_sub(1);
                for pick_idx in [0, last_idx] {
                    let Some(tip) = row.spots.get(pick_idx).map(|s| s.tip) else {
                        continue;
                    };
                    let mut adj: Vec<usize> = nearest_adj(ground, side, rows, tip)
                        .into_iter()
                        .filter(|&to| {
                            rows.get(to)
                                .is_some_and(|r| r.spots.len() < (total / 4).max(2))
                        })
                        .collect();
                    adj.truncate(1);
                    if let Some(to) = adj.into_iter().next()
                        && let Some((next, at)) = try_move_indices(
                            ground,
                            grid,
                            rows,
                            placed,
                            (from, to),
                            &[pick_idx],
                            wishes,
                        )
                    {
                        let c = count_crossings(ground, &next, &at);
                        let d = count_dim_hits(ground, grid, &next, &at);
                        if c <= base_cross && d <= base_dims {
                            (*rows, *placed) = (next, at);
                            base_cross = c;
                            base_dims = d;
                            moved = true;
                            break;
                        }
                    }
                }
                if moved {
                    break;
                }
            }
            if !moved {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ink::flat::Box2;
    use crate::ink::norm::Number;
    use crate::project::part::ring::{Form, Stand};

    #[test]
    fn contiguous_train_has_uniform_compact_pitch_without_holes() {
        let area = Box2 {
            low: P2::new(0.0, 0.0),
            high: P2::new(200.0, 100.0),
        };
        let form = Form::new(Stand::Circle, Number::USUAL);
        let ground = Ground {
            area,
            form,
            texts: &[],
            rules: &[],
            dims: &[],
            outlines: &[],
            walls: &[],
            shut: [false; 4],
        };
        let top = ground.past(Side::Top);
        let spot = |n: usize, x: f64| Spot {
            numbers: vec![n],
            up: true,
            tip: P2::new(x, 80.0),
            center: P2::new(x, top),
        };
        let mut row = Row {
            side: Side::Top,
            spots: vec![spot(1, 30.0), spot(2, 42.0), spot(3, 54.0), spot(4, 150.0)],
        };
        prepare_row(&ground, &mut row);
        let line = Line {
            at: top,
            shut: vec![(48.0, 56.0)],
        };
        let rest = Rest {
            boxes: Vec::new(),
            leads: Vec::new(),
        };
        let grid = RankGrid::build(&ground);
        let found = best_rail(&ground, &row, &rest, &line, &grid);
        assert!(found.is_some());
        if let Some((_, places)) = found {
            let steps: Vec<f64> = places
                .windows(2)
                .filter_map(|w| match w {
                    [a, b] => Some(b.x - a.x),
                    _ => None,
                })
                .collect();
            let first = steps.first().copied().unwrap_or(0.0);
            assert!(
                (9.0..=15.0).contains(&first),
                "expected compact pitch in [9, 15] mm, got {first}"
            );
            assert!(
                steps.iter().all(|s| (s - first).abs() < 1e-6),
                "expected uniform contiguous pitch with zero hole-skipping: {steps:?}"
            );
        }
    }
}
