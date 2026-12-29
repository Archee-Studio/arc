mod packet;

use std::cell::{Cell, RefCell};

use crate::solid::body::{Body, Leaf, Mark, merged_into};
use crate::solid::shape::OrthoAnalytic;
use crate::solid::vector::{RayInv, V3};

const SLACK: f64 = 1e-3;
const CELLS: usize = 96;
const WIDE: f64 = 96.0;
const DEEP: f64 = 1e-5;

struct Scratch {
    hits: Vec<f64>,
    spans: Vec<(f64, f64)>,
    marks: Vec<Mark>,
}

thread_local! {
    static SCRATCH: RefCell<Scratch> = const {
        RefCell::new(Scratch {
            hits: Vec::new(),
            spans: Vec::new(),
            marks: Vec::new(),
        })
    };
}

fn deep((a, b): &(f64, f64)) -> bool {
    b - a.max(0.0) > DEEP
}

fn has_deep_merged(marks: &mut [Mark], spans: &mut Vec<(f64, f64)>) -> bool {
    if marks.is_empty() {
        return false;
    }
    merged_into(marks, spans);
    spans.iter().any(deep)
}

#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the value is cut to the cells that exist"
)]
pub(crate) const fn cell(value: f64, count: usize) -> usize {
    let index = value.max(0.0) as usize;
    let last = count.saturating_sub(1);
    if index < last { index } else { last }
}

#[derive(Clone, Copy, Debug)]
struct Area {
    low: (f64, f64),
    high: (f64, f64),
}

impl Area {
    const NONE: Self = Self {
        low: (f64::INFINITY, f64::INFINITY),
        high: (f64::NEG_INFINITY, f64::NEG_INFINITY),
    };

    fn holds(&self, (x, y): (f64, f64)) -> bool {
        self.low.0 <= x && x <= self.high.0 && self.low.1 <= y && y <= self.high.1
    }

    const fn joined(self, other: &Self) -> Self {
        Self {
            low: (self.low.0.min(other.low.0), self.low.1.min(other.low.1)),
            high: (self.high.0.max(other.high.0), self.high.1.max(other.high.1)),
        }
    }
}

#[derive(Debug)]
struct Part<'a> {
    leaf: &'a Leaf,
    way: V3,
    ray_inv: RayInv,
    rev_inv: RayInv,
    ortho: Option<OrthoAnalytic>,
    area: Area,
    top: f64,
}

#[derive(Debug)]
struct Group<'a> {
    path: &'a str,
    solids: Vec<Part<'a>>,
    cuts: Vec<Part<'a>>,
    area: Area,
    top: f64,
}

