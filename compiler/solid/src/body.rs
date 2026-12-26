mod probe;

use std::cell::RefCell;
use std::sync::Arc;

use arc_syntax::store::plain;
use serde::{Deserialize, Serialize};

pub use probe::{leaves_disjoint, overlap, touch};

use crate::curve::Curve;
use crate::kind::{FeatureKind, TaggedCurve, compact_kinds};
use crate::shape::{Hull, Shape};
use crate::vector::{Box3, Pose, RayInv, V3};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(from = "Kept")]
pub struct Leaf {
    pub path: String,
    pub cut: bool,
    pub shape: Shape,
    pub pose: Pose,
    #[serde(skip_serializing_if = "plain")]
    pub fill: bool,
    #[serde(skip_serializing_if = "plain")]
    pub back: Pose,
    pub bounds: Box3,
    #[serde(default, skip_serializing_if = "FeatureKind::is_plain")]
    pub kind: FeatureKind,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub edge_kinds: Vec<FeatureKind>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub trims: Vec<Self>,
    #[serde(skip)]
    pub(crate) hull: Arc<Hull>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Trim {
    pub shape: Shape,
    pub pose: Pose,
    #[serde(default, skip_serializing_if = "FeatureKind::is_plain")]
    pub kind: FeatureKind,
}

#[derive(Deserialize)]
struct Kept {
    path: String,
    cut: bool,
    shape: Shape,
    pose: Pose,
    #[serde(default)]
    fill: bool,
    back: Option<Pose>,
    bounds: Box3,
    #[serde(default)]
    kind: FeatureKind,
    #[serde(default)]
    edge_kinds: Vec<FeatureKind>,
    #[serde(default)]
    trims: Vec<Leaf>,
}

impl From<Kept> for Leaf {
    fn from(kept: Kept) -> Self {
        Self {
            hull: Hull::cached(&kept.shape),
            back: kept.back.unwrap_or_else(|| kept.pose.inverse()),
            path: kept.path,
            cut: kept.cut,
            fill: kept.fill,
            bounds: kept.bounds,
            kind: kept.kind,
            edge_kinds: compact_kinds(kept.edge_kinds),
            trims: kept.trims,
            shape: kept.shape,
            pose: kept.pose,
        }
    }
}

impl Leaf {
    #[must_use]
    pub fn new(path: impl Into<String>, shape: Shape, pose: Pose) -> Self {
        let hull = Hull::cached(&shape);
        Self {
            path: path.into(),
            cut: false,
            fill: false,
            bounds: hull.bounds.moved(&pose),
            kind: FeatureKind::Plain,
            edge_kinds: Vec::new(),
            trims: Vec::new(),
            hull,
            back: pose.inverse(),
            shape,
            pose,
        }
    }

    #[must_use]
    pub const fn with_kind(mut self, kind: FeatureKind) -> Self {
        self.kind = kind;
        self
    }

    #[must_use]
    pub fn with_edge_kinds(mut self, edge_kinds: Vec<FeatureKind>) -> Self {
        self.edge_kinds = compact_kinds(edge_kinds);
        self
    }

    #[must_use]
    pub fn edge_kind(&self, index: usize) -> FeatureKind {
        self.edge_kinds
            .get(index)
            .copied()
            .filter(|kind| !kind.is_plain())
            .unwrap_or(self.kind)
    }

    #[must_use]
    pub fn hole(self) -> Self {
        Self { cut: true, ..self }
    }

    #[must_use]
    pub fn solid(self) -> Self {
        Self { cut: false, ..self }
    }

    #[must_use]
    pub fn filling(self) -> Self {
        Self { fill: true, ..self }
    }

    #[must_use]
    pub fn trimmed(mut self, trims: &[Trim]) -> Self {
        let own = trims.iter().map(|trim| {
            Self::new(self.path.clone(), trim.shape.clone(), trim.pose).with_kind(trim.kind)
        });
        self.trims.extend(own);
        self
    }

    #[must_use]
    pub fn like(self, other: &Self) -> Self {
        Self {
            cut: other.cut,
            fill: other.fill,
            kind: other.kind,
            edge_kinds: other.edge_kinds.clone(),
            trims: other.trims.clone(),
            ..self
        }
    }

