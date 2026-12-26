use crate::EPSILON;
use crate::arc::Arc;
use crate::boxes::BBox;
use crate::error::GeomError;
use crate::intersect::intersections;
use crate::segment::{Point, Segment};
use crate::shape::{Circle, Shape};
use crate::snap::{SnapKind, snap_points};
use crate::soa::{SoaScene, decode_soa};
use crate::spatial::SpatialIndex;

pub const SNAP_END: u32 = 1 << 0;
pub const SNAP_MID: u32 = 1 << 1;
pub const SNAP_CEN: u32 = 1 << 2;
pub const SNAP_QUA: u32 = 1 << 3;
pub const SNAP_INT: u32 = 1 << 4;
pub const SNAP_PER: u32 = 1 << 5;
pub const SNAP_TAN: u32 = 1 << 6;
pub const SNAP_NEA: u32 = 1 << 7;
pub const SNAP_EXT: u32 = 1 << 8;

const CODE_END: f64 = 0.0;
const CODE_MID: f64 = 1.0;
const CODE_CEN: f64 = 2.0;
const CODE_QUA: f64 = 3.0;
const CODE_INT: f64 = 4.0;
const CODE_PER: f64 = 5.0;
const CODE_TAN: f64 = 6.0;
const CODE_NEA: f64 = 7.0;
const CODE_EXT: f64 = 8.0;

const RANK_END: u8 = 0;
const RANK_CEN: u8 = 1;
const RANK_QUA: u8 = 1;
const RANK_MID: u8 = 2;
const RANK_INT: u8 = 3;
const RANK_PER: u8 = 4;
const RANK_TAN: u8 = 4;

const EXT_REACH: f64 = 60.0;
const MAX_INTERSECT_CANDIDATES: usize = 10;

#[derive(Debug, Clone)]
pub struct CadScene {
    soa: SoaScene,
    box_tree: Option<SpatialIndex>,
    segment_tree: SpatialIndex,
    circle_tree: SpatialIndex,
    arc_tree: SpatialIndex,
}

#[derive(Debug, Clone, Copy)]
struct SnapCandidate {
    point: Point,
    code: f64,
    score: f64,
}

struct SnapAccum {
    cursor: Point,
    radius: f64,
    mask: u32,
    best: Option<SnapCandidate>,
    fallback: Option<SnapCandidate>,
}

impl SnapAccum {
    fn new(cursor: Point, radius: f64, mask: u32) -> Self {
        Self {
            cursor,
            radius,
            mask,
            best: None,
            fallback: None,
        }
    }

    fn has(&self, flag: u32) -> bool {
        self.mask & flag != 0
    }

    fn consider(&mut self, flag: u32, code: f64, rank: u8, point: Point) {
        if !self.has(flag) || !point.x.is_finite() || !point.y.is_finite() {
            return;
        }
        let d = point.distance(self.cursor);
        if d > self.radius {
            return;
        }
        if flag == SNAP_NEA {
            let replace = self.fallback.is_none_or(|cur| d < cur.score);
            if replace {
                self.fallback = Some(SnapCandidate {
                    point,
                    code,
                    score: d,
                });
            }
            return;
        }
        let score = d + f64::from(rank) * self.radius * 0.05;
        let replace = self.best.is_none_or(|cur| score < cur.score);
        if replace {
            self.best = Some(SnapCandidate { point, code, score });
        }
    }
}

fn layer_hidden(hidden_layers: &[u8], layer: u16) -> bool {
    hidden_layers.get(usize::from(layer)).copied() == Some(1)
}

fn build_box_tree(boxes: &[f64]) -> SpatialIndex {
    let rects: Vec<[f64; 4]> = boxes.as_chunks::<4>().0.to_vec();
    SpatialIndex::bulk_load(&rects)
}

fn build_segment_tree(segments: &[f64]) -> SpatialIndex {
    let rects: Vec<[f64; 4]> = segments
        .as_chunks::<4>()
        .0
        .iter()
        .map(|&[x0, y0, x1, y1]| [x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1)])
        .collect();
    SpatialIndex::bulk_load(&rects)
}