impl Group<'_> {
    fn blocks_bare(&self, at: (f64, f64), p: V3, depth: f64, scratch: &mut Scratch) -> bool {
        let Scratch { hits, spans, marks } = scratch;
        marks.clear();
        for Part {
            leaf,
            way,
            ray_inv,
            ortho,
            area,
            top,
            ..
        } in &self.solids
        {
            if *top <= depth || !area.holds(at) {
                continue;
            }
            if let Some(ortho) = ortho {
                let (arr, n) = ortho.spans_pair(leaf.back.apply(p));
                let mut hit_any = false;
                for span in arr.iter().take(n) {
                    if deep(span) {
                        return true;
                    }
                    hit_any = true;
                }
                if hit_any {
                    leaf.mark(arr.get(..n).unwrap_or(&[]), marks);
                }
                continue;
            }
            leaf.spans_into_inv(leaf.back.apply(p), *way, ray_inv, hits, spans);
            if spans.iter().any(deep) {
                return true;
            }
            leaf.mark(spans, marks);
        }
        has_deep_merged(marks, spans)
    }

    fn blocks_cut(&self, at: (f64, f64), p: V3, depth: f64, scratch: &mut Scratch) -> bool {
        let Scratch { hits, spans, marks } = scratch;
        marks.clear();
        let mut found_deep = false;
        let mut max_b = f64::NEG_INFINITY;
        for Part {
            leaf,
            way,
            ray_inv,
            ortho,
            area,
            top,
            ..
        } in &self.solids
        {
            if *top <= depth || !area.holds(at) {
                continue;
            }
            if let Some(ortho) = ortho {
                let (arr, n) = ortho.spans_pair(leaf.back.apply(p));
                for span in arr.iter().take(n) {
                    max_b = max_b.max(span.1);
                    if !found_deep && deep(span) {
                        found_deep = true;
                    }
                }
                if n > 0 {
                    leaf.mark(arr.get(..n).unwrap_or(&[]), marks);
                }
                continue;
            }
            leaf.spans_into_inv(leaf.back.apply(p), *way, ray_inv, hits, spans);
            for span in spans.iter() {
                max_b = max_b.max(span.1);
                if !found_deep && deep(span) {
                    found_deep = true;
                }
            }
            leaf.mark(spans, marks);
        }
        if marks.is_empty() || max_b <= DEEP {
            return false;
        }
        let mut has_cut = false;
        for Part {
            leaf,
            way,
            ray_inv,
            ortho,
            area,
            top,
            ..
        } in &self.cuts
        {
            if *top <= depth || !area.holds(at) {
                continue;
            }
            has_cut = true;
            if let Some(ortho) = ortho {
                let (arr, n) = ortho.spans_pair(leaf.back.apply(p));
                if n > 0 {
                    leaf.mark(arr.get(..n).unwrap_or(&[]), marks);
                }
                continue;
            }
            leaf.spans_into_inv(leaf.back.apply(p), *way, ray_inv, hits, spans);
            leaf.mark(spans, marks);
        }
        (!has_cut && found_deep) || has_deep_merged(marks, spans)
    }

    fn blocks(&self, at: (f64, f64), p: V3, depth: f64) -> bool {
        if self.cuts.is_empty()
            && let [part] = self.solids.as_slice()
            && let Some(ortho) = part.ortho
        {
            if part.top <= depth || !part.area.holds(at) {
                return false;
            }
            let (arr, n) = ortho.spans_pair(part.leaf.back.apply(p));
            return arr.iter().take(n).any(deep);
        }
        SCRATCH.with(|buf| {
            let mut scratch = buf.borrow_mut();
            if self.cuts.is_empty() {
                self.blocks_bare(at, p, depth, &mut scratch)
            } else {
                self.blocks_cut(at, p, depth, &mut scratch)
            }
        })
    }

    fn first(&self, at: (f64, f64), from: V3) -> f64 {
        if self.cuts.is_empty()
            && let [part] = self.solids.as_slice()
            && let Some(ortho) = part.ortho
        {
            if !part.area.holds(at) {
                return f64::INFINITY;
            }
            let (arr, n) = ortho.spans_pair_rev(part.leaf.back.apply(from));
            for &(a, b) in arr.iter().take(n) {
                if b - a > 1e-9 {
                    return a;
                }
            }
            return f64::INFINITY;
        }
        SCRATCH.with(|buf| {
            let mut scratch = buf.borrow_mut();
            let Scratch { hits, spans, marks } = &mut *scratch;
            marks.clear();
            for Part {
                leaf,
                way,
                rev_inv,
                ortho,
                area,
                ..
            } in &self.solids
            {
                if !area.holds(at) {
                    continue;
                }
                if let Some(ortho) = ortho {
                    let (arr, n) = ortho.spans_pair_rev(leaf.back.apply(from));
                    if n > 0 {
                        leaf.mark(arr.get(..n).unwrap_or(&[]), marks);
                    }
                    continue;
                }
                leaf.spans_into_inv(leaf.back.apply(from), -*way, rev_inv, hits, spans);
                leaf.mark(spans, marks);
            }
            if marks.is_empty() {
                return f64::INFINITY;
            }
            for Part {
                leaf,
                way,
                rev_inv,
                ortho,
                area,
                ..
            } in &self.cuts
            {
                if !area.holds(at) {
                    continue;
                }
                if let Some(ortho) = ortho {
                    let (arr, n) = ortho.spans_pair_rev(leaf.back.apply(from));
                    if n > 0 {
                        leaf.mark(arr.get(..n).unwrap_or(&[]), marks);
                    }
                    continue;
                }
                leaf.spans_into_inv(leaf.back.apply(from), -*way, rev_inv, hits, spans);
                leaf.mark(spans, marks);
            }
            merged_into(marks, spans);
            spans.first().map_or(f64::INFINITY, |span| span.0)
        })
    }
}

#[derive(Debug, Default)]
pub struct Last(Cell<usize>);

#[derive(Debug)]
pub struct Shade<'a> {
    groups: Vec<Group<'a>>,
    toward: V3,
    right: V3,
    up: V3,
    area: Area,
    inv_step: (f64, f64),
    cell_offsets: Vec<u32>,
    cell_items: Vec<u32>,
}