    pub fn shells(&self) -> impl Iterator<Item = Self> + '_ {
        self.trims.iter().map(|trim| {
            let pose = self.pose.then(&trim.pose);
            Self {
                back: pose.inverse(),
                bounds: trim.hull.bounds.moved(&pose),
                pose,
                cut: !self.cut,
                ..trim.clone()
            }
        })
    }

    #[must_use]
    pub fn contains(&self, p: V3) -> bool {
        if !self.bounds.holds(p, 1e-9) {
            return false;
        }
        let p = self.back.apply(p);
        self.hull.contains(p) && !self.trims.iter().any(|trim| trim.contains(p))
    }

    #[must_use]
    pub fn contains_batch4(&self, pts: [V3; 4]) -> [bool; 4] {
        probe::leaf_contains_batch4(self, pts)
    }

    fn spans(&self, from: V3, way: V3) -> Vec<(f64, f64)> {
        let (from, way) = (self.back.apply(from), self.back.turn(way));
        let (mut hits, mut out) = (Vec::new(), Vec::new());
        self.spans_into(from, way, &mut hits, &mut out);
        out
    }

    pub(crate) fn spans_into(
        &self,
        from: V3,
        way: V3,
        hits: &mut Vec<f64>,
        out: &mut Vec<(f64, f64)>,
    ) {
        self.spans_into_inv(from, way, &RayInv::new(way), hits, out);
    }

    pub(crate) fn spans_into_inv(
        &self,
        from: V3,
        way: V3,
        inv: &RayInv,
        hits: &mut Vec<f64>,
        out: &mut Vec<(f64, f64)>,
    ) {
        self.hull.spans_into_inv(from, way, inv, hits, out);
        if self.trims.is_empty() || out.is_empty() {
            return;
        }
        let mut marks: Vec<Mark> = Vec::new();
        for (a, b) in out.iter() {
            marks.extend([(*a, 1, 0), (*b, -1, 0)]);
        }
        for (a, b) in self.trims.iter().flat_map(|trim| trim.spans(from, way)) {
            marks.extend([(a, 0, 1), (b, 0, -1)]);
        }
        merged_into(&mut marks, out);
    }

    pub(crate) fn mark(&self, spans: &[(f64, f64)], marks: &mut Vec<Mark>) {
        let (add, cut) = if self.cut { (0, 1) } else { (1, 0) };
        for (a, b) in spans {
            marks.push((*a, add, cut));
            marks.push((*b, -add, -cut));
        }
    }

    #[must_use]
    pub fn edges(&self) -> Vec<Curve> {
        self.tagged_edges()
            .into_iter()
            .map(|item| item.curve)
            .collect()
    }

    #[must_use]
    pub fn tagged_edges(&self) -> Vec<TaggedCurve> {
        let edges = self.shape.edges_with_kinds(self.kind, &self.edge_kinds);
        edges.iter().map(|item| item.moved(&self.pose)).collect()
    }

    #[must_use]
    pub fn profile(&self, way: V3) -> Vec<Curve> {
        self.tagged_profile(way)
            .into_iter()
            .map(|item| item.curve)
            .collect()
    }

    #[must_use]
    pub fn tagged_profile(&self, way: V3) -> Vec<TaggedCurve> {
        let found = self
            .shape
            .profile_with_kinds(self.back.turn(way), self.kind, &self.edge_kinds);
        found.iter().map(|item| item.moved(&self.pose)).collect()
    }

    #[must_use]
    pub fn silhouettes(&self, way: V3) -> Vec<Curve> {
        self.tagged_silhouettes(way)
            .into_iter()
            .map(|item| item.curve)
            .collect()
    }

    #[must_use]
    pub fn tagged_silhouettes(&self, way: V3) -> Vec<TaggedCurve> {
        let found =
            self.shape
                .silhouettes_with_kinds(self.back.turn(way), self.kind, &self.edge_kinds);
        found.iter().map(|item| item.moved(&self.pose)).collect()
    }
}

pub(crate) type Mark = (f64, i32, i32);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Body {
    pub path: String,
    pub leaves: Vec<Leaf>,
}

