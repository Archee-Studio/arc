use wasm_bindgen::JsError;
use wasm_bindgen::prelude::wasm_bindgen;

use crate::{Arc, GeomError, Point, Segment, SoaScene, flat};

fn seg(x0: f64, y0: f64, x1: f64, y1: f64) -> Segment {
    Segment::new(Point::new(x0, y0), Point::new(x1, y1))
}

#[wasm_bindgen]
#[must_use]
#[expect(
    clippy::too_many_arguments,
    reason = "flat scalars keep one wasm boundary crossing"
)]
pub fn segment_intersection(
    ax0: f64,
    ay0: f64,
    ax1: f64,
    ay1: f64,
    bx0: f64,
    by0: f64,
    bx1: f64,
    by1: f64,
) -> Vec<f64> {
    crate::segment_intersection(seg(ax0, ay0, ax1, ay1), seg(bx0, by0, bx1, by1))
        .map_or_else(Vec::new, |h| vec![h.point.x, h.point.y, h.t, h.u])
}

#[wasm_bindgen]
#[must_use]
pub fn point_segment_distance(px: f64, py: f64, x0: f64, y0: f64, x1: f64, y1: f64) -> f64 {
    crate::point_segment_distance(Point::new(px, py), seg(x0, y0, x1, y1))
}

#[wasm_bindgen]
#[must_use]
#[expect(
    clippy::too_many_arguments,
    reason = "flat scalars keep one wasm boundary crossing"
)]
pub fn arc_segment_intersections(
    cx: f64,
    cy: f64,
    radius: f64,
    start: f64,
    end: f64,
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
) -> Vec<f64> {
    let arc = Arc {
        center: Point::new(cx, cy),
        radius,
        start,
        end,
    };
    let hits = crate::arc_segment_intersections(arc, seg(x0, y0, x1, y1));
    let mut out = Vec::with_capacity(hits.len() * 2);
    for p in hits {
        out.push(p.x);
        out.push(p.y);
    }
    out
}

#[wasm_bindgen]
#[must_use]
pub fn bbox(points: &[f64]) -> Vec<f64> {
    let mut chunks = points.as_chunks::<2>().0.iter();
    let Some(&[x0, y0]) = chunks.next() else {
        return Vec::new();
    };
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (x0, y0, x0, y0);
    for &[x, y] in chunks {
        min_x = min_x.min(x);
        min_y = min_y.min(y);
        max_x = max_x.max(x);
        max_y = max_y.max(y);
    }
    vec![min_x, min_y, max_x, max_y]
}

fn thrown(error: GeomError) -> JsError {
    JsError::new(&error.to_string())
}

#[wasm_bindgen]
pub fn intersect(a: &[f64], b: &[f64]) -> Result<Vec<f64>, JsError> {
    flat::intersect(a, b).map_err(thrown)
}

#[wasm_bindgen]
pub fn snap_perpendicular(shape: &[f64], x: f64, y: f64) -> Result<Vec<f64>, JsError> {
    flat::snap_perpendicular(shape, x, y).map_err(thrown)
}

#[wasm_bindgen]
pub fn snap_tangent(shape: &[f64], x: f64, y: f64) -> Result<Vec<f64>, JsError> {
    flat::snap_tangent(shape, x, y).map_err(thrown)
}

#[wasm_bindgen]
pub fn snap_quadrant(shape: &[f64]) -> Result<Vec<f64>, JsError> {
    flat::snap_quadrant(shape).map_err(thrown)
}

#[wasm_bindgen]
pub fn snap_nearest(shape: &[f64], x: f64, y: f64) -> Result<Vec<f64>, JsError> {
    flat::snap_nearest(shape, x, y).map_err(thrown)
}

#[wasm_bindgen]
pub fn offset_shape(shape: &[f64], distance: f64) -> Result<Vec<f64>, JsError> {
    flat::offset_shape(shape, distance).map_err(thrown)
}

#[wasm_bindgen]
pub fn side_distance(shape: &[f64], x: f64, y: f64) -> Result<Vec<f64>, JsError> {
    flat::side_distance(shape, x, y).map_err(thrown)
}

#[wasm_bindgen]
pub fn trim_shape(target: &[f64], edges: &[f64], x: f64, y: f64) -> Result<Vec<f64>, JsError> {
    flat::trim_shape(target, edges, x, y).map_err(thrown)
}

#[wasm_bindgen]
pub fn extend_shape(target: &[f64], bounds: &[f64], x: f64, y: f64) -> Result<Vec<f64>, JsError> {
    flat::extend_shape(target, bounds, x, y).map_err(thrown)
}

#[wasm_bindgen]
pub fn fillet_shapes(a: &[f64], b: &[f64], params: &[f64]) -> Result<Vec<f64>, JsError> {
    flat::fillet_shapes(a, b, params).map_err(thrown)
}

#[wasm_bindgen]
pub fn chamfer_lines(a: &[f64], b: &[f64], params: &[f64]) -> Result<Vec<f64>, JsError> {
    flat::chamfer_lines(a, b, params).map_err(thrown)
}

#[wasm_bindgen]
pub fn round_vertex(poly: &[f64], params: &[f64]) -> Result<Vec<f64>, JsError> {
    flat::round_vertex(poly, params).map_err(thrown)
}

#[wasm_bindgen]
pub fn bevel_vertex(poly: &[f64], params: &[f64]) -> Result<Vec<f64>, JsError> {
    flat::bevel_vertex(poly, params).map_err(thrown)
}