impl<'a> Shade<'a> {
    #[must_use]
    pub fn new(bodies: &'a [Body], toward: V3) -> Self {
        let right = toward.normal();
        let up = toward.cross(right);
        let part = |leaf: &'a Leaf| {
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
                .map(|analytic| OrthoAnalytic::prepare(analytic, way));
            Part {
                leaf,
                way,
                ray_inv: RayInv::new(way),
                rev_inv: RayInv::new(-way),
                ortho,
                area,
                top,
            }
        };
        let groups: Vec<Group<'a>> = bodies
            .iter()
            .map(|body| {
                let mut solids = Vec::new();
                let mut cuts = Vec::new();
                for leaf in &body.leaves {
                    let built = part(leaf);
                    if leaf.cut {
                        cuts.push(built);
                    } else {
                        solids.push(built);
                    }
                }
                let area = solids
                    .iter()
                    .fold(Area::NONE, |area, part| area.joined(&part.area));
                let top = solids.iter().map(|part| part.top).fold(f64::MIN, f64::max);
                Group {
                    path: &body.path,
                    solids,
                    cuts,
                    area,
                    top,
                }
            })
            .collect();
        let area = groups
            .iter()
            .fold(Area::NONE, |area, group| area.joined(&group.area));
        let inv_wide = |low: f64, high: f64| WIDE / (high - low).max(SLACK);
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
        let mut order: Vec<usize> = (0..groups.len()).collect();
        let top = |index: &usize| groups.get(*index).map_or(f64::MIN, |group| group.top);
        order.sort_by(|a, b| top(b).total_cmp(&top(a)));
        let mut counts = vec![0_u32; CELLS * CELLS];
        let mut boxes: Vec<(u32, usize, usize, usize, usize)> = Vec::with_capacity(order.len());
        for index in order {
            let Some(group_area) = groups.get(index).map(|group| group.area) else {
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
        Self {
            groups,
            toward,
            right,
            up,
            area,
            inv_step,
            cell_offsets,
            cell_items,
        }
    }

    fn place(&self, (x, y): (f64, f64)) -> (usize, usize) {
        (
            cell((x - self.area.low.0) * self.inv_step.0, CELLS),
            cell((y - self.area.low.1) * self.inv_step.1, CELLS),
        )
    }

    fn over(&self, p: V3) -> ((f64, f64), impl Iterator<Item = (usize, &Group<'a>)>) {
        let at = (self.right.dot(p), self.up.dot(p));
        let (column, row) = self.place(at);
        let slot = row * CELLS + column;
        let slice = match (self.cell_offsets.get(slot), self.cell_offsets.get(slot + 1)) {
            (Some(&s), Some(&e)) => match (usize::try_from(s), usize::try_from(e)) {
                (Ok(s), Ok(e)) => self.cell_items.get(s..e).unwrap_or(&[]),
                _ => &[],
            },
            _ => &[],
        };
        let found = slice.iter().filter_map(|&index| {
            let idx = usize::try_from(index).ok()?;
            Some((idx, self.groups.get(idx)?))
        });
        (at, found)
    }

    #[must_use]
    pub fn blocks(&self, p: V3, beside: Option<&str>, last: &Last) -> bool {
        let depth = self.toward.dot(p);
        let (at, over) = self.over(p);
        let blocks = |group: &Group<'a>| {
            beside != Some(group.path)
                && group.top > depth
                && group.area.holds(at)
                && group.blocks(at, p, depth)
        };
        let known = last.0.get();
        if self.groups.get(known).is_some_and(blocks) {
            return true;
        }
        let mut over = over.take_while(|(_, group)| group.top > depth);
        let found = over.find(|(index, group)| *index != known && blocks(group));
        if let Some((index, _)) = found {
            last.0.set(index);
        }
        found.is_some()
    }

    #[must_use]
    pub fn front(&self, body: usize, from: V3) -> bool {
        let (at, over) = self.over(from);
        let Some(own) = self.groups.get(body).map(|group| group.first(at, from)) else {
            return false;
        };
        let depth = self.toward.dot(from);
        let mut over = over.take_while(|(_, group)| depth - group.top <= own + 1.0);
        own.is_finite()
            && over.all(|(index, group)| {
                index == body || !group.area.holds(at) || group.first(at, from) > own - 1e-4
            })
    }
}

#[cfg(kani)]
mod proofs {
    #[kani::proof]
    fn monotonic_front_early_exit_never_skips_failing_group() {
        let tops: [f64; 4] = kani::any();
        let depth: f64 = kani::any();
        let own: f64 = kani::any();
        kani::assume(depth.is_finite() && own.is_finite());
        for t in tops {
            kani::assume(t.is_finite());
        }
        kani::assume(tops[0] >= tops[1] && tops[1] >= tops[2] && tops[2] >= tops[3]);
        let mut stopped = false;
        for t in tops {
            if depth - t > own + 1.0 {
                stopped = true;
            } else if stopped {
                assert!(false);
            }
        }
    }
}