const SLACK: f64 = 1e-6;
const NEAR_INLINE: usize = 8;

struct SpanScratch {
    hits: Vec<f64>,
    spans: Vec<(f64, f64)>,
    marks: Vec<Mark>,
}

thread_local! {
    static SPAN_SCRATCH: RefCell<SpanScratch> = const {
        RefCell::new(SpanScratch {
            hits: Vec::new(),
            spans: Vec::new(),
            marks: Vec::new(),
        })
    };
}

fn leaf_mark_into(
    leaf: &Leaf,
    from: V3,
    way: V3,
    hits: &mut Vec<f64>,
    spans: &mut Vec<(f64, f64)>,
    marks: &mut Vec<Mark>,
) {
    if leaf.trims.is_empty()
        && let Some(analytic) = leaf.hull.analytic
    {
        let (arr, n) = analytic.spans_pair(leaf.back.apply(from), leaf.back.turn(way));
        if n > 0 {
            leaf.mark(arr.get(..n).unwrap_or(&[]), marks);
        }
        return;
    }
    leaf.spans_into(leaf.back.apply(from), leaf.back.turn(way), hits, spans);
    leaf.mark(spans, marks);
}

impl Body {
    #[must_use]
    pub fn contains(&self, p: V3) -> bool {
        if !self.leaves.iter().any(|leaf| !leaf.cut && leaf.contains(p)) {
            return false;
        }
        !self.leaves.iter().any(|leaf| leaf.cut && leaf.contains(p))
    }

    #[must_use]
    pub fn shifted(&self, by: V3) -> Self {
        let mut moved = self.clone();
        let step = Pose::shift(by);
        for leaf in &mut moved.leaves {
            leaf.pose = step.then(&leaf.pose);
            leaf.back = leaf.pose.inverse();
            leaf.bounds = leaf.bounds.moved(&step);
        }
        moved
    }

