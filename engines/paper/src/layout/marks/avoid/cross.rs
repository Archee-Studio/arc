use std::collections::HashMap;
use std::f64::consts::SQRT_2;

pub(crate) use crate::layout::check::clash::Rule;
pub(crate) use crate::ink::flat::wide_cell;
pub(crate) use crate::ink::flat::{Box2, Ink, P2};

const MIN_CELL: f64 = 8.0;
const MAX_CELL: f64 = 64.0;
const DEFAULT_CELL: f64 = 32.0;
const MAX_ENTRY_CELLS: i64 = 16;
const MAX_DENSE_CELLS: usize = 65_536;
const MIN_SEG_LEN: f64 = 1e-6;
const PARALLEL_EPS: f64 = 1e-9;
const U_EPS: f64 = 1e-6;
const T_END_EPS: f64 = 1e-9;

#[derive(Clone, Copy)]
struct Entry {
    rule: Rule,
    bounds: Box2,
}

struct Dense {
    ox: i32,
    oy: i32,
    cols: usize,
    rows: usize,
    spans: Vec<(u32, u32)>,
}

enum Cells {
    Empty,
    Dense(Dense),
    Sparse(HashMap<(i32, i32), (u32, u32)>),
}

pub(crate) struct Scratch {
    seen: Vec<u32>,
    stamp: u32,
}

impl Scratch {
    pub(crate) fn new() -> Self {
        Self {
            seen: Vec::new(),
            stamp: 0,
        }
    }

    fn reset(&mut self, len: usize) {
        if self.seen.len() < len {
            self.seen.resize(len, 0);
        }
        if self.stamp == u32::MAX {
            self.seen.fill(0);
            self.stamp = 1;
        } else {
            self.stamp += 1;
        }
    }

    fn mark(&mut self, idx: usize) -> bool {
        if let Some(slot) = self.seen.get_mut(idx) {
            if *slot == self.stamp {
                return false;
            }
            *slot = self.stamp;
            return true;
        }
        false
    }
}

pub(crate) struct OutlineIndex {
    cell: f64,
    inv_cell: f64,
    overall: Option<Box2>,
    entries: Vec<Entry>,
    large: Vec<u32>,
    items: Vec<u32>,
    cells: Cells,
}

fn cross(a: P2, b: P2) -> f64 {
    a.x.mul_add(b.y, -(a.y * b.x))
}

fn finite_p2(p: P2) -> bool {
    p.x.is_finite() && p.y.is_finite()
}

fn finite_box(area: Box2) -> bool {
    finite_p2(area.low)
        && finite_p2(area.high)
        && area.low.x <= area.high.x
        && area.low.y <= area.high.y
}

fn overlaps(a: Box2, b: Box2) -> bool {
    a.high.x >= b.low.x && a.low.x <= b.high.x && a.high.y >= b.low.y && a.low.y <= b.high.y
}

fn pick_cell(entries: &[Entry]) -> f64 {
    let mut spans: Vec<f64> = entries
        .iter()
        .map(|e| (e.bounds.high.x - e.bounds.low.x).max(e.bounds.high.y - e.bounds.low.y))
        .filter(|s| s.is_finite() && *s > 0.0)
        .collect();
    if spans.is_empty() {
        return DEFAULT_CELL;
    }
    let mid = spans.len() / 2;
    let (_, median, _) = spans.select_nth_unstable_by(mid, f64::total_cmp);
    median.clamp(MIN_CELL, MAX_CELL)
}

fn cell_span(area: Box2, inv_cell: f64) -> Option<(i32, i32, i32, i32)> {
    Some((
        wide_cell(area.low.x, inv_cell)?,
        wide_cell(area.high.x, inv_cell)?,
        wide_cell(area.low.y, inv_cell)?,
        wide_cell(area.high.y, inv_cell)?,
    ))
}

