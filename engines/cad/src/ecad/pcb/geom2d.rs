use crate::ecad::pcb::error::PcbError;
use crate::ecad::pcb::ir::Point2D;

const ORIENT_EPS: f64 = 1e-12;
const MAX_SCALED_COORD: f64 = 9_999_999_999.0;

#[must_use]
pub(crate) fn dist_points(a: Point2D, b: Point2D) -> f64 {
    let dx = b.x_mm - a.x_mm;
    let dy = b.y_mm - a.y_mm;
    (dx * dx + dy * dy).sqrt()
}

#[must_use]
pub fn dist_point_to_segment(p: Point2D, a: Point2D, b: Point2D) -> f64 {
    let abx = b.x_mm - a.x_mm;
    let aby = b.y_mm - a.y_mm;
    let len_sq = abx * abx + aby * aby;
    if len_sq <= 1e-18 {
        return dist_points(p, a);
    }
    let raw_t = ((p.x_mm - a.x_mm) * abx + (p.y_mm - a.y_mm) * aby) / len_sq;
    let t = raw_t.clamp(0.0, 1.0);
    let closest = Point2D {
        x_mm: a.x_mm + t * abx,
        y_mm: a.y_mm + t * aby,
    };
    dist_points(p, closest)
}

fn orient2d(a: Point2D, b: Point2D, c: Point2D) -> f64 {
    (b.x_mm - a.x_mm) * (c.y_mm - a.y_mm) - (b.y_mm - a.y_mm) * (c.x_mm - a.x_mm)
}

fn on_segment_bbox(a: Point2D, b: Point2D, p: Point2D) -> bool {
    let min_x = a.x_mm.min(b.x_mm) - ORIENT_EPS;
    let max_x = a.x_mm.max(b.x_mm) + ORIENT_EPS;
    let min_y = a.y_mm.min(b.y_mm) - ORIENT_EPS;
    let max_y = a.y_mm.max(b.y_mm) + ORIENT_EPS;
    p.x_mm >= min_x && p.x_mm <= max_x && p.y_mm >= min_y && p.y_mm <= max_y
}

#[must_use]
pub fn segments_intersect(a: Point2D, b: Point2D, c: Point2D, d: Point2D) -> bool {
    let o1 = orient2d(a, b, c);
    let o2 = orient2d(a, b, d);
    let o3 = orient2d(c, d, a);
    let o4 = orient2d(c, d, b);

    let opp_ab = (o1 > ORIENT_EPS && o2 < -ORIENT_EPS) || (o1 < -ORIENT_EPS && o2 > ORIENT_EPS);
    let opp_cd = (o3 > ORIENT_EPS && o4 < -ORIENT_EPS) || (o3 < -ORIENT_EPS && o4 > ORIENT_EPS);
    if opp_ab && opp_cd {
        return true;
    }

    (o1.abs() <= ORIENT_EPS && on_segment_bbox(a, b, c))
        || (o2.abs() <= ORIENT_EPS && on_segment_bbox(a, b, d))
        || (o3.abs() <= ORIENT_EPS && on_segment_bbox(c, d, a))
        || (o4.abs() <= ORIENT_EPS && on_segment_bbox(c, d, b))
}

#[must_use]
pub fn dist_segment_to_segment(a: Point2D, b: Point2D, c: Point2D, d: Point2D) -> f64 {
    if segments_intersect(a, b, c, d) {
        return 0.0;
    }
    let d1 = dist_point_to_segment(a, c, d);
    let d2 = dist_point_to_segment(b, c, d);
    let d3 = dist_point_to_segment(c, a, b);
    let d4 = dist_point_to_segment(d, a, b);
    d1.min(d2).min(d3.min(d4))
}

#[must_use]
pub fn point_in_polygon(p: Point2D, vertices: &[Point2D]) -> bool {
    let len = vertices.len();
    if len < 3 {
        return false;
    }
    let mut inside = false;
    let mut prev_idx = len.saturating_sub(1);
    for (idx, &vi) in vertices.iter().enumerate() {
        if let Some(&vj) = vertices.get(prev_idx) {
            let on_edge = orient2d(vj, vi, p).abs() <= ORIENT_EPS && on_segment_bbox(vj, vi, p);
            if on_edge {
                return true;
            }
            let crosses_y = (vi.y_mm > p.y_mm) != (vj.y_mm > p.y_mm);
            if crosses_y {
                let x_cross = (vj.x_mm - vi.x_mm) * (p.y_mm - vi.y_mm) / (vj.y_mm - vi.y_mm)
                    + vi.x_mm;
                if p.x_mm < x_cross {
                    inside = !inside;
                }
            }
        }
        prev_idx = idx;
    }
    inside
}

#[must_use]
pub fn dist_point_to_polygon_edge(p: Point2D, vertices: &[Point2D]) -> f64 {
    let len = vertices.len();
    if len < 2 {
        return 0.0;
    }
    let mut min_dist = f64::INFINITY;
    let mut prev_idx = len.saturating_sub(1);
    for (idx, &vi) in vertices.iter().enumerate() {
        if let Some(&vj) = vertices.get(prev_idx) {
            let d = dist_point_to_segment(p, vj, vi);
            if d < min_dist {
                min_dist = d;
            }
        }
        prev_idx = idx;
    }
    if min_dist.is_finite() { min_dist } else { 0.0 }
}

pub fn round_scaled_i64(mm: f64, scale: f64) -> Result<i64, PcbError> {
    if !mm.is_finite() || !scale.is_finite() || scale <= 0.0 {
        return Err(PcbError::NonFiniteValue {
            context: "round_scaled_i64",
        });
    }
    let scaled = mm * scale;
    if !scaled.is_finite() || scaled > MAX_SCALED_COORD || scaled < -MAX_SCALED_COORD {
        return Err(PcbError::CoordinateOutOfRange {
            mm: format!("{mm:.6}"),
        });
    }
    let rounded = scaled.round();
    if rounded == 0.0 {
        return Ok(0);
    }
    let text = format!("{rounded:.0}");
    text.parse::<i64>().map_err(|_err| PcbError::CoordinateOutOfRange {
        mm: format!("{mm:.6}"),
    })
}

pub(crate) fn cmp_f64_total(a: f64, b: f64) -> core::cmp::Ordering {
    a.total_cmp(&b)
}