    #[must_use]
    pub fn near(&self, p: V3, gap: f64) -> Near<'_> {
        let mut near = Near {
            solids: [None; NEAR_INLINE],
            n_solids: 0,
            cuts: [None; NEAR_INLINE],
            n_cuts: 0,
            spill_solids: Vec::new(),
            spill_cuts: Vec::new(),
        };
        let reach = gap + SLACK;
        for leaf in &self.leaves {
            if !leaf.bounds.holds(p, reach) {
                continue;
            }
            if leaf.cut {
                if let Some(slot) = near.cuts.get_mut(near.n_cuts) {
                    *slot = Some(leaf);
                    near.n_cuts += 1;
                } else {
                    near.spill_cuts.push(leaf);
                }
            } else if let Some(slot) = near.solids.get_mut(near.n_solids) {
                *slot = Some(leaf);
                near.n_solids += 1;
            } else {
                near.spill_solids.push(leaf);
            }
        }
        near
    }

    #[must_use]
    pub fn near_box(&self, area: Box3) -> Near<'_> {
        let mut near = Near {
            solids: [None; NEAR_INLINE],
            n_solids: 0,
            cuts: [None; NEAR_INLINE],
            n_cuts: 0,
            spill_solids: Vec::new(),
            spill_cuts: Vec::new(),
        };
        for leaf in &self.leaves {
            if !leaf.bounds.meets(&area, SLACK) {
                continue;
            }
            if leaf.cut {
                if let Some(slot) = near.cuts.get_mut(near.n_cuts) {
                    *slot = Some(leaf);
                    near.n_cuts += 1;
                } else {
                    near.spill_cuts.push(leaf);
                }
            } else if let Some(slot) = near.solids.get_mut(near.n_solids) {
                *slot = Some(leaf);
                near.n_solids += 1;
            } else {
                near.spill_solids.push(leaf);
            }
        }
        near
    }

    #[must_use]
    pub fn bounds(&self) -> Option<Box3> {
        let solid = self.leaves.iter().filter(|leaf| !leaf.cut);
        Box3::around(solid.flat_map(|leaf| [leaf.bounds.low, leaf.bounds.high]))
    }

    pub fn spans_into(&self, from: V3, way: V3, out: &mut Vec<(f64, f64)>) {
        out.clear();
        let ray = RayInv::new(way);
        if let [only] = self.leaves.as_slice()
            && !only.cut
            && only.trims.is_empty()
            && let Some(analytic) = only.hull.analytic
        {
            if only.bounds.hit_span(from, &ray).is_some() {
                let (arr, n) = analytic.spans_pair(only.back.apply(from), only.back.turn(way));
                for &(a, b) in arr.iter().take(n) {
                    if b - a > 1e-9 {
                        out.push((a, b));
                    }
                }
            }
            return;
        }
        SPAN_SCRATCH.with(|buf| {
            let mut scratch = buf.borrow_mut();
            let SpanScratch { hits, spans, marks } = &mut *scratch;
            marks.clear();
            for leaf in self.leaves.iter().filter(|leaf| !leaf.cut) {
                if leaf.bounds.hit_span(from, &ray).is_some() {
                    leaf_mark_into(leaf, from, way, hits, spans, marks);
                }
            }
            if marks.is_empty() {
                return;
            }
            for leaf in self.leaves.iter().filter(|leaf| leaf.cut) {
                if leaf.bounds.hit_span(from, &ray).is_some() {
                    leaf_mark_into(leaf, from, way, hits, spans, marks);
                }
            }
            merged_into(marks, out);
        });
    }

    #[must_use]
    pub fn spans(&self, from: V3, way: V3) -> Vec<(f64, f64)> {
        let mut out = Vec::new();
        self.spans_into(from, way, &mut out);
        out
    }

    #[must_use]
    pub fn blocks(&self, from: V3, way: V3) -> bool {
        let ray = RayInv::new(way);
        if !self
            .leaves
            .iter()
            .any(|leaf| !leaf.cut && leaf.bounds.hit_span(from, &ray).is_some())
        {
            return false;
        }
        if let [only] = self.leaves.as_slice()
            && !only.cut
            && only.trims.is_empty()
            && let Some(analytic) = only.hull.analytic
        {
            let (arr, n) = analytic.spans_pair(only.back.apply(from), only.back.turn(way));
            return arr.iter().take(n).any(|&(a, b)| b - a.max(0.0) > 1e-5);
        }
        SPAN_SCRATCH.with(|buf| {
            let mut scratch = buf.borrow_mut();
            let SpanScratch { hits, spans, marks } = &mut *scratch;
            marks.clear();
            for leaf in self.leaves.iter().filter(|leaf| !leaf.cut) {
                if leaf.bounds.hit_span(from, &ray).is_some() {
                    leaf_mark_into(leaf, from, way, hits, spans, marks);
                }
            }
            if marks.is_empty() {
                return false;
            }
            for leaf in self.leaves.iter().filter(|leaf| leaf.cut) {
                if leaf.bounds.hit_span(from, &ray).is_some() {
                    leaf_mark_into(leaf, from, way, hits, spans, marks);
                }
            }
            has_deep_merged_slice(marks)
        })
    }
}

#[derive(Debug)]
pub struct Near<'a> {
    solids: [Option<&'a Leaf>; NEAR_INLINE],
    n_solids: usize,
    cuts: [Option<&'a Leaf>; NEAR_INLINE],
    n_cuts: usize,
    spill_solids: Vec<&'a Leaf>,
    spill_cuts: Vec<&'a Leaf>,
}

impl Near<'_> {
    #[must_use]
    pub fn contains(&self, p: V3) -> bool {
        let in_solid = self
            .solids
            .get(..self.n_solids)
            .into_iter()
            .flatten()
            .flatten()
            .any(|leaf| leaf.contains(p))
            || self.spill_solids.iter().any(|leaf| leaf.contains(p));
        if !in_solid {
            return false;
        }
        let in_cut = self
            .cuts
            .get(..self.n_cuts)
            .into_iter()
            .flatten()
            .flatten()
            .any(|leaf| leaf.contains(p))
            || self.spill_cuts.iter().any(|leaf| leaf.contains(p));
        !in_cut
    }

    #[must_use]
    pub fn contains_batch4(&self, pts: [V3; 4]) -> [bool; 4] {
        let mut hit = [false; 4];
        let solids = self
            .solids
            .get(..self.n_solids)
            .into_iter()
            .flatten()
            .flatten()
            .copied()
            .chain(self.spill_solids.iter().copied());
        for leaf in solids {
            let mask = leaf.contains_batch4(pts);
            hit[0] |= mask[0];
            hit[1] |= mask[1];
            hit[2] |= mask[2];
            hit[3] |= mask[3];
            if hit[0] && hit[1] && hit[2] && hit[3] {
                break;
            }
        }
        if !(hit[0] || hit[1] || hit[2] || hit[3]) {
            return [false; 4];
        }
        let cuts = self
            .cuts
            .get(..self.n_cuts)
            .into_iter()
            .flatten()
            .flatten()
            .copied()
            .chain(self.spill_cuts.iter().copied());
        for leaf in cuts {
            let mask = leaf.contains_batch4(pts);
            hit[0] &= !mask[0];
            hit[1] &= !mask[1];
            hit[2] &= !mask[2];
            hit[3] &= !mask[3];
            if !(hit[0] || hit[1] || hit[2] || hit[3]) {
                break;
            }
        }
        hit
    }
}