fn pack_cells(pairs: &mut [(i32, i32, u32)]) -> (Cells, Vec<u32>) {
    if pairs.is_empty() {
        return (Cells::Empty, Vec::new());
    }
    let mut min_x = i32::MAX;
    let mut max_x = i32::MIN;
    let mut min_y = i32::MAX;
    let mut max_y = i32::MIN;
    for &(cx, cy, _) in pairs.iter() {
        min_x = min_x.min(cx);
        max_x = max_x.max(cx);
        min_y = min_y.min(cy);
        max_y = max_y.max(cy);
    }
    let cols = usize::try_from(i64::from(max_x) - i64::from(min_x) + 1).ok();
    let rows = usize::try_from(i64::from(max_y) - i64::from(min_y) + 1).ok();
    let dense = cols
        .zip(rows)
        .filter(|&(c, r)| c.checked_mul(r).is_some_and(|n| n <= MAX_DENSE_CELLS));
    if let Some((cols, rows)) = dense {
        let mut counts = vec![0_u32; cols * rows];
        for &(cx, cy, _) in pairs.iter() {
            if let (Ok(col), Ok(row)) = (
                usize::try_from(i64::from(cx) - i64::from(min_x)),
                usize::try_from(i64::from(cy) - i64::from(min_y)),
            ) && let Some(count) = counts.get_mut(row * cols + col)
            {
                *count = count.saturating_add(1);
            }
        }
        let mut spans = Vec::with_capacity(cols * rows);
        let mut cursor = Vec::with_capacity(cols * rows);
        let mut total = 0_u32;
        for c in counts {
            let next = total.saturating_add(c);
            spans.push((total, next));
            cursor.push(total);
            total = next;
        }
        let mut items = vec![0_u32; usize::try_from(total).unwrap_or(0)];
        for &(cx, cy, slot) in pairs.iter() {
            if let (Ok(col), Ok(row)) = (
                usize::try_from(i64::from(cx) - i64::from(min_x)),
                usize::try_from(i64::from(cy) - i64::from(min_y)),
            ) && let Some(cur) = cursor.get_mut(row * cols + col)
            {
                if let Ok(pos) = usize::try_from(*cur)
                    && let Some(dst) = items.get_mut(pos)
                {
                    *dst = slot;
                }
                *cur = cur.saturating_add(1);
            }
        }
        return (
            Cells::Dense(Dense {
                ox: min_x,
                oy: min_y,
                cols,
                rows,
                spans,
            }),
            items,
        );
    }
    pairs.sort_unstable_by_key(|&(cx, cy, _)| (cx, cy));
    let mut items = Vec::with_capacity(pairs.len());
    let mut map = HashMap::new();
    let mut start = 0_usize;
    while let Some(&(cx, cy, _)) = pairs.get(start) {
        let mut end = start;
        while let Some(&(nx, ny, slot)) = pairs.get(end) {
            if nx != cx || ny != cy {
                break;
            }
            items.push(slot);
            end += 1;
        }
        if let (Ok(s), Ok(e)) = (u32::try_from(start), u32::try_from(end)) {
            map.insert((cx, cy), (s, e));
        }
        start = end;
    }
    (Cells::Sparse(map), items)
}

fn interior_crosses(p: P2, q: P2, r: P2, s: P2, eps_start: f64, eps_end: f64) -> bool {
    let d1 = P2::new(q.x - p.x, q.y - p.y);
    let d2 = P2::new(s.x - r.x, s.y - r.y);
    let denom = cross(d1, d2);
    if denom.abs() < PARALLEL_EPS {
        return false;
    }
    let diff = P2::new(r.x - p.x, r.y - p.y);
    let t = cross(diff, d2) / denom;
    let u = cross(diff, d1) / denom;
    t > eps_start && t < 1.0 - eps_end && u > -U_EPS && u < 1.0 + U_EPS
}