fn build_circle_tree(circles: &[f64]) -> SpatialIndex {
    let rects: Vec<[f64; 4]> = circles
        .as_chunks::<3>()
        .0
        .iter()
        .map(|&[cx, cy, r]| {
            let abs_r = r.abs();
            [cx - abs_r, cy - abs_r, cx + abs_r, cy + abs_r]
        })
        .collect();
    SpatialIndex::bulk_load(&rects)
}

fn build_arc_tree(arcs: &[f64]) -> SpatialIndex {
    let rects: Vec<[f64; 4]> = arcs
        .as_chunks::<5>()
        .0
        .iter()
        .map(|&[cx, cy, r, start, end]| {
            let bb = BBox::of_arc(Arc {
                center: Point::new(cx, cy),
                radius: r,
                start,
                end,
            });
            [bb.min.x, bb.min.y, bb.max.x, bb.max.y]
        })
        .collect();
    SpatialIndex::bulk_load(&rects)
}

impl CadScene {
    pub fn from_soa_scene(soa: SoaScene) -> Result<Self, GeomError> {
        let primary_boxes = if soa.boxes.is_empty() {
            &soa.entity_boxes
        } else {
            &soa.boxes
        };
        if !primary_boxes.len().is_multiple_of(4)
            || !soa.segments.len().is_multiple_of(4)
            || !soa.circles.len().is_multiple_of(3)
            || !soa.arcs.len().is_multiple_of(5)
        {
            return Err(GeomError::BadShape("soa section stride mismatch"));
        }
        let box_tree = (!primary_boxes.is_empty()).then(|| build_box_tree(primary_boxes));
        let segment_tree = build_segment_tree(&soa.segments);
        let circle_tree = build_circle_tree(&soa.circles);
        let arc_tree = build_arc_tree(&soa.arcs);
        Ok(Self {
            soa,
            box_tree,
            segment_tree,
            circle_tree,
            arc_tree,
        })
    }

    pub fn from_soa(bytes: &[u8]) -> Result<Self, GeomError> {
        Self::from_soa_scene(decode_soa(bytes)?)
    }