fn sort_marks(marks: &mut [Mark]) {
    match marks {
        [] => {}
        [a, b] => {
            if a.0.total_cmp(&b.0).is_gt() {
                std::mem::swap(a, b);
            }
        }
        [m0, m1, m2, m3] => {
            if m0.0.total_cmp(&m1.0).is_gt() {
                std::mem::swap(m0, m1);
            }
            if m2.0.total_cmp(&m3.0).is_gt() {
                std::mem::swap(m2, m3);
            }
            if m0.0.total_cmp(&m2.0).is_gt() {
                std::mem::swap(m0, m2);
            }
            if m1.0.total_cmp(&m3.0).is_gt() {
                std::mem::swap(m1, m3);
            }
            if m1.0.total_cmp(&m2.0).is_gt() {
                std::mem::swap(m1, m2);
            }
        }
        other => other.sort_unstable_by(|a, b| a.0.total_cmp(&b.0)),
    }
}

pub(crate) fn has_deep_merged_slice(marks: &mut [Mark]) -> bool {
    if let [a, b] = &mut *marks {
        if a.0.total_cmp(&b.0).is_gt() {
            std::mem::swap(a, b);
        }
        return a.1 > 0 && a.2 == 0 && b.0 - a.0 > 1e-9 && b.0 - a.0.max(0.0) > 1e-5;
    }
    if marks.is_empty() {
        return false;
    }
    sort_marks(marks);
    let (mut add, mut cut) = (0, 0);
    let mut start = 0.0;
    let mut run_lo = 0.0_f64;
    let mut run_hi = 0.0_f64;
    let mut has_run = false;
    for &(t, da, dc) in marks.iter() {
        if add > 0 && cut == 0 && t - start > 1e-9 {
            if has_run && start - run_hi < 1e-7 {
                run_hi = t;
            } else {
                if has_run && run_hi - run_lo.max(0.0) > 1e-5 {
                    return true;
                }
                run_lo = start;
                run_hi = t;
                has_run = true;
            }
        }
        add += da;
        cut += dc;
        start = t;
    }
    has_run && run_hi - run_lo.max(0.0) > 1e-5
}

pub(crate) fn merged_into(marks: &mut [Mark], out: &mut Vec<(f64, f64)>) {
    out.clear();
    if let [a, b] = &mut *marks {
        if a.0.total_cmp(&b.0).is_gt() {
            std::mem::swap(a, b);
        }
        if a.1 > 0 && a.2 == 0 && b.0 - a.0 > 1e-9 {
            out.push((a.0, b.0));
        }
        return;
    }
    if marks.is_empty() {
        return;
    }
    sort_marks(marks);
    let (mut add, mut cut) = (0, 0);
    let mut start = 0.0;
    for &(t, da, dc) in marks.iter() {
        if add > 0 && cut == 0 && t - start > 1e-9 {
            match out.last_mut() {
                Some(last) if start - last.1 < 1e-7 => last.1 = t,
                _ => out.push((start, t)),
            }
        }
        add += da;
        cut += dc;
        start = t;
    }
}

#[cfg(test)]
#[path = "body.test.rs"]
mod tests;