impl OutlineIndex {
    pub(crate) fn build(rules: &[Rule]) -> Self {
        let mut entries = Vec::new();
        for &rule in rules {
            if !matches!(rule.ink, Ink::Outline | Ink::Hatch) {
                continue;
            }
            if !(finite_p2(rule.a) && finite_p2(rule.b)) {
                continue;
            }
            let bounds = Box2::spanned(rule.a, rule.b);
            entries.push(Entry { rule, bounds });
        }
        if entries.is_empty() {
            return Self {
                cell: DEFAULT_CELL,
                inv_cell: 1.0 / DEFAULT_CELL,
                overall: None,
                entries,
                large: Vec::new(),
                items: Vec::new(),
                cells: Cells::Empty,
            };
        }
        let cell = pick_cell(&entries);
        let inv_cell = 1.0 / cell;
        let mut overall: Option<Box2> = None;
        let mut large = Vec::new();
        let mut pairs = Vec::new();
        for (idx, entry) in entries.iter().enumerate() {
            let Some((cx0, cx1, cy0, cy1)) = cell_span(entry.bounds, inv_cell) else {
                continue;
            };
            overall = Some(match overall {
                None => entry.bounds,
                Some(acc) => acc.joined(entry.bounds),
            });
            let Ok(slot) = u32::try_from(idx) else {
                continue;
            };
            let w = i64::from(cx1) - i64::from(cx0) + 1;
            let h = i64::from(cy1) - i64::from(cy0) + 1;
            if w.saturating_mul(h) > MAX_ENTRY_CELLS {
                large.push(slot);
                continue;
            }
            for cy in cy0..=cy1 {
                for cx in cx0..=cx1 {
                    pairs.push((cx, cy, slot));
                }
            }
        }
        let (cells, items) = pack_cells(&mut pairs);
        Self {
            cell,
            inv_cell,
            overall,
            entries,
            large,
            items,
            cells,
        }
    }

    fn cell_slice(&self, cx: i32, cy: i32) -> &[u32] {
        match &self.cells {
            Cells::Empty => &[],
            Cells::Dense(dense) => {
                let Ok(col) = usize::try_from(i64::from(cx) - i64::from(dense.ox)) else {
                    return &[];
                };
                let Ok(row) = usize::try_from(i64::from(cy) - i64::from(dense.oy)) else {
                    return &[];
                };
                if col >= dense.cols || row >= dense.rows {
                    return &[];
                }
                let Some(&(start, end)) = dense.spans.get(row * dense.cols + col) else {
                    return &[];
                };
                match (usize::try_from(start), usize::try_from(end)) {
                    (Ok(s), Ok(e)) => self.items.get(s..e).unwrap_or(&[]),
                    _ => &[],
                }
            }
            Cells::Sparse(map) => {
                let Some(&(start, end)) = map.get(&(cx, cy)) else {
                    return &[];
                };
                match (usize::try_from(start), usize::try_from(end)) {
                    (Ok(s), Ok(e)) => self.items.get(s..e).unwrap_or(&[]),
                    _ => &[],
                }
            }
        }
    }

    pub(crate) fn query_box(
        &self,
        area: Box2,
        scratch: &mut Scratch,
        mut visit: impl FnMut(&Rule) -> bool,
    ) -> bool {
        if self.entries.is_empty() || !finite_box(area) {
            return false;
        }
        if self.overall.is_some_and(|all| !overlaps(all, area)) {
            return false;
        }
        let Some((qx0, qx1, qy0, qy1)) = cell_span(area, self.inv_cell) else {
            return false;
        };
        scratch.reset(self.entries.len());
        for &slot in &self.large {
            if let Ok(idx) = usize::try_from(slot)
                && let Some(entry) = self.entries.get(idx)
                && overlaps(entry.bounds, area)
                && scratch.mark(idx)
                && visit(&entry.rule)
            {
                return true;
            }
        }
        let q_cells = (i64::from(qx1) - i64::from(qx0) + 1)
            .saturating_mul(i64::from(qy1) - i64::from(qy0) + 1);
        let entry_limit = i64::try_from(self.entries.len()).unwrap_or(i64::MAX);
        if q_cells > entry_limit {
            for (idx, entry) in self.entries.iter().enumerate() {
                if overlaps(entry.bounds, area) && scratch.mark(idx) && visit(&entry.rule) {
                    return true;
                }
            }
            return false;
        }
        for cy in qy0..=qy1 {
            for cx in qx0..=qx1 {
                for &slot in self.cell_slice(cx, cy) {
                    if let Ok(idx) = usize::try_from(slot)
                        && let Some(entry) = self.entries.get(idx)
                        && overlaps(entry.bounds, area)
                        && scratch.mark(idx)
                        && visit(&entry.rule)
                    {
                        return true;
                    }
                }
            }
        }
        false
    }

