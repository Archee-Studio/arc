use super::weigh::COINCIDENT_OVERLAP;
use crate::clash::Plate;
use crate::clash::map::BoxGrid;
use crate::flat::{Box2, P2, Path2, bows};
use crate::section::Loop;

#[derive(Clone, Copy, Debug)]
struct HatchEdge {
    min_x: f64,
    max_x: f64,
    min_y: f64,
    max_y: f64,
    ax: f64,
    ay: f64,
    dx: f64,
    dy: f64,
}

#[derive(Clone, Debug)]
pub(in crate::sheet) struct HatchRegion {
    pub(super) bounds: Box2,
    loops: Vec<Vec<P2>>,
    edges: Vec<HatchEdge>,
}

fn sample_loop(points: &Loop) -> Vec<P2> {
    if points.is_empty() {
        return Vec::new();
    }
    if points.iter().all(|(_, b)| b.abs() < 1e-9) {
        return points.iter().map(|(p, _)| *p).collect();
    }
    let mut ring = points.clone();
    if let Some(first) = points.first().copied() {
        ring.push(first);
    }
    let mut out = Vec::new();
    for bow in bows(&ring) {
        let count: u32 = match bow {
            Path2::Line(..) => 1,
            _ => 12,
        };
        out.extend((0..count).map(|i| bow.at(f64::from(i) / f64::from(count))));
    }
    out
}

fn seg_param_edge(a: P2, r: P2, e: &HatchEdge) -> Option<(f64, bool)> {
    let denom = r.x.mul_add(e.dy, -(r.y * e.dx));
    if denom.abs() < 1e-12 {
        return None;
    }
    let (dx, dy) = (e.ax - a.x, e.ay - a.y);
    let t = dx.mul_add(e.dy, -(dy * e.dx)) / denom;
    let u = dx.mul_add(r.y, -(dy * r.x)) / denom;
    (t > 1e-9 && t < 1.0 - 1e-9 && (-1e-9..=1.0 + 1e-9).contains(&u))
        .then_some((t, u > 1e-6 && u < 1.0 - 1e-6))
}

fn insertion_sort(slice: &mut [f64]) {
    for i in 1..slice.len() {
        let Some(&val) = slice.get(i) else {
            continue;
        };
        let mut j = i;
        while j > 0 {
            let Some(&prev) = slice.get(j - 1) else {
                break;
            };
            if prev <= val {
                break;
            }
            if let Some(dst) = slice.get_mut(j) {
                *dst = prev;
            }
            j -= 1;
        }
        if let Some(dst) = slice.get_mut(j) {
            *dst = val;
        }
    }
}

impl HatchRegion {
    pub(in crate::sheet) fn from_loops(loops: &[Loop]) -> Option<Self> {
        let polys: Vec<Vec<P2>> = loops
            .iter()
            .map(sample_loop)
            .filter(|poly| poly.len() >= 3)
            .collect();
        let bounds = Box2::around(polys.iter().flatten().copied())?;
        let mut edges = Vec::new();
        for poly in &polys {
            for (a, b) in poly.iter().zip(poly.iter().cycle().skip(1)) {
                edges.push(HatchEdge {
                    min_x: a.x.min(b.x),
                    max_x: a.x.max(b.x),
                    min_y: a.y.min(b.y),
                    max_y: a.y.max(b.y),
                    ax: a.x,
                    ay: a.y,
                    dx: b.x - a.x,
                    dy: b.y - a.y,
                });
            }
        }
        Some(Self {
            bounds,
            loops: polys,
            edges,
        })
    }

    pub(super) fn contains(&self, p: P2) -> bool {
        if p.x < self.bounds.low.x
            || p.x > self.bounds.high.x
            || p.y < self.bounds.low.y
            || p.y > self.bounds.high.y
        {
            return false;
        }
        let mut inside = false;
        for e in &self.edges {
            if p.y >= e.min_y && p.y < e.max_y && p.x < e.max_x {
                let by = e.ay + e.dy;
                if (e.ay > p.y) != (by > p.y) && p.x < e.dx.mul_add((p.y - e.ay) / e.dy, e.ax) {
                    inside = !inside;
                }
            }
        }
        inside
    }

