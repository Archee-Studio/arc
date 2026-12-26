mod grid;
mod packet;

use std::cell::{Cell, RefCell};

use crate::body::{Body, Leaf, Mark};
use crate::shape::OrthoAnalytic;
use crate::vector::{RayInv, V3};
use grid::{
    Area, DEEP, GroupBound, PartSet, build_part, deep, first_from_scratch, merge_has_deep,
    push_part_marks, single_cut_deep, top_grid,
};

const SLACK: f64 = 1e-3;
const CELLS: usize = 96;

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
    solids: PartSet<'a>,
    cuts: PartSet<'a>,
}

impl Group<'_> {
    fn probe_part_spans(
        part: &Part<'_>,
        p: V3,
        hits: &mut Vec<f64>,
        spans: &mut Vec<(f64, f64)>,
    ) -> (usize, (f64, f64), f64, bool) {
        if let Some(ortho) = part.ortho {
            let (arr, n) = ortho.spans_pair(part.leaf.back.apply(p));
            let mut count = 0_usize;
            let mut first = (0.0, 0.0);
            let mut max_b = f64::NEG_INFINITY;
            let mut found = false;
            for span in arr.iter().take(n) {
                if count == 0 {
                    first = *span;
                }
                count += 1;
                max_b = max_b.max(span.1);
                if !found && deep(span) {
                    found = true;
                }
            }
            return (count, first, max_b, found);
        }
        part.leaf.spans_into_inv(
            part.leaf.back.apply(p),
            part.way,
            &part.ray_inv,
            hits,
            spans,
        );
        let mut count = 0_usize;
        let mut first = (0.0, 0.0);
        let mut max_b = f64::NEG_INFINITY;
        let mut found = false;
        for span in spans.iter() {
            if count == 0 {
                first = *span;
            }
            count += 1;
            max_b = max_b.max(span.1);
            if !found && deep(span) {
                found = true;
            }
        }
        (count, first, max_b, found)
    }

    fn blocks_bare(&self, at: (f64, f64), p: V3, depth: f64, scratch: &mut Scratch) -> bool {
        let Scratch { hits, spans, marks } = scratch;
        let mut hit_deep = false;
        let mut span_count = 0_usize;
        self.solids.visit_depth(at, depth, |part| {
            let (n, _, _, found) = Self::probe_part_spans(part, p, hits, spans);
            if found {
                hit_deep = true;
                return true;
            }
            span_count += n;
            false
        });
        if hit_deep {
            return true;
        }
        if span_count <= 1 {
            return false;
        }
        marks.clear();
        self.solids.visit_depth(at, depth, |part| {
            push_part_marks(part, p, hits, spans, marks);
            false
        });
        merge_has_deep(marks)
    }

    fn blocks_cut(&self, at: (f64, f64), p: V3, depth: f64, scratch: &mut Scratch) -> bool {
        let Scratch { hits, spans, marks } = scratch;
        let mut found_deep = false;
        let mut checked_cuts = false;
        let mut cuts_active = false;
        let mut early_true = false;
        let mut max_b = f64::NEG_INFINITY;
        let mut s_spans = 0_usize;
        let mut s0 = (0.0, 0.0);
        self.solids.visit_depth(at, depth, |part| {
            let (n, first, part_max_b, part_deep) = Self::probe_part_spans(part, p, hits, spans);
            if n == 0 {
                return false;
            }
            if s_spans == 0 {
                s0 = first;
            }
            s_spans += n;
            max_b = max_b.max(part_max_b);
            if part_deep {
                found_deep = true;
                if !checked_cuts {
                    checked_cuts = true;
                    cuts_active = self.cuts.any_active(at, depth);
                }
                if !cuts_active {
                    early_true = true;
                    return true;
                }
            }
            false
        });
        if early_true {
            return true;
        }
        if s_spans == 0 || max_b <= DEEP {
            return false;
        }
        if !checked_cuts {
            cuts_active = self.cuts.any_active(at, depth);
        }
        if !cuts_active {
            return found_deep || (s_spans > 1 && self.blocks_bare(at, p, depth, scratch));
        }
        if s_spans == 1 {
            let mut c_spans = 0_usize;
            let mut c0 = (0.0, 0.0);
            self.cuts.visit_depth(at, depth, |part| {
                let (n, first, _, _) = Self::probe_part_spans(part, p, hits, spans);
                if n == 0 {
                    return false;
                }
                if c_spans == 0 {
                    c0 = first;
                }
                c_spans += n;
                c_spans > 1
            });
            if c_spans == 0 {
                return found_deep;
            }
            if c_spans == 1
                && let Some(result) = single_cut_deep(s0, c0)
            {
                return result;
            }
        }
        marks.clear();
        self.solids.visit_depth(at, depth, |part| {
            push_part_marks(part, p, hits, spans, marks);
            false
        });
        let mut has_cut = false;
        self.cuts.visit_depth(at, depth, |part| {
            has_cut = true;
            push_part_marks(part, p, hits, spans, marks);
            false
        });
        (!has_cut && found_deep) || merge_has_deep(marks)
    }

    fn blocks(&self, at: (f64, f64), p: V3, depth: f64) -> bool {
        if self.cuts.is_empty()
            && let [part] = self.solids.parts.as_slice()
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
            && let [part] = self.solids.parts.as_slice()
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
        first_from_scratch(self, at, from)
    }
}