    pub(crate) fn crossings_dda(
        &self,
        a: P2,
        b: P2,
        eps_start: f64,
        eps_end: f64,
        scratch: &mut Scratch,
        mut on_hit: impl FnMut(Ink) -> bool,
    ) -> bool {
        if self.entries.is_empty() || !finite_p2(a) || !finite_p2(b) {
            return false;
        }
        let len = a.to(b);
        if len < MIN_SEG_LEN {
            return false;
        }
        let seg_box = Box2::spanned(a, b);
        if self.overall.is_some_and(|all| !overlaps(all, seg_box)) {
            return false;
        }
        let (Some(mut cx), Some(mut cy)) =
            (wide_cell(a.x, self.inv_cell), wide_cell(a.y, self.inv_cell))
        else {
            return false;
        };
        let (Some(cx1), Some(cy1)) = (wide_cell(b.x, self.inv_cell), wide_cell(b.y, self.inv_cell))
        else {
            return false;
        };
        scratch.reset(self.entries.len());
        for &slot in &self.large {
            if let Ok(idx) = usize::try_from(slot)
                && let Some(entry) = self.entries.get(idx)
                && overlaps(entry.bounds, seg_box)
                && scratch.mark(idx)
                && interior_crosses(a, b, entry.rule.a, entry.rule.b, eps_start, eps_end)
                && on_hit(entry.rule.ink)
            {
                return true;
            }
        }
        let dx = b.x - a.x;
        let dy = b.y - a.y;
        let step_x = if dx > 0.0 {
            1_i32
        } else if dx < 0.0 {
            -1_i32
        } else {
            0_i32
        };
        let step_y = if dy > 0.0 {
            1_i32
        } else if dy < 0.0 {
            -1_i32
        } else {
            0_i32
        };
        let t_delta_x = if dx.abs() > 1e-12 {
            self.cell / dx.abs()
        } else {
            f64::INFINITY
        };
        let t_delta_y = if dy.abs() > 1e-12 {
            self.cell / dy.abs()
        } else {
            f64::INFINITY
        };
        let mut t_max_x = if step_x > 0 {
            ((f64::from(cx) + 1.0).mul_add(self.cell, -a.x) / dx).max(0.0)
        } else if step_x < 0 {
            (f64::from(cx).mul_add(self.cell, -a.x) / dx).max(0.0)
        } else {
            f64::INFINITY
        };
        let mut t_max_y = if step_y > 0 {
            ((f64::from(cy) + 1.0).mul_add(self.cell, -a.y) / dy).max(0.0)
        } else if step_y < 0 {
            (f64::from(cy).mul_add(self.cell, -a.y) / dy).max(0.0)
        } else {
            f64::INFINITY
        };
        let max_steps =
            (i64::from(cx1) - i64::from(cx)).abs() + (i64::from(cy1) - i64::from(cy)).abs() + 2;
        for _ in 0..max_steps {
            for &slot in self.cell_slice(cx, cy) {
                if let Ok(idx) = usize::try_from(slot)
                    && let Some(entry) = self.entries.get(idx)
                    && overlaps(entry.bounds, seg_box)
                    && scratch.mark(idx)
                    && interior_crosses(a, b, entry.rule.a, entry.rule.b, eps_start, eps_end)
                    && on_hit(entry.rule.ink)
                {
                    return true;
                }
            }
            if cx == cx1 && cy == cy1 {
                break;
            }
            if t_max_x < t_max_y {
                if t_max_x > 1.0 + T_END_EPS {
                    break;
                }
                cx = cx.saturating_add(step_x);
                t_max_x += t_delta_x;
            } else {
                if t_max_y > 1.0 + T_END_EPS {
                    break;
                }
                cy = cy.saturating_add(step_y);
                t_max_y += t_delta_y;
            }
        }
        false
    }

    pub(crate) fn plate_pad(around: f64) -> f64 {
        around * SQRT_2
    }
}