    pub(super) fn crossed_len(&self, a: P2, b: P2) -> f64 {
        let seg_box = Box2::spanned(a, b);
        if seg_box.high.x < self.bounds.low.x
            || seg_box.low.x > self.bounds.high.x
            || seg_box.high.y < self.bounds.low.y
            || seg_box.low.y > self.bounds.high.y
        {
            return 0.0;
        }
        if self.contains(a) {
            return 0.0;
        }
        let len = a.to(b);
        if len < 1e-9 {
            return 0.0;
        }
        let r = P2::new(b.x - a.x, b.y - a.y);
        let mut stack = [0.0_f64; 32];
        if let Some(slot) = stack.get_mut(1) {
            *slot = 1.0;
        }
        let mut stack_len = 2_usize;
        let mut overflow: Vec<f64> = Vec::new();
        let mut clean = true;
        for e in &self.edges {
            if e.max_x < seg_box.low.x
                || e.min_x > seg_box.high.x
                || e.max_y < seg_box.low.y
                || e.min_y > seg_box.high.y
            {
                continue;
            }
            if let Some((t, inner)) = seg_param_edge(a, r, e) {
                clean &= inner;
                if !overflow.is_empty() {
                    overflow.push(t);
                } else if let Some(slot) = stack.get_mut(stack_len) {
                    *slot = t;
                    stack_len += 1;
                } else {
                    overflow.reserve(64);
                    overflow.extend_from_slice(&stack);
                    overflow.push(t);
                }
            }
        }
        let ts: &mut [f64] = if overflow.is_empty() {
            let slice = stack.get_mut(..stack_len).unwrap_or(&mut []);
            insertion_sort(slice);
            slice
        } else {
            overflow.sort_by(f64::total_cmp);
            overflow.as_mut_slice()
        };
        if ts.len() <= 2 {
            return 0.0;
        }
        if clean {
            for pair in ts.windows(2) {
                let [t0, t1] = *pair else { continue };
                if t1 - t0 <= 1e-6 {
                    clean = false;
                    break;
                }
            }
        }
        let mut hit = 0.0;
        if clean {
            let mut inside = false;
            for pair in ts.windows(2) {
                let [t0, t1] = *pair else { continue };
                if inside {
                    hit += (t1 - t0) * len;
                }
                inside = !inside;
            }
            return hit;
        }
        for pair in ts.windows(2) {
            let [t0, t1] = *pair else { continue };
            if t1 - t0 <= 1e-6 {
                continue;
            }
            if self.contains(a.mix(b, f64::midpoint(t0, t1))) {
                hit += (t1 - t0) * len;
            }
        }
        hit
    }

    pub(in crate::sheet) fn bits(&self) -> Vec<Vec<[u64; 2]>> {
        self.loops
            .iter()
            .map(|poly| {
                poly.iter()
                    .map(|p| [p.x.to_bits(), p.y.to_bits()])
                    .collect()
            })
            .collect()
    }
}

pub(super) struct Index<'a> {
    rules: &'a [(P2, P2)],
    dims: &'a [(P2, P2)],
    outlines: Vec<(P2, P2)>,
    texts: &'a [Plate],
    hatches: &'a [HatchRegion],
    rule_grid: BoxGrid,
    dim_grid: BoxGrid,
    outline_grid: BoxGrid,
    text_grid: BoxGrid,
    hatch_grid: BoxGrid,
}