#[derive(Debug, Default)]
pub struct Last(Cell<usize>);

#[derive(Debug)]
pub struct Shade<'a> {
    bounds: Vec<GroupBound>,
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
        let mut bounds = Vec::with_capacity(bodies.len());
        let mut groups = Vec::with_capacity(bodies.len());
        for body in bodies {
            let mut solids = Vec::new();
            let mut cuts = Vec::new();
            for leaf in &body.leaves {
                let built = build_part(leaf, toward, right, up);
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
            bounds.push(GroupBound { area, top });
            groups.push(Group {
                path: &body.path,
                solids: PartSet::new(solids),
                cuts: PartSet::new(cuts),
            });
        }
        let area = bounds
            .iter()
            .fold(Area::NONE, |area, bound| area.joined(&bound.area));
        let (cell_offsets, cell_items, inv_step) = top_grid(&bounds, area);
        Self {
            bounds,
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

    fn cell_slice(&self, col: usize, row: usize) -> &[u32] {
        let slot = row * CELLS + col;
        match (self.cell_offsets.get(slot), self.cell_offsets.get(slot + 1)) {
            (Some(&s), Some(&e)) => match (usize::try_from(s), usize::try_from(e)) {
                (Ok(s), Ok(e)) => self.cell_items.get(s..e).unwrap_or(&[]),
                _ => &[],
            },
            _ => &[],
        }
    }

    #[must_use]
    pub fn blocks(&self, p: V3, beside: Option<&str>, last: &Last) -> bool {
        let depth = self.toward.dot(p);
        let at = (self.right.dot(p), self.up.dot(p));
        let known = last.0.get();
        if let (Some(bound), Some(group)) = (self.bounds.get(known), self.groups.get(known))
            && beside != Some(group.path)
            && bound.top > depth
            && bound.area.holds(at)
            && group.blocks(at, p, depth)
        {
            return true;
        }
        let (col, row) = self.place(at);
        for &raw_index in self.cell_slice(col, row) {
            let Ok(index) = usize::try_from(raw_index) else {
                continue;
            };
            let Some(bound) = self.bounds.get(index) else {
                continue;
            };
            if bound.top <= depth {
                break;
            }
            if index == known || !bound.area.holds(at) {
                continue;
            }
            if let Some(group) = self.groups.get(index)
                && beside != Some(group.path)
                && group.blocks(at, p, depth)
            {
                last.0.set(index);
                return true;
            }
        }
        false
    }

    #[must_use]
    pub fn front(&self, body: usize, from: V3) -> bool {
        let at = (self.right.dot(from), self.up.dot(from));
        let Some(own) = self.groups.get(body).map(|group| group.first(at, from)) else {
            return false;
        };
        if !own.is_finite() {
            return false;
        }
        let depth = self.toward.dot(from);
        let (col, row) = self.place(at);
        for &raw_index in self.cell_slice(col, row) {
            let Ok(index) = usize::try_from(raw_index) else {
                continue;
            };
            let Some(bound) = self.bounds.get(index) else {
                continue;
            };
            if depth - bound.top > own + 1.0 {
                break;
            }
            if index != body
                && bound.area.holds(at)
                && let Some(group) = self.groups.get(index)
                && group.first(at, from) <= own - 1e-4
            {
                return false;
            }
        }
        true
    }
}

#[cfg(test)]
#[path = "shade.test.rs"]
mod tests;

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
