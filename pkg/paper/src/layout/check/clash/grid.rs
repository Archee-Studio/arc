use std::collections::HashMap;

pub(crate) use crate::ink::flat::Box2;
pub(crate) use crate::ink::flat::wide_cell;

use crate::layout::check::clash::{Plate, Rule};

const MIN_CELL: f64 = 16.0;
const MAX_CELL: f64 = 128.0;
const DEFAULT_CELL: f64 = 32.0;
const MAX_ENTRY_CELLS: i64 = 16;
const MAX_DENSE_CELLS: usize = 65_536;

#[derive(Clone, Copy, Debug)]
struct CellEntry {
    index: usize,
    bounds: Box2,
    cx0: i32,
    cy0: i32,
}

#[derive(Clone, Debug)]
struct DenseCells {
    ox: i32,
    oy: i32,
    cols: usize,
    rows: usize,
    spans: Vec<(u32, u32)>,
}

#[derive(Clone, Debug, Default)]
enum CellMap {
    #[default]
    Empty,
    Dense(DenseCells),
    Sparse(HashMap<(i32, i32), (u32, u32)>),
}

impl CellMap {
    const fn is_empty(&self) -> bool {
        matches!(self, Self::Empty)
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct BoxGrid {
    inv_cell_size: f64,
    overall: Option<Box2>,
    entries: Vec<CellEntry>,
    large: Vec<u32>,
    items: Vec<u32>,
    cells: CellMap,
}

fn finite_box(area: Box2) -> bool {
    area.low.x.is_finite()
        && area.low.y.is_finite()
        && area.high.x.is_finite()
        && area.high.y.is_finite()
        && area.low.x <= area.high.x
        && area.low.y <= area.high.y
}

fn overlaps(a: Box2, b: Box2) -> bool {
    a.high.x >= b.low.x && a.low.x <= b.high.x && a.high.y >= b.low.y && a.low.y <= b.high.y
}

fn pick_cell_size(boxes: &[Box2]) -> f64 {
    let mut spans: Vec<f64> = boxes
        .iter()
        .filter(|b| finite_box(**b))
        .map(|b| (b.high.x - b.low.x).max(b.high.y - b.low.y))
        .filter(|s| s.is_finite() && *s > 0.0)
        .collect();
    if spans.is_empty() {
        return DEFAULT_CELL;
    }
    let mid = spans.len() / 2;
    let (_, median, _) = spans.select_nth_unstable_by(mid, f64::total_cmp);
    median.clamp(MIN_CELL, MAX_CELL)
}

fn cell_span(area: Box2, inv_size: f64) -> Option<(i32, i32, i32, i32)> {
    Some((
        wide_cell(area.low.x, inv_size)?,
        wide_cell(area.high.x, inv_size)?,
        wide_cell(area.low.y, inv_size)?,
        wide_cell(area.high.y, inv_size)?,
    ))
}

type CellTable = (CellMap, Vec<u32>);

fn pack_cells(pairs: &mut [(i32, i32, u32)]) -> CellTable {
    if pairs.is_empty() {
        return (CellMap::Empty, Vec::new());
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
            CellMap::Dense(DenseCells {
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
    let mut cells = HashMap::new();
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
            cells.insert((cx, cy), (s, e));
        }
        start = end;
    }
    (CellMap::Sparse(cells), items)
}

impl BoxGrid {
    pub(crate) fn build(raw: Vec<Box2>) -> Self {
        if raw.is_empty() {
            return Self {
                inv_cell_size: 1.0 / DEFAULT_CELL,
                ..Self::default()
            };
        }
        let inv_cell_size = 1.0 / pick_cell_size(&raw);
        let mut entries = Vec::with_capacity(raw.len());
        let mut large = Vec::new();
        let mut pairs = Vec::new();
        let mut overall: Option<Box2> = None;
        for (index, bounds) in raw.into_iter().enumerate() {
            if !finite_box(bounds) {
                continue;
            }
            let Some((cx0, cx1, cy0, cy1)) = cell_span(bounds, inv_cell_size) else {
                continue;
            };
            overall = Some(match overall {
                None => bounds,
                Some(acc) => acc.joined(bounds),
            });
            let Ok(slot) = u32::try_from(entries.len()) else {
                continue;
            };
            entries.push(CellEntry {
                index,
                bounds,
                cx0,
                cy0,
            });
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
            inv_cell_size,
            overall,
            entries,
            large,
            items,
            cells,
        }
    }

    pub(crate) fn query(&self, area: Box2, mut visit: impl FnMut(usize) -> bool) -> bool {
        if !finite_box(area) || self.entries.is_empty() {
            return false;
        }
        if self.overall.is_some_and(|all| !overlaps(all, area)) {
            return false;
        }
        let Some((qx0, qx1, qy0, qy1)) = cell_span(area, self.inv_cell_size) else {
            return false;
        };
        let q_cells = (i64::from(qx1) - i64::from(qx0) + 1)
            .saturating_mul(i64::from(qy1) - i64::from(qy0) + 1);
        let entry_limit = i64::try_from(self.entries.len()).unwrap_or(i64::MAX);
        if !self.cells.is_empty() && q_cells > entry_limit {
            return self
                .entries
                .iter()
                .any(|e| overlaps(e.bounds, area) && visit(e.index));
        }
        for &slot in &self.large {
            if let Ok(slot) = usize::try_from(slot)
                && let Some(e) = self.entries.get(slot)
                && overlaps(e.bounds, area)
                && visit(e.index)
            {
                return true;
            }
        }
        match &self.cells {
            CellMap::Empty => false,
            CellMap::Dense(dense) => {
                let Ok(cols) = i64::try_from(dense.cols) else {
                    return false;
                };
                let Ok(rows) = i64::try_from(dense.rows) else {
                    return false;
                };
                let lx0 = i64::from(qx0).max(i64::from(dense.ox));
                let lx1 = i64::from(qx1).min(i64::from(dense.ox) + cols - 1);
                let ly0 = i64::from(qy0).max(i64::from(dense.oy));
                let ly1 = i64::from(qy1).min(i64::from(dense.oy) + rows - 1);
                if lx0 > lx1 || ly0 > ly1 {
                    return false;
                }
                let Ok(r0) = usize::try_from(ly0 - i64::from(dense.oy)) else {
                    return false;
                };
                let Ok(r1) = usize::try_from(ly1 - i64::from(dense.oy)) else {
                    return false;
                };
                let Ok(c0) = usize::try_from(lx0 - i64::from(dense.ox)) else {
                    return false;
                };
                let Ok(c1) = usize::try_from(lx1 - i64::from(dense.ox)) else {
                    return false;
                };
                let Ok(mut cy) = i32::try_from(ly0) else {
                    return false;
                };
                let Ok(cx_start) = i32::try_from(lx0) else {
                    return false;
                };
                for row_idx in r0..=r1 {
                    let row = row_idx * dense.cols;
                    let mut cx = cx_start;
                    for col_idx in c0..=c1 {
                        if let Some(&(start, end)) = dense.spans.get(row + col_idx)
                            && start < end
                            && let (Ok(s), Ok(e)) = (usize::try_from(start), usize::try_from(end))
                            && let Some(slice) = self.items.get(s..e)
                        {
                            for &slot in slice {
                                if let Ok(slot) = usize::try_from(slot)
                                    && let Some(e) = self.entries.get(slot)
                                    && e.cx0.max(qx0) == cx
                                    && e.cy0.max(qy0) == cy
                                    && overlaps(e.bounds, area)
                                    && visit(e.index)
                                {
                                    return true;
                                }
                            }
                        }
                        cx = cx.saturating_add(1);
                    }
                    cy = cy.saturating_add(1);
                }
                false
            }
            CellMap::Sparse(cells) => {
                for cy in qy0..=qy1 {
                    for cx in qx0..=qx1 {
                        if let Some(&(start, end)) = cells.get(&(cx, cy))
                            && let (Ok(s), Ok(e)) = (usize::try_from(start), usize::try_from(end))
                            && let Some(slice) = self.items.get(s..e)
                        {
                            for &slot in slice {
                                if let Ok(slot) = usize::try_from(slot)
                                    && let Some(e) = self.entries.get(slot)
                                    && e.cx0.max(qx0) == cx
                                    && e.cy0.max(qy0) == cy
                                    && overlaps(e.bounds, area)
                                    && visit(e.index)
                                {
                                    return true;
                                }
                            }
                        }
                    }
                }
                false
            }
        }
    }
}

pub(crate) struct Grid {
    pub(crate) n_rules: usize,
    pub(crate) n_plates: usize,
    rules: Vec<Rule>,
    rule_grid: BoxGrid,
    plate_grid: BoxGrid,
}

impl Grid {
    pub(crate) fn build(rules: &[Rule], plates: &[Plate]) -> Self {
        let rule_boxes = rules
            .iter()
            .copied()
            .map(|rule| Box2::segment(rule.a, rule.b))
            .collect();
        let plate_boxes = plates.iter().map(Plate::bounds).collect();
        Self {
            n_rules: rules.len(),
            n_plates: plates.len(),
            rules: rules.to_vec(),
            rule_grid: BoxGrid::build(rule_boxes),
            plate_grid: BoxGrid::build(plate_boxes),
        }
    }

    pub(crate) fn rules_in(&self, area: Box2, mut f: impl FnMut(&Rule)) {
        self.rule_grid.query(area, |idx| {
            if let Some(rule) = self.rules.get(idx) {
                f(rule);
            }
            false
        });
    }

    pub(crate) fn plates_in(&self, area: Box2, mut f: impl FnMut(usize)) {
        self.plate_grid.query(area, |idx| {
            f(idx);
            false
        });
    }
}