impl<'a> Index<'a> {
    pub(super) fn new(rules: &'a [(P2, P2)], outlines: &[(P2, P2)], texts: &'a [Plate]) -> Self {
        let rule_boxes = rules
            .iter()
            .copied()
            .map(|(a, b)| Box2::segment(a, b))
            .collect();
        let long_outlines: Vec<(P2, P2)> = outlines
            .iter()
            .copied()
            .filter(|&(a, b)| a.to(b) >= COINCIDENT_OVERLAP)
            .collect();
        let outline_boxes = long_outlines
            .iter()
            .copied()
            .map(|(a, b)| Box2::segment(a, b))
            .collect();
        let text_boxes = texts.iter().map(Plate::bounds).collect();
        Self {
            rules,
            dims: &[],
            outlines: long_outlines,
            texts,
            hatches: &[],
            rule_grid: BoxGrid::fine(rule_boxes),
            dim_grid: BoxGrid::build(Vec::new()),
            outline_grid: BoxGrid::fine(outline_boxes),
            text_grid: BoxGrid::build(text_boxes),
            hatch_grid: BoxGrid::build(Vec::new()),
        }
    }

    pub(super) fn with_dims(mut self, dims: &'a [(P2, P2)]) -> Self {
        let boxes = dims
            .iter()
            .copied()
            .map(|(a, b)| Box2::segment(a, b))
            .collect();
        self.dims = dims;
        self.dim_grid = BoxGrid::build(boxes);
        self
    }

    pub(super) fn with_hatches(mut self, hatches: &'a [HatchRegion]) -> Self {
        let boxes = hatches.iter().map(|h| h.bounds).collect();
        self.hatches = hatches;
        self.hatch_grid = BoxGrid::build(boxes);
        self
    }

    pub(super) fn rules_in(&self, area: Box2, mut visit: impl FnMut((P2, P2)) -> bool) -> bool {
        self.rule_grid
            .query(area, |idx| self.rules.get(idx).is_some_and(|&r| visit(r)))
    }

    pub(super) fn dims_in(&self, area: Box2, mut visit: impl FnMut((P2, P2)) -> bool) -> bool {
        self.dim_grid
            .query(area, |idx| self.dims.get(idx).is_some_and(|&r| visit(r)))
    }

    pub(super) fn outlines_in(&self, area: Box2, mut visit: impl FnMut((P2, P2)) -> bool) -> bool {
        self.outline_grid.query(area, |idx| {
            self.outlines.get(idx).is_some_and(|&r| visit(r))
        })
    }

    pub(super) fn texts_in(&self, area: Box2, mut visit: impl FnMut(&Plate) -> bool) -> bool {
        self.text_grid
            .query(area, |idx| self.texts.get(idx).is_some_and(&mut visit))
    }

    pub(super) fn rules_in_seg(
        &self,
        a: P2,
        b: P2,
        pad: f64,
        mut visit: impl FnMut((P2, P2)) -> bool,
    ) -> bool {
        self.rule_grid.query_seg(a, b, pad, |idx| {
            self.rules.get(idx).is_some_and(|&r| visit(r))
        })
    }

    pub(super) fn dims_in_seg(
        &self,
        a: P2,
        b: P2,
        pad: f64,
        mut visit: impl FnMut((P2, P2)) -> bool,
    ) -> bool {
        self.dim_grid.query_seg(a, b, pad, |idx| {
            self.dims.get(idx).is_some_and(|&r| visit(r))
        })
    }

    pub(super) fn outlines_in_seg(
        &self,
        a: P2,
        b: P2,
        pad: f64,
        mut visit: impl FnMut((P2, P2)) -> bool,
    ) -> bool {
        self.outline_grid.query_seg(a, b, pad, |idx| {
            self.outlines.get(idx).is_some_and(|&r| visit(r))
        })
    }

    pub(super) fn texts_in_seg(
        &self,
        a: P2,
        b: P2,
        pad: f64,
        mut visit: impl FnMut(&Plate) -> bool,
    ) -> bool {
        self.text_grid
            .query_seg(a, b, pad, |idx| self.texts.get(idx).is_some_and(&mut visit))
    }

    pub(super) fn hatches_in_seg(
        &self,
        a: P2,
        b: P2,
        pad: f64,
        mut visit: impl FnMut(&HatchRegion) -> bool,
    ) -> bool {
        self.hatch_grid.query_seg(a, b, pad, |idx| {
            self.hatches.get(idx).is_some_and(&mut visit)
        })
    }
}

#[cfg(test)]
#[path = "index.test.rs"]
mod tests;
