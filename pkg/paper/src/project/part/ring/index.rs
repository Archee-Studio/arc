pub(crate) use crate::layout::check::clash::Plate;
pub(crate) use crate::layout::check::clash::map::BoxGrid;
pub(crate) use crate::ink::flat::{Box2, P2, Path2, bows};
use crate::project::part::ring::weigh::COINCIDENT_OVERLAP;
pub(crate) use crate::project::view::section::Loop;

#[derive(Clone, Debug)]
pub(crate) struct HatchRegion {
    pub(crate) bounds: Box2,
    loops: Vec<Vec<P2>>,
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

fn point_in_poly(p: P2, poly: &[P2]) -> bool {
    let mut inside = false;
    for (a, b) in poly.iter().zip(poly.iter().cycle().skip(1)) {
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x).mul_add((p.y - a.y) / (b.y - a.y), a.x) {
            inside = !inside;
        }
    }
    inside
}

fn seg_param((a, b): (P2, P2), (c, d): (P2, P2)) -> Option<f64> {
    let (r, s) = (P2::new(b.x - a.x, b.y - a.y), P2::new(d.x - c.x, d.y - c.y));
    let denom = r.x.mul_add(s.y, -(r.y * s.x));
    if denom.abs() < 1e-12 {
        return None;
    }
    let (dx, dy) = (c.x - a.x, c.y - a.y);
    let t = dx.mul_add(s.y, -(dy * s.x)) / denom;
    let u = dx.mul_add(r.y, -(dy * r.x)) / denom;
    (t > 1e-9 && t < 1.0 - 1e-9 && (-1e-9..=1.0 + 1e-9).contains(&u)).then_some(t)
}

impl HatchRegion {
    pub(crate) fn from_loops(loops: &[Loop]) -> Option<Self> {
        let polys: Vec<Vec<P2>> = loops
            .iter()
            .map(sample_loop)
            .filter(|poly| poly.len() >= 3)
            .collect();
        let bounds = Box2::around(polys.iter().flatten().copied())?;
        Some(Self {
            bounds,
            loops: polys,
        })
    }

    pub(crate) fn contains(&self, p: P2) -> bool {
        if p.x < self.bounds.low.x
            || p.x > self.bounds.high.x
            || p.y < self.bounds.low.y
            || p.y > self.bounds.high.y
        {
            return false;
        }
        let mut inside = false;
        for poly in &self.loops {
            if point_in_poly(p, poly) {
                inside = !inside;
            }
        }
        inside
    }

    pub(crate) fn crossed_len(&self, a: P2, b: P2) -> f64 {
        if self.contains(a) {
            return 0.0;
        }
        let len = a.to(b);
        if len < 1e-9 {
            return 0.0;
        }
        let mut ts = vec![0.0_f64, 1.0_f64];
        for poly in &self.loops {
            for (c, d) in poly.iter().zip(poly.iter().cycle().skip(1)) {
                if let Some(t) = seg_param((a, b), (*c, *d)) {
                    ts.push(t);
                }
            }
        }
        ts.sort_by(f64::total_cmp);
        let mut hit = 0.0;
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

    pub(crate) fn bits(&self) -> Vec<Vec<[u64; 2]>> {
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

pub(crate) struct Index<'a> {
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
    pub(crate) fn new(rules: &'a [(P2, P2)], outlines: &[(P2, P2)], texts: &'a [Plate]) -> Self {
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
            rule_grid: BoxGrid::build(rule_boxes),
            dim_grid: BoxGrid::build(Vec::new()),
            outline_grid: BoxGrid::build(outline_boxes),
            text_grid: BoxGrid::build(text_boxes),
            hatch_grid: BoxGrid::build(Vec::new()),
        }
    }

    pub(crate) fn with_dims(mut self, dims: &'a [(P2, P2)]) -> Self {
        let boxes = dims
            .iter()
            .copied()
            .map(|(a, b)| Box2::segment(a, b))
            .collect();
        self.dims = dims;
        self.dim_grid = BoxGrid::build(boxes);
        self
    }

    pub(crate) fn with_hatches(mut self, hatches: &'a [HatchRegion]) -> Self {
        let boxes = hatches.iter().map(|h| h.bounds).collect();
        self.hatches = hatches;
        self.hatch_grid = BoxGrid::build(boxes);
        self
    }

    pub(crate) fn rules_in(&self, area: Box2, mut visit: impl FnMut((P2, P2)) -> bool) -> bool {
        self.rule_grid
            .query(area, |idx| self.rules.get(idx).is_some_and(|&r| visit(r)))
    }

    pub(crate) fn dims_in(&self, area: Box2, mut visit: impl FnMut((P2, P2)) -> bool) -> bool {
        self.dim_grid
            .query(area, |idx| self.dims.get(idx).is_some_and(|&r| visit(r)))
    }

    pub(crate) fn outlines_in(&self, area: Box2, mut visit: impl FnMut((P2, P2)) -> bool) -> bool {
        self.outline_grid.query(area, |idx| {
            self.outlines.get(idx).is_some_and(|&r| visit(r))
        })
    }

    pub(crate) fn texts_in(&self, area: Box2, mut visit: impl FnMut(&Plate) -> bool) -> bool {
        self.text_grid
            .query(area, |idx| self.texts.get(idx).is_some_and(&mut visit))
    }

    pub(crate) fn hatches_in(
        &self,
        area: Box2,
        mut visit: impl FnMut(&HatchRegion) -> bool,
    ) -> bool {
        self.hatch_grid
            .query(area, |idx| self.hatches.get(idx).is_some_and(&mut visit))
    }
}
