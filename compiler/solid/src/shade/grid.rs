use super::{CELLS, Group, Part, SCRATCH, SLACK, cell};
use crate::body::{Leaf, Mark, has_deep_merged_slice, merged_into};
use crate::vector::V3;

pub(super) const DEEP: f64 = 1e-5;
const PART_GRID_MIN: usize = 10;
const PART_GRID_MAX: usize = 16;
const PART_GRID_LIMIT: usize = 4096;

#[inline]
pub(super) fn deep((a, b): &(f64, f64)) -> bool {
    b - a.max(0.0) > DEEP
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Area {
    pub(super) low: (f64, f64),
    pub(super) high: (f64, f64),
}

impl Area {
    pub(super) const NONE: Self = Self {
        low: (f64::INFINITY, f64::INFINITY),
        high: (f64::NEG_INFINITY, f64::NEG_INFINITY),
    };

    #[inline]
    pub(super) fn holds(&self, (x, y): (f64, f64)) -> bool {
        self.low.0 <= x && x <= self.high.0 && self.low.1 <= y && y <= self.high.1
    }

    #[inline]
    pub(super) fn meets(&self, other: &Self) -> bool {
        self.low.0 <= other.high.0
            && other.low.0 <= self.high.0
            && self.low.1 <= other.high.1
            && other.low.1 <= self.high.1
    }

    pub(super) const fn joined(self, other: &Self) -> Self {
        Self {
            low: (self.low.0.min(other.low.0), self.low.1.min(other.low.1)),
            high: (self.high.0.max(other.high.0), self.high.1.max(other.high.1)),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct GroupBound {
    pub(super) area: Area,
    pub(super) top: f64,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct PartBound {
    pub(super) area: Area,
    pub(super) top: f64,
}

#[derive(Debug)]
pub(super) struct PartSet<'a> {
    area: Area,
    dim: usize,
    inv_step: (f64, f64),
    offsets: Vec<u32>,
    items: Vec<u32>,
    bounds: Vec<PartBound>,
    pub(super) parts: Vec<Part<'a>>,
}

fn grid_dim(count: usize) -> usize {
    (count.isqrt() * 2).clamp(4, PART_GRID_MAX)
}

type GridBuild = (Vec<u32>, Vec<u32>, (f64, f64));

fn build_csr(bounds: &[PartBound], area: Area, dim: usize) -> Option<GridBuild> {
    let wide = f64::from(u32::try_from(dim).ok()?);
    let inv_step = (
        wide / (area.high.0 - area.low.0).max(SLACK),
        wide / (area.high.1 - area.low.1).max(SLACK),
    );
    let place = |(x, y): (f64, f64)| {
        (
            cell((x - area.low.0) * inv_step.0, dim),
            cell((y - area.low.1) * inv_step.1, dim),
        )
    };
    let mut counts = vec![0_u32; dim * dim];
    let mut spans = Vec::with_capacity(bounds.len());
    for (idx, b) in bounds.iter().enumerate() {
        let idx_u32 = u32::try_from(idx).ok()?;
        let (lo, hi) = (place(b.area.low), place(b.area.high));
        for row in lo.1..=hi.1 {
            for col in lo.0..=hi.0 {
                if let Some(slot) = counts.get_mut(row * dim + col) {
                    *slot = slot.saturating_add(1);
                }
            }
        }
        spans.push((idx_u32, lo.0, lo.1, hi.0, hi.1));
    }
    let mut offsets = Vec::with_capacity(dim * dim + 1);
    let mut total = 0_u32;
    offsets.push(0);
    for &c in &counts {
        total = total.checked_add(c)?;
        offsets.push(total);
    }
    let mut items = vec![0_u32; usize::try_from(total).ok()?];
    let mut cursor = offsets.clone();
    for (idx_u32, lo_x, lo_y, hi_x, hi_y) in spans {
        for row in lo_y..=hi_y {
            for col in lo_x..=hi_x {
                let slot = row * dim + col;
                if let Some(cur) = cursor.get_mut(slot) {
                    if let Ok(pos) = usize::try_from(*cur)
                        && let Some(out) = items.get_mut(pos)
                    {
                        *out = idx_u32;
                    }
                    *cur = cur.saturating_add(1);
                }
            }
        }
    }
    Some((offsets, items, inv_step))
}

impl<'a> PartSet<'a> {
    pub(super) fn new(mut parts: Vec<Part<'a>>) -> Self {
        parts.sort_by(|a, b| b.top.total_cmp(&a.top));
        let bounds: Vec<PartBound> = parts
            .iter()
            .map(|part| PartBound {
                area: part.area,
                top: part.top,
            })
            .collect();
        let area = bounds
            .iter()
            .fold(Area::NONE, |acc, bound| acc.joined(&bound.area));
        let built = if parts.len() >= PART_GRID_MIN
            && parts.len() <= PART_GRID_LIMIT
            && area.low.0 <= area.high.0
        {
            let dim = grid_dim(parts.len());
            build_csr(&bounds, area, dim)
                .map(|(offsets, items, inv_step)| (dim, offsets, items, inv_step))
        } else {
            None
        };
        if let Some((dim, offsets, items, inv_step)) = built {
            Self {
                area,
                dim,
                inv_step,
                offsets,
                items,
                bounds,
                parts,
            }
        } else {
            Self {
                area,
                dim: 0,
                inv_step: (0.0, 0.0),
                offsets: Vec::new(),
                items: Vec::new(),
                bounds,
                parts,
            }
        }
    }

    #[inline]
    pub(super) fn is_empty(&self) -> bool {
        self.bounds.is_empty()
    }

    #[inline]
    fn cell_slice(&self, row: usize, col: usize) -> &[u32] {
        let slot = row * self.dim + col;
        match (self.offsets.get(slot), self.offsets.get(slot + 1)) {
            (Some(&s), Some(&e)) => match (usize::try_from(s), usize::try_from(e)) {
                (Ok(s), Ok(e)) => self.items.get(s..e).unwrap_or(&[]),
                _ => &[],
            },
            _ => &[],
        }
    }

    #[inline]
    fn cell_at(&self, at: (f64, f64)) -> &[u32] {
        let col = cell((at.0 - self.area.low.0) * self.inv_step.0, self.dim);
        let row = cell((at.1 - self.area.low.1) * self.inv_step.1, self.dim);
        self.cell_slice(row, col)
    }

    #[inline]
    fn cell_span(&self, box2: &Area) -> (usize, usize, usize, usize) {
        (
            cell((box2.low.0 - self.area.low.0) * self.inv_step.0, self.dim),
            cell((box2.high.0 - self.area.low.0) * self.inv_step.0, self.dim),
            cell((box2.low.1 - self.area.low.1) * self.inv_step.1, self.dim),
            cell((box2.high.1 - self.area.low.1) * self.inv_step.1, self.dim),
        )
    }

    #[inline]
    pub(super) fn any_active(&self, at: (f64, f64), depth: f64) -> bool {
        if self.dim == 0 {
            for b in &self.bounds {
                if b.top <= depth {
                    break;
                }
                if b.area.holds(at) {
                    return true;
                }
            }
            return false;
        }
        for &raw in self.cell_at(at) {
            let Ok(idx) = usize::try_from(raw) else {
                continue;
            };
            let Some(b) = self.bounds.get(idx) else {
                continue;
            };
            if b.top <= depth {
                break;
            }
            if b.area.holds(at) {
                return true;
            }
        }
        false
    }

    #[inline]
    pub(super) fn any_active_box(&self, box2: &Area, min_depth: f64) -> bool {
        if self.dim == 0 {
            for b in &self.bounds {
                if b.top <= min_depth {
                    break;
                }
                if b.area.meets(box2) {
                    return true;
                }
            }
            return false;
        }
        let (lx, hx, ly, hy) = self.cell_span(box2);
        for row in ly..=hy {
            for col in lx..=hx {
                for &raw in self.cell_slice(row, col) {
                    let Ok(idx) = usize::try_from(raw) else {
                        continue;
                    };
                    let Some(b) = self.bounds.get(idx) else {
                        continue;
                    };
                    if b.top <= min_depth {
                        break;
                    }
                    if b.area.meets(box2) {
                        return true;
                    }
                }
            }
        }
        false
    }

    #[inline]
    pub(super) fn visit_depth(
        &self,
        at: (f64, f64),
        depth: f64,
        mut f: impl FnMut(&Part<'a>) -> bool,
    ) {
        if self.dim == 0 {
            for (b, part) in self.bounds.iter().zip(&self.parts) {
                if b.top <= depth {
                    break;
                }
                if b.area.holds(at) && f(part) {
                    return;
                }
            }
            return;
        }
        for &raw in self.cell_at(at) {
            let Ok(idx) = usize::try_from(raw) else {
                continue;
            };
            let Some(b) = self.bounds.get(idx) else {
                continue;
            };
            if b.top <= depth {
                break;
            }
            if b.area.holds(at)
                && let Some(part) = self.parts.get(idx)
                && f(part)
            {
                return;
            }
        }
    }

    #[inline]
    pub(super) fn visit_all(&self, at: (f64, f64), mut f: impl FnMut(&Part<'a>)) {
        if self.dim == 0 {
            for (b, part) in self.bounds.iter().zip(&self.parts) {
                if b.area.holds(at) {
                    f(part);
                }
            }
            return;
        }
        for &raw in self.cell_at(at) {
            let Ok(idx) = usize::try_from(raw) else {
                continue;
            };
            if self.bounds.get(idx).is_some_and(|b| b.area.holds(at))
                && let Some(part) = self.parts.get(idx)
            {
                f(part);
            }
        }
    }

    #[inline]
    pub(super) fn visit_box(
        &self,
        box2: &Area,
        min_depth: f64,
        mut f: impl FnMut(&Part<'a>) -> bool,
    ) {
        if self.dim == 0 {
            for (b, part) in self.bounds.iter().zip(&self.parts) {
                if b.top <= min_depth {
                    break;
                }
                if b.area.meets(box2) && f(part) {
                    return;
                }
            }
            return;
        }
        let (lx, hx, ly, hy) = self.cell_span(box2);
        for row in ly..=hy {
            for col in lx..=hx {
                for &raw in self.cell_slice(row, col) {
                    let Ok(idx) = usize::try_from(raw) else {
                        continue;
                    };
                    let Some(b) = self.bounds.get(idx) else {
                        continue;
                    };
                    if b.top <= min_depth {
                        break;
                    }
                    if b.area.meets(box2)
                        && let Some(part) = self.parts.get(idx)
                        && f(part)
                    {
                        return;
                    }
                }
            }
        }
    }
}

pub(super) fn top_grid(bounds: &[GroupBound], area: Area) -> (Vec<u32>, Vec<u32>, (f64, f64)) {
    let inv_wide = |low: f64, high: f64| 96.0 / (high - low).max(SLACK);
    let inv_step = (
        inv_wide(area.low.0, area.high.0),
        inv_wide(area.low.1, area.high.1),
    );
    let place_xy = |(x, y): (f64, f64)| {
        (
            cell((x - area.low.0) * inv_step.0, CELLS),
            cell((y - area.low.1) * inv_step.1, CELLS),
        )
    };
    let mut order: Vec<usize> = (0..bounds.len()).collect();
    let top = |index: &usize| bounds.get(*index).map_or(f64::MIN, |bound| bound.top);
    order.sort_by(|a, b| top(b).total_cmp(&top(a)));
    let mut counts = vec![0_u32; CELLS * CELLS];
    let mut boxes: Vec<(u32, usize, usize, usize, usize)> = Vec::with_capacity(order.len());
    for index in order {
        let Some(group_area) = bounds.get(index).map(|bound| bound.area) else {
            continue;
        };
        if group_area.low.0 > group_area.high.0 {
            continue;
        }
        let Ok(idx_u32) = u32::try_from(index) else {
            continue;
        };
        let (low, high) = (place_xy(group_area.low), place_xy(group_area.high));
        for row in low.1..=high.1 {
            for column in low.0..=high.0 {
                if let Some(slot) = counts.get_mut(row * CELLS + column) {
                    *slot = slot.saturating_add(1);
                }
            }
        }
        boxes.push((idx_u32, low.0, low.1, high.0, high.1));
    }
    let mut cell_offsets = Vec::with_capacity(CELLS * CELLS + 1);
    let mut total = 0_u32;
    cell_offsets.push(0);
    for &c in &counts {
        total = total.saturating_add(c);
        cell_offsets.push(total);
    }
    let mut cell_items = vec![0_u32; usize::try_from(total).unwrap_or(0)];
    let mut cursor = cell_offsets.clone();
    for (idx_u32, lo_x, lo_y, hi_x, hi_y) in boxes {
        for row in lo_y..=hi_y {
            for column in lo_x..=hi_x {
                let slot = row * CELLS + column;
                if let Some(cur) = cursor.get_mut(slot) {
                    if let Ok(pos) = usize::try_from(*cur)
                        && let Some(out) = cell_items.get_mut(pos)
                    {
                        *out = idx_u32;
                    }
                    *cur = cur.saturating_add(1);
                }
            }
        }
    }
    (cell_offsets, cell_items, inv_step)
}

pub(super) fn single_cut_deep(s0: (f64, f64), c0: (f64, f64)) -> Option<bool> {
    if c0.1 <= s0.0 || c0.0 >= s0.1 {
        return Some(deep(&s0));
    }
    if c0.1 - c0.0 >= 1e-7 {
        let left_hi = s0.1.min(c0.0);
        if left_hi - s0.0.max(0.0) > DEEP {
            return Some(true);
        }
        let right_lo = s0.0.max(c0.1);
        return Some(s0.1 - right_lo.max(0.0) > DEEP);
    }
    None
}

pub(super) fn build_part<'a>(leaf: &'a Leaf, toward: V3, right: V3, up: V3) -> Part<'a> {
    let corners = leaf.bounds.corners();
    let area = corners.iter().fold(Area::NONE, |area, p| {
        let (x, y) = (right.dot(*p), up.dot(*p));
        area.joined(&Area {
            low: (x - SLACK, y - SLACK),
            high: (x + SLACK, y + SLACK),
        })
    });
    let top = corners
        .iter()
        .map(|p| toward.dot(*p))
        .fold(f64::MIN, f64::max)
        + SLACK;
    let way = leaf.back.turn(toward);
    let ortho = leaf
        .trims
        .is_empty()
        .then_some(leaf.hull.analytic)
        .flatten()
        .map(|analytic| crate::shape::OrthoAnalytic::prepare(analytic, way));
    Part {
        leaf,
        way,
        ray_inv: crate::vector::RayInv::new(way),
        rev_inv: crate::vector::RayInv::new(-way),
        ortho,
        area,
        top,
    }
}

pub(super) fn push_part_marks(
    part: &Part<'_>,
    p: V3,
    hits: &mut Vec<f64>,
    spans: &mut Vec<(f64, f64)>,
    marks: &mut Vec<Mark>,
) {
    if let Some(ortho) = part.ortho {
        let (arr, n) = ortho.spans_pair(part.leaf.back.apply(p));
        if n > 0 {
            part.leaf.mark(arr.get(..n).unwrap_or(&[]), marks);
        }
        return;
    }
    part.leaf.spans_into_inv(
        part.leaf.back.apply(p),
        part.way,
        &part.ray_inv,
        hits,
        spans,
    );
    part.leaf.mark(spans, marks);
}

pub(super) fn merge_has_deep(marks: &mut [Mark]) -> bool {
    !marks.is_empty() && has_deep_merged_slice(marks)
}

pub(super) fn first_from_scratch(group: &Group<'_>, at: (f64, f64), from: V3) -> f64 {
    SCRATCH.with(|buf| {
        let mut scratch = buf.borrow_mut();
        let super::Scratch { hits, spans, marks } = &mut *scratch;
        marks.clear();
        group.solids.visit_all(at, |part| {
            if let Some(ortho) = part.ortho {
                let (arr, n) = ortho.spans_pair_rev(part.leaf.back.apply(from));
                if n > 0 {
                    part.leaf.mark(arr.get(..n).unwrap_or(&[]), marks);
                }
            } else {
                part.leaf.spans_into_inv(
                    part.leaf.back.apply(from),
                    -part.way,
                    &part.rev_inv,
                    hits,
                    spans,
                );
                part.leaf.mark(spans, marks);
            }
        });
        if marks.is_empty() {
            return f64::INFINITY;
        }
        group.cuts.visit_all(at, |part| {
            if let Some(ortho) = part.ortho {
                let (arr, n) = ortho.spans_pair_rev(part.leaf.back.apply(from));
                if n > 0 {
                    part.leaf.mark(arr.get(..n).unwrap_or(&[]), marks);
                }
            } else {
                part.leaf.spans_into_inv(
                    part.leaf.back.apply(from),
                    -part.way,
                    &part.rev_inv,
                    hits,
                    spans,
                );
                part.leaf.mark(spans, marks);
            }
        });
        merged_into(marks, spans);
        spans.first().map_or(f64::INFINITY, |span| span.0)
    })
}
