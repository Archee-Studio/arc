use crate::cnc::geom::{Circle, Hole, Region, distance_sq_to_ring, distance_to_ring};
use crate::cnc::pocket::{PocketParams, pocket_passes};
use crate::geom::Point2;
use crate::steps::ToolpathError;

const CLEARANCE_TOL: f64 = 1e-6;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PocketCheck {
    pub corner_radius: Option<f64>,
    pub max_depth_ratio: Option<f64>,
    pub width: Option<f64>,
}

fn ring_distance(a: &[Point2], b: &[Point2]) -> f64 {
    let mut best_sq = f64::INFINITY;
    for &p in a {
        best_sq = best_sq.min(distance_sq_to_ring(p, b));
    }
    for &p in b {
        best_sq = best_sq.min(distance_sq_to_ring(p, a));
    }
    if best_sq.is_finite() {
        best_sq.sqrt()
    } else {
        best_sq
    }
}

fn circle_ring_distance(circle: &Circle, ring: &[Point2]) -> f64 {
    distance_to_ring(circle.center, ring) - circle.radius
}

fn hole_to_outer(hole: &Hole, outer: &[Point2]) -> f64 {
    match hole {
        Hole::Circle(circle) => circle_ring_distance(circle, outer),
        Hole::Ring(ring) => ring_distance(ring, outer),
    }
}

fn hole_to_hole(first: &Hole, second: &Hole) -> f64 {
    match (first, second) {
        (Hole::Circle(a), Hole::Circle(b)) => a.center.distance(b.center) - a.radius - b.radius,
        (Hole::Circle(circle), Hole::Ring(ring)) | (Hole::Ring(ring), Hole::Circle(circle)) => {
            circle_ring_distance(circle, ring)
        }
        (Hole::Ring(a), Hole::Ring(b)) => ring_distance(a, b),
    }
}

fn outer_min_span(outer: &[Point2]) -> Option<f64> {
    let (min_x, max_x, min_y, max_y) = outer.iter().fold(
        (
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
        ),
        |(lx, hx, ly, hy), p| (lx.min(p.x), hx.max(p.x), ly.min(p.y), hy.max(p.y)),
    );
    let dx = max_x - min_x;
    let dy = max_y - min_y;
    let span = dx.min(dy);
    (span.is_finite() && span > 0.0).then_some(span)
}

#[must_use]
pub fn verify_pocket(
    label: &str,
    region: &Region,
    params: &PocketParams,
    check: &PocketCheck,
) -> Vec<ToolpathError> {
    let mut errors = Vec::new();
    if let Err(error) = pocket_passes(region, params) {
        errors.push(ToolpathError::Invalid(format!("{label}: {error}")));
    }
    if let Some(corner_r) = check.corner_radius {
        if !(corner_r.is_finite() && corner_r >= 0.0) {
            errors.push(ToolpathError::Invalid(format!(
                "{label}: pocket corner radius must be finite and non-negative"
            )));
        } else if corner_r + CLEARANCE_TOL < params.tool_radius {
            errors.push(ToolpathError::Invalid(format!(
                "{label}: pocket corner radius {corner_r:.3} mm is smaller than tool radius {:.3} mm",
                params.tool_radius
            )));
        }
    }
    if let Some(max_ratio) = check.max_depth_ratio
        && max_ratio.is_finite()
        && max_ratio > 0.0
    {
        let width = check.width.or_else(|| outer_min_span(&region.outer));
        if let Some(width) = width
            && width.is_finite()
            && width > 0.0
        {
            let ratio = params.depth / width;
            if ratio > max_ratio + CLEARANCE_TOL {
                errors.push(ToolpathError::Invalid(format!(
                    "{label}: pocket depth-to-width ratio {ratio:.2} exceeds limit {max_ratio:.2}"
                )));
            }
        }
    }
    let min_clearance = 2.0 * params.tool_radius;
    if min_clearance.is_finite() && min_clearance > 0.0 {
        for (idx, hole) in region.holes.iter().enumerate() {
            let clearance = hole_to_outer(hole, &region.outer);
            if clearance + CLEARANCE_TOL < min_clearance {
                errors.push(ToolpathError::Invalid(format!(
                    "{label}: island {} clearance to outer wall {clearance:.3} mm is below tool diameter {min_clearance:.3} mm",
                    idx + 1
                )));
            }
        }
        for (i, first) in region.holes.iter().enumerate() {
            for (j, second) in region.holes.iter().enumerate().skip(i + 1) {
                let clearance = hole_to_hole(first, second);
                if clearance + CLEARANCE_TOL < min_clearance {
                    errors.push(ToolpathError::Invalid(format!(
                        "{label}: island {} to island {} clearance {clearance:.3} mm is below tool diameter {min_clearance:.3} mm",
                        i + 1,
                        j + 1
                    )));
                }
            }
        }
    }
    errors
}