    pub fn from_boxes_and_segments(boxes: &[f64], segments: &[f64]) -> Result<Self, GeomError> {
        if !boxes.len().is_multiple_of(4) || !segments.len().is_multiple_of(4) {
            return Err(GeomError::BadShape(
                "boxes or segments length not divisible by 4",
            ));
        }
        let seg_count = segments.len() / 4;
        let segment_entities = (0..seg_count)
            .map(|i| {
                u32::try_from(i)
                    .ok()
                    .ok_or(GeomError::BadShape("segment index overflow"))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let soa = SoaScene {
            entity_count: 0,
            boxes: boxes.to_vec(),
            segments: segments.to_vec(),
            segment_entities,
            segment_layers: vec![0; seg_count],
            ..SoaScene::default()
        };
        Self::from_soa_scene(soa)
    }

    #[must_use]
    pub fn boxes(&self) -> &[f64] {
        &self.soa.boxes
    }

    #[must_use]
    pub fn segments(&self) -> &[f64] {
        &self.soa.segments
    }

    #[must_use]
    pub fn circles(&self) -> &[f64] {
        &self.soa.circles
    }

    #[must_use]
    pub fn arcs(&self) -> &[f64] {
        &self.soa.arcs
    }

    #[must_use]
    pub fn soa(&self) -> &SoaScene {
        &self.soa
    }

    #[must_use]
    pub fn hit_test(&self, px: f64, py: f64, radius: f64) -> Vec<u32> {
        if let Some(tree) = &self.box_tree {
            return tree
                .query_point(px, py, radius)
                .into_iter()
                .filter_map(|idx| u32::try_from(idx).ok())
                .collect();
        }
        let seg_n = self.soa.segments.len() / 4;
        let circ_n = self.soa.circles.len() / 3;
        let mut out = Vec::new();
        for idx in self.segment_tree.query_point(px, py, radius) {
            if let Ok(id) = u32::try_from(idx) {
                out.push(id);
            }
        }
        for idx in self.circle_tree.query_point(px, py, radius) {
            if let Ok(id) = u32::try_from(seg_n.saturating_add(idx)) {
                out.push(id);
            }
        }
        for idx in self.arc_tree.query_point(px, py, radius) {
            if let Ok(id) = u32::try_from(seg_n.saturating_add(circ_n).saturating_add(idx)) {
                out.push(id);
            }
        }
        out
    }

    #[must_use]
    pub fn snap_at(&self, px: f64, py: f64, radius: f64, mask: u32) -> Vec<f64> {
        self.snap_at_ex(px, py, radius, mask, None, &[])
    }

    #[must_use]
    pub fn snap_at_ex(
        &self,
        px: f64,
        py: f64,
        radius: f64,
        mask: u32,
        from: Option<Point>,
        hidden_layers: &[u8],
    ) -> Vec<f64> {
        if mask == 0 || !(px.is_finite() && py.is_finite() && radius.is_finite()) || radius < 0.0 {
            return Vec::new();
        }
        let cursor = Point::new(px, py);
        let from = from.filter(|p| p.x.is_finite() && p.y.is_finite());
        let mut acc = SnapAccum::new(cursor, radius, mask);
        let mut near_shapes: Vec<(f64, Shape)> = Vec::new();

        self.collect_segment_snaps(&mut acc, &mut near_shapes, from, hidden_layers);
        self.collect_circle_snaps(&mut acc, &mut near_shapes, from, hidden_layers);
        self.collect_arc_snaps(&mut acc, &mut near_shapes, from, hidden_layers);
        collect_intersection_snaps(&mut acc, &mut near_shapes);

        if let Some(best) = acc.best {
            return vec![best.point.x, best.point.y, best.code];
        }
        if acc.has(SNAP_EXT)
            && let Some((pt, origin)) = self.extension_snap(cursor, radius, hidden_layers)
        {
            return vec![pt.x, pt.y, CODE_EXT, origin.x, origin.y];
        }
        if let Some(fallback) = acc.fallback {
            return vec![fallback.point.x, fallback.point.y, fallback.code];
        }
        Vec::new()
    }

    fn collect_segment_snaps(
        &self,
        acc: &mut SnapAccum,
        near_shapes: &mut Vec<(f64, Shape)>,
        from: Option<Point>,
        hidden_layers: &[u8],
    ) {
        let seg_chunks = self.soa.segments.as_chunks::<4>().0;
        for idx in self
            .segment_tree
            .query_point(acc.cursor.x, acc.cursor.y, acc.radius)
        {
            if let Some(&layer) = self.soa.segment_layers.get(idx)
                && layer_hidden(hidden_layers, layer)
            {
                continue;
            }
            let Some(&[x0, y0, x1, y1]) = seg_chunks.get(idx) else {
                continue;
            };
            if !(x0.is_finite() && y0.is_finite() && x1.is_finite() && y1.is_finite()) {
                continue;
            }
            let a = Point::new(x0, y0);
            let b = Point::new(x1, y1);
            acc.consider(SNAP_END, CODE_END, RANK_END, a);
            acc.consider(SNAP_END, CODE_END, RANK_END, b);
            acc.consider(
                SNAP_MID,
                CODE_MID,
                RANK_MID,
                Point::new(f64::midpoint(x0, x1), f64::midpoint(y0, y1)),
            );
            let dx = x1 - x0;
            let dy = y1 - y0;
            let l2 = dx.mul_add(dx, dy * dy);
            let t = if l2 == 0.0 {
                0.0
            } else {
                (((acc.cursor.x - x0) * dx + (acc.cursor.y - y0) * dy) / l2).clamp(0.0, 1.0)
            };
            let nearest = Point::new(x0 + t * dx, y0 + t * dy);
            let dist = nearest.distance(acc.cursor);
            acc.consider(SNAP_NEA, CODE_NEA, 0, nearest);

            if l2 > EPSILON * EPSILON {
                let seg = Segment::new(a, b);
                if let Some(f) = from
                    && acc.has(SNAP_PER)
                {
                    let tf = ((f.x - x0) * dx + (f.y - y0) * dy) / l2;
                    let slack = EPSILON / l2.sqrt().max(EPSILON);
                    if (-slack..=1.0 + slack).contains(&tf) {
                        let tc = tf.clamp(0.0, 1.0);
                        acc.consider(
                            SNAP_PER,
                            CODE_PER,
                            RANK_PER,
                            Point::new(x0 + tc * dx, y0 + tc * dy),
                        );
                    }
                }
                if acc.has(SNAP_INT) && dist <= acc.radius {
                    near_shapes.push((dist, Shape::Line(seg)));
                }
            }
        }
    }

    fn collect_circle_snaps(
        &self,
        acc: &mut SnapAccum,
        near_shapes: &mut Vec<(f64, Shape)>,
        from: Option<Point>,
        hidden_layers: &[u8],
    ) {
        let circle_chunks = self.soa.circles.as_chunks::<3>().0;
        for idx in self
            .circle_tree
            .query_point(acc.cursor.x, acc.cursor.y, acc.radius)
        {
            if let Some(&layer) = self.soa.circle_layers.get(idx)
                && layer_hidden(hidden_layers, layer)
            {
                continue;
            }
            let Some(&[cx, cy, r]) = circle_chunks.get(idx) else {
                continue;
            };
            if !(cx.is_finite() && cy.is_finite() && r.is_finite()) || r <= 0.0 {
                continue;
            }
            let center = Point::new(cx, cy);
            let shape = Shape::Circle(Circle { center, radius: r });
            acc.consider(SNAP_CEN, CODE_CEN, RANK_CEN, center);
            if acc.has(SNAP_QUA) {
                for p in [
                    Point::new(cx + r, cy),
                    Point::new(cx, cy + r),
                    Point::new(cx - r, cy),
                    Point::new(cx, cy - r),
                ] {
                    acc.consider(SNAP_QUA, CODE_QUA, RANK_QUA, p);
                }
            }
            let dc = acc.cursor.distance(center);
            let nearest = if dc > EPSILON {
                Point::new(
                    cx + ((acc.cursor.x - cx) / dc) * r,
                    cy + ((acc.cursor.y - cy) / dc) * r,
                )
            } else {
                Point::new(cx + r, cy)
            };
            let dist = nearest.distance(acc.cursor);
            acc.consider(SNAP_NEA, CODE_NEA, 0, nearest);

            if let Some(f) = from {
                if acc.has(SNAP_PER) {
                    for p in snap_points(SnapKind::Perpendicular, &shape, f) {
                        acc.consider(SNAP_PER, CODE_PER, RANK_PER, p);
                    }
                }
                if acc.has(SNAP_TAN) {
                    for p in snap_points(SnapKind::Tangent, &shape, f) {
                        acc.consider(SNAP_TAN, CODE_TAN, RANK_TAN, p);
                    }
                }
            }
            if acc.has(SNAP_INT) && dist <= acc.radius {
                near_shapes.push((dist, shape));
            }
        }
    }

    fn collect_arc_snaps(
        &self,
        acc: &mut SnapAccum,
        near_shapes: &mut Vec<(f64, Shape)>,
        from: Option<Point>,
        hidden_layers: &[u8],
    ) {
        let arc_chunks = self.soa.arcs.as_chunks::<5>().0;
        for idx in self
            .arc_tree
            .query_point(acc.cursor.x, acc.cursor.y, acc.radius)
        {
            if let Some(&layer) = self.soa.arc_layers.get(idx)
                && layer_hidden(hidden_layers, layer)
            {
                continue;
            }
            let Some(&[cx, cy, r, start, end]) = arc_chunks.get(idx) else {
                continue;
            };
            if !(cx.is_finite()
                && cy.is_finite()
                && r.is_finite()
                && start.is_finite()
                && end.is_finite())
                || r <= 0.0
            {
                continue;
            }
            let arc = Arc {
                center: Point::new(cx, cy),
                radius: r,
                start,
                end,
            };
            let shape = Shape::Arc(arc);
            acc.consider(SNAP_CEN, CODE_CEN, RANK_CEN, arc.center);
            if acc.has(SNAP_END) {
                acc.consider(SNAP_END, CODE_END, RANK_END, arc.point_at(start));
                acc.consider(SNAP_END, CODE_END, RANK_END, arc.point_at(end));
            }
            if acc.has(SNAP_MID) {
                acc.consider(
                    SNAP_MID,
                    CODE_MID,
                    RANK_MID,
                    arc.point_at(start + arc.sweep() * 0.5),
                );
            }
            if acc.has(SNAP_QUA) {
                for p in snap_points(SnapKind::Quadrant, &shape, acc.cursor) {
                    acc.consider(SNAP_QUA, CODE_QUA, RANK_QUA, p);
                }
            }
            if acc.has(SNAP_NEA) || acc.has(SNAP_INT) {
                let nearest_pts = snap_points(SnapKind::Nearest, &shape, acc.cursor);
                if let Some(&nearest) = nearest_pts.first() {
                    let dist = nearest.distance(acc.cursor);
                    acc.consider(SNAP_NEA, CODE_NEA, 0, nearest);
                    if acc.has(SNAP_INT) && dist <= acc.radius {
                        near_shapes.push((dist, shape.clone()));
                    }
                }
            }
            if let Some(f) = from {
                if acc.has(SNAP_PER) {
                    for p in snap_points(SnapKind::Perpendicular, &shape, f) {
                        acc.consider(SNAP_PER, CODE_PER, RANK_PER, p);
                    }
                }
                if acc.has(SNAP_TAN) {
                    for p in snap_points(SnapKind::Tangent, &shape, f) {
                        acc.consider(SNAP_TAN, CODE_TAN, RANK_TAN, p);
                    }
                }
            }
        }
    }

    fn extension_snap(
        &self,
        cursor: Point,
        radius: f64,
        hidden_layers: &[u8],
    ) -> Option<(Point, Point)> {
        let mut best: Option<(Point, Point)> = None;
        let mut best_d = radius;
        let seg_chunks = self.soa.segments.as_chunks::<4>().0;
        let reach = EXT_REACH * radius;
        for idx in self.segment_tree.query_point(cursor.x, cursor.y, reach) {
            if let Some(&layer) = self.soa.segment_layers.get(idx)
                && layer_hidden(hidden_layers, layer)
            {
                continue;
            }
            let Some(&[x1, y1, x2, y2]) = seg_chunks.get(idx) else {
                continue;
            };
            let dx = x2 - x1;
            let dy = y2 - y1;
            let len = dx.hypot(dy);
            if len < EPSILON {
                continue;
            }
            let t = ((cursor.x - x1) * dx + (cursor.y - y1) * dy) / (len * len);
            if (0.0..=1.0).contains(&t) {
                continue;
            }
            let beyond = (if t < 0.0 { -t } else { t - 1.0 }) * len;
            if beyond > reach {
                continue;
            }
            let pt = Point::new(x1 + t * dx, y1 + t * dy);
            let d = pt.distance(cursor);
            if d < best_d {
                best_d = d;
                let origin = if t < 0.0 {
                    Point::new(x1, y1)
                } else {
                    Point::new(x2, y2)
                };
                best = Some((pt, origin));
            }
        }
        best
    }
}

fn collect_intersection_snaps(acc: &mut SnapAccum, near_shapes: &mut Vec<(f64, Shape)>) {
    if !acc.has(SNAP_INT) || near_shapes.len() < 2 {
        return;
    }
    near_shapes.sort_by(|a, b| a.0.total_cmp(&b.0));
    near_shapes.truncate(MAX_INTERSECT_CANDIDATES);
    for (i, (_, shape_a)) in near_shapes.iter().enumerate() {
        for (_, shape_b) in near_shapes.iter().skip(i + 1) {
            for hit in intersections(shape_a, shape_b) {
                acc.consider(SNAP_INT, CODE_INT, RANK_INT, hit);
            }
        }
    }
}