#[wasm_bindgen]
#[must_use]
pub fn hit_test_boxes(boxes: &[f64], px: f64, py: f64, radius: f64) -> Vec<u32> {
    let rects: Vec<[f64; 4]> = boxes.as_chunks::<4>().0.to_vec();
    let index = crate::SpatialIndex::bulk_load(&rects);
    index
        .query_point(px, py, radius)
        .into_iter()
        .filter_map(|idx| u32::try_from(idx).ok())
        .collect()
}

#[wasm_bindgen]
pub fn project_ortho_view(
    angle_mode: u32,
    side_k_mm: f64,
    view_mode: u32,
    x: f64,
    y: f64,
    z: f64,
) -> Result<Vec<f64>, JsError> {
    flat::project_ortho_view(angle_mode, side_k_mm, view_mode, x, y, z).map_err(thrown)
}

#[wasm_bindgen]
pub fn unproject_view_drag(
    angle_mode: u32,
    view_mode: u32,
    dx: f64,
    dy: f64,
) -> Result<Vec<f64>, JsError> {
    flat::unproject_view_drag(angle_mode, view_mode, dx, dy).map_err(thrown)
}

#[wasm_bindgen]
#[expect(
    clippy::too_many_arguments,
    reason = "flat scalars keep one wasm boundary crossing"
)]
pub fn sync_three_view_drag(
    angle_mode: u32,
    side_k_mm: f64,
    view_mode: u32,
    cx: f64,
    cy: f64,
    cz: f64,
    dx: f64,
    dy: f64,
) -> Result<Vec<f64>, JsError> {
    flat::sync_three_view_drag(angle_mode, side_k_mm, view_mode, cx, cy, cz, dx, dy).map_err(thrown)
}

#[wasm_bindgen]
#[derive(Debug)]
pub struct CadScene {
    inner: crate::CadScene,
}

#[wasm_bindgen]
impl CadScene {
    pub fn from_soa(bytes: &[u8]) -> Result<Self, JsError> {
        crate::CadScene::from_soa(bytes)
            .map(|inner| Self { inner })
            .map_err(thrown)
    }

    pub fn from_boxes_and_segments(boxes: &[f64], segments: &[f64]) -> Result<Self, JsError> {
        crate::CadScene::from_boxes_and_segments(boxes, segments)
            .map(|inner| Self { inner })
            .map_err(thrown)
    }

    pub fn from_primitives(
        boxes: &[f64],
        segments: &[f64],
        segment_layers: &[u16],
        circles: &[f64],
        circle_layers: &[u16],
        arcs: &[f64],
        arc_layers: &[u16],
    ) -> Result<Self, JsError> {
        let seg_count = segments.len() / 4;
        let circle_count = circles.len() / 3;
        let arc_count = arcs.len() / 5;
        let make_entities = |n: usize| -> Result<Vec<u32>, JsError> {
            (0..n)
                .map(|i| {
                    u32::try_from(i)
                        .ok()
                        .ok_or_else(|| thrown(GeomError::BadShape("index overflow")))
                })
                .collect()
        };
        let soa = SoaScene {
            entity_count: 0,
            boxes: boxes.to_vec(),
            segments: segments.to_vec(),
            segment_entities: make_entities(seg_count)?,
            segment_layers: segment_layers.to_vec(),
            circles: circles.to_vec(),
            circle_entities: make_entities(circle_count)?,
            circle_layers: circle_layers.to_vec(),
            arcs: arcs.to_vec(),
            arc_entities: make_entities(arc_count)?,
            arc_layers: arc_layers.to_vec(),
            entity_boxes: Vec::new(),
            entity_layers: Vec::new(),
        };
        crate::CadScene::from_soa_scene(soa)
            .map(|inner| Self { inner })
            .map_err(thrown)
    }

    #[must_use]
    pub fn hit_test(&self, px: f64, py: f64, radius: f64) -> Vec<u32> {
        self.inner.hit_test(px, py, radius)
    }

    #[must_use]
    pub fn snap_at(&self, px: f64, py: f64, radius: f64, mask: u32) -> Vec<f64> {
        self.inner.snap_at(px, py, radius, mask)
    }

    #[must_use]
    #[expect(
        clippy::too_many_arguments,
        reason = "flat scalars keep one wasm boundary crossing per mousemove"
    )]
    pub fn snap_at_ex(
        &self,
        px: f64,
        py: f64,
        radius: f64,
        mask: u32,
        from_x: f64,
        from_y: f64,
        hidden_layers: &[u8],
    ) -> Vec<f64> {
        let from = (from_x.is_finite() && from_y.is_finite()).then(|| Point::new(from_x, from_y));
        self.inner
            .snap_at_ex(px, py, radius, mask, from, hidden_layers)
    }

    #[must_use]
    pub fn segment_coords_ptr(&self) -> *const f64 {
        self.inner.segments().as_ptr()
    }

    #[must_use]
    pub fn segment_coords_len(&self) -> usize {
        self.inner.segments().len()
    }

    #[must_use]
    pub fn boxes_ptr(&self) -> *const f64 {
        self.inner.boxes().as_ptr()
    }

    #[must_use]
    pub fn boxes_len(&self) -> usize {
        self.inner.boxes().len()
    }

    #[must_use]
    pub fn circles_ptr(&self) -> *const f64 {
        self.inner.circles().as_ptr()
    }

    #[must_use]
    pub fn circles_len(&self) -> usize {
        self.inner.circles().len()
    }

    #[must_use]
    pub fn arcs_ptr(&self) -> *const f64 {
        self.inner.arcs().as_ptr()
    }

    #[must_use]
    pub fn arcs_len(&self) -> usize {
        self.inner.arcs().len()
    }
}
