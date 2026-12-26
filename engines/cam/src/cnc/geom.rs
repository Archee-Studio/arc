mod bvh;

use crate::geom::Point2;
use serde::{Deserialize, Serialize};

use crate::cnc::error::CncError;
use bvh::{EdgeBox, EdgeBvh};

const TOLERANCE: f64 = 1e-6;

pub type Ring = Vec<Point2>;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Circle {
    pub center: Point2,
    pub radius: f64,
}

fn dist_sq_xy(a: Point2, b: Point2) -> f64 {
    let dx = a.x - b.x;
    let dy = a.y - b.y;
    dx * dx + dy * dy
}

fn within_dist(a: Point2, b: Point2, limit: f64) -> bool {
    if limit < 0.0 || limit.is_nan() {
        return false;
    }
    let dx = a.x - b.x;
    let dy = a.y - b.y;
    let sq = dx * dx + dy * dy;
    let lim_sq = limit * limit;
    if sq.is_finite() && lim_sq.is_finite() {
        sq <= lim_sq
    } else {
        dx.hypot(dy) <= limit
    }
}

impl Circle {
    pub fn new(center: Point2, radius: f64) -> Self {
        Self { center, radius }
    }

    pub fn contains(&self, point: Point2) -> bool {
        within_dist(self.center, point, self.radius)
    }

    pub fn boundary_distance(&self, point: Point2) -> f64 {
        (self.center.distance(point) - self.radius).abs()
    }

    pub fn point_at(&self, angle: f64) -> Point2 {
        self.center
            .plus(Point2::new(angle.cos(), angle.sin()).scale(self.radius))
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Hole {
    Circle(Circle),
    Ring(Ring),
}

impl Hole {
    fn contains(&self, point: Point2) -> bool {
        match self {
            Self::Circle(circle) => circle.contains(point),
            Self::Ring(ring) => point_in_ring(point, ring),
        }
    }

    fn boundary_distance(&self, point: Point2) -> f64 {
        match self {
            Self::Circle(circle) => circle.boundary_distance(point),
            Self::Ring(ring) => distance_to_ring(point, ring),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum PassRing {
    Circle(Circle),
    Polyline(Ring),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Region {
    pub outer: Ring,
    pub holes: Vec<Hole>,
}

pub fn signed_area(ring: &[Point2]) -> f64 {
    let mut sum = 0.0;
    for pair in ring.windows(2) {
        if let [a, b] = pair {
            sum += a.x * b.y - b.x * a.y;
        }
    }
    if let (Some(first), Some(last)) = (ring.first(), ring.last()) {
        sum += last.x * first.y - first.x * last.y;
    }
    sum / 2.0
}

fn cross(a: Point2, b: Point2) -> f64 {
    a.x * b.y - a.y * b.x
}

pub(crate) fn distance_sq_to_segment(point: Point2, a: Point2, b: Point2) -> f64 {
    let edge = b.minus(a);
    let length_squared = edge.dot(edge);
    if length_squared <= 0.0 {
        return dist_sq_xy(point, a);
    }
    let t = (point.minus(a)).dot(edge) / length_squared;
    let t = t.clamp(0.0, 1.0);
    let proj = a.plus(edge.scale(t));
    dist_sq_xy(point, proj)
}

pub fn distance_to_segment(point: Point2, a: Point2, b: Point2) -> f64 {
    distance_sq_to_segment(point, a, b).sqrt()
}

pub(crate) fn distance_sq_to_ring(point: Point2, ring: &[Point2]) -> f64 {
    let mut best = f64::INFINITY;
    for pair in ring.windows(2) {
        if let [a, b] = pair {
            best = best.min(distance_sq_to_segment(point, *a, *b));
        }
    }
    if let (Some(first), Some(last)) = (ring.first(), ring.last()) {
        best = best.min(distance_sq_to_segment(point, *last, *first));
    }
    best
}

pub fn distance_to_ring(point: Point2, ring: &[Point2]) -> f64 {
    let best_sq = distance_sq_to_ring(point, ring);
    if best_sq.is_finite() {
        best_sq.sqrt()
    } else {
        best_sq
    }
}

pub fn point_in_ring(point: Point2, ring: &[Point2]) -> bool {
    if ring.len() < 3 {
        return false;
    }
    let mut inside = false;
    let Some(mut previous) = ring.last().copied() else {
        return false;
    };
    for current in ring {
        let straddles = (current.y > point.y) != (previous.y > point.y);
        if straddles {
            let t = (point.y - current.y) / (previous.y - current.y);
            let x = current.x + t * (previous.x - current.x);
            if x > point.x {
                inside = !inside;
            }
        }
        previous = *current;
    }
    inside
}

fn segments_cross(a: Point2, b: Point2, c: Point2, d: Point2) -> bool {
    let ab = b.minus(a);
    let cd = d.minus(c);
    let d1 = cross(ab, c.minus(a));
    let d2 = cross(ab, d.minus(a));
    let d3 = cross(cd, a.minus(c));
    let d4 = cross(cd, b.minus(c));
    let straddles_ab = (d1 > 0.0 && d2 < 0.0) || (d1 < 0.0 && d2 > 0.0);
    let straddles_cd = (d3 > 0.0 && d4 < 0.0) || (d3 < 0.0 && d4 > 0.0);
    straddles_ab && straddles_cd
}

pub fn ring_self_intersects(ring: &[Point2]) -> bool {
    let count = ring.len();
    if count < 4 {
        return false;
    }
    if count <= 16 {
        for i in 0..count {
            let (Some(a), Some(b)) = (ring.get(i), ring.get((i + 1) % count)) else {
                return true;
            };
            for j in (i + 1)..count {
                let adjacent = (i + 1) % count == j || (j + 1) % count == i;
                if adjacent {
                    continue;
                }
                let (Some(c), Some(d)) = (ring.get(j), ring.get((j + 1) % count)) else {
                    return true;
                };
                if segments_cross(*a, *b, *c, *d) {
                    return true;
                }
            }
        }
        return false;
    }
    let edges = EdgeBox::from_ring(ring);
    let bvh = EdgeBvh::build(edges);
    bvh.edges.iter().any(|e| bvh.hits_any(e, Some(count)))
}

pub fn rings_cross(first: &[Point2], second: &[Point2]) -> bool {
    if first.len() < 2 || second.len() < 2 {
        return false;
    }
    if first.len().saturating_mul(second.len()) <= 256 {
        for i in 0..first.len() {
            let (Some(a), Some(b)) = (first.get(i), first.get((i + 1) % first.len())) else {
                continue;
            };
            for j in 0..second.len() {
                let (Some(c), Some(d)) = (second.get(j), second.get((j + 1) % second.len())) else {
                    continue;
                };
                if segments_cross(*a, *b, *c, *d) {
                    return true;
                }
            }
        }
        return false;
    }
    let (build_ring, query_ring) = if first.len() >= second.len() {
        (first, second)
    } else {
        (second, first)
    };
    let bvh = EdgeBvh::build(EdgeBox::from_ring(build_ring));
    let q_len = query_ring.len();
    for (idx, &a) in query_ring.iter().enumerate() {
        let Some(&b) = query_ring.get((idx + 1) % q_len) else {
            continue;
        };
        let query = EdgeBox {
            a,
            b,
            min_x: a.x.min(b.x),
            max_x: a.x.max(b.x),
            min_y: a.y.min(b.y),
            max_y: a.y.max(b.y),
            idx,
        };
        if bvh.hits_any(&query, None) {
            return true;
        }
    }
    false
}

fn line_intersection(p: Point2, r: Point2, q: Point2, s: Point2) -> Option<Point2> {
    let denominator = cross(r, s);
    if denominator.abs() <= f64::EPSILON {
        return None;
    }
    let qp = q.minus(p);
    let t = cross(qp, s) / denominator;
    Some(p.plus(r.scale(t)))
}

fn keeps_clearance(offset: &[Point2], ring: &[Point2], distance: f64) -> bool {
    let thresh = distance - TOLERANCE;
    if thresh <= 0.0 {
        return true;
    }
    let thresh_sq = thresh * thresh;
    if !thresh_sq.is_finite() || ring.len() <= 16 {
        let clear = |point: Point2| distance_to_ring(point, ring) >= thresh;
        if !offset.iter().all(|point| clear(*point)) {
            return false;
        }
        for i in 0..offset.len() {
            let (Some(a), Some(b)) = (offset.get(i), offset.get((i + 1) % offset.len())) else {
                continue;
            };
            let midpoint = Point2::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
            if !clear(midpoint) {
                return false;
            }
        }
        return true;
    }
    let bvh = EdgeBvh::build(EdgeBox::from_ring(ring));
    if offset
        .iter()
        .any(|&point| bvh.closer_than(point, thresh_sq))
    {
        return false;
    }
    for i in 0..offset.len() {
        let (Some(a), Some(b)) = (offset.get(i), offset.get((i + 1) % offset.len())) else {
            continue;
        };
        let midpoint = Point2::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
        if bvh.closer_than(midpoint, thresh_sq) {
            return false;
        }
    }
    true
}

pub fn offset_ring(ring: &[Point2], distance: f64) -> Option<Ring> {
    let count = ring.len();
    if count < 3 || !(distance.is_finite() && distance > 0.0) {
        return None;
    }
    let mut offset = Vec::with_capacity(count);
    for i in 0..count {
        let previous = *ring.get((i + count - 1) % count)?;
        let current = *ring.get(i)?;
        let next = *ring.get((i + 1) % count)?;
        let incoming = current.minus(previous);
        let outgoing = next.minus(current);
        let left_in = incoming.left_unit()?;
        let left_out = outgoing.left_unit()?;
        let start_in = current.plus(left_in.scale(distance));
        let start_out = current.plus(left_out.scale(distance));
        offset.push(line_intersection(start_in, incoming, start_out, outgoing)?);
    }
    if !offset.iter().all(|point| point.is_finite()) {
        return None;
    }
    let before = signed_area(ring);
    let after = signed_area(&offset);
    let same_turn = (before > 0.0) == (after > 0.0);
    if !same_turn || ring_self_intersects(&offset) || !keeps_clearance(&offset, ring, distance) {
        return None;
    }
    Some(offset)
}

fn circle_inside_ring(circle: &Circle, ring: &[Point2]) -> bool {
    let thresh = circle.radius - TOLERANCE;
    if thresh <= 0.0 {
        return true;
    }
    let thresh_sq = thresh * thresh;
    if thresh_sq.is_finite() {
        distance_sq_to_ring(circle.center, ring) >= thresh_sq
    } else {
        distance_to_ring(circle.center, ring) >= thresh
    }
}

impl Region {
    pub fn validate(&self) -> Result<(), CncError> {
        let invalid = |reason| CncError::Region { reason };
        if self.outer.len() < 3 {
            return Err(invalid("the outer ring has fewer than three vertices"));
        }
        if !self.outer.iter().all(|point| point.is_finite()) {
            return Err(invalid("the outer ring contains a non-finite vertex"));
        }
        if signed_area(&self.outer) <= 0.0 {
            return Err(invalid("the outer ring must be counter-clockwise"));
        }
        if ring_self_intersects(&self.outer) {
            return Err(invalid("the outer ring crosses itself"));
        }
        for hole in &self.holes {
            match hole {
                Hole::Circle(circle) => {
                    if !(circle.radius.is_finite() && circle.radius > 0.0) {
                        return Err(invalid("a circle hole has no positive radius"));
                    }
                    if !point_in_ring(circle.center, &self.outer) {
                        return Err(invalid("a circle hole is not inside the outer ring"));
                    }
                    if !circle_inside_ring(circle, &self.outer) {
                        return Err(invalid("a circle hole crosses the outer ring"));
                    }
                }
                Hole::Ring(ring) => {
                    if ring.len() < 3 {
                        return Err(invalid("a hole has fewer than three vertices"));
                    }
                    if !ring.iter().all(|point| point.is_finite()) {
                        return Err(invalid("a hole contains a non-finite vertex"));
                    }
                    if signed_area(ring) >= 0.0 {
                        return Err(invalid("a hole must be clockwise"));
                    }
                    if ring_self_intersects(ring) {
                        return Err(invalid("a hole crosses itself"));
                    }
                    let Some(anchor) = ring.first() else {
                        return Err(invalid("a hole is empty"));
                    };
                    if !point_in_ring(*anchor, &self.outer) {
                        return Err(invalid("a hole is not inside the outer ring"));
                    }
                    if rings_cross(&self.outer, ring) {
                        return Err(invalid("a hole crosses the outer ring"));
                    }
                }
            }
        }
        for (index, hole) in self.holes.iter().enumerate() {
            for other in self.holes.iter().skip(index + 1) {
                if holes_overlap(hole, other) {
                    return Err(invalid("two holes overlap"));
                }
            }
        }
        Ok(())
    }

    pub fn contains(&self, point: Point2) -> bool {
        point_in_ring(point, &self.outer) && !self.holes.iter().any(|hole| hole.contains(point))
    }

    pub fn boundary_distance(&self, point: Point2) -> f64 {
        let mut best = distance_to_ring(point, &self.outer);
        for hole in &self.holes {
            best = best.min(hole.boundary_distance(point));
        }
        best
    }

    pub fn offset(&self, distance: f64) -> Option<Vec<PassRing>> {
        let outer = offset_ring(&self.outer, distance)?;
        let mut rings = Vec::with_capacity(self.holes.len() + 1);
        for hole in &self.holes {
            match hole {
                Hole::Circle(circle) => {
                    let grown = Circle::new(circle.center, circle.radius + distance);
                    if !circle_inside_ring(&grown, &outer) {
                        return None;
                    }
                    if rings.iter().any(|ring| match ring {
                        PassRing::Circle(other) => {
                            within_dist(grown.center, other.center, grown.radius + other.radius)
                        }
                        PassRing::Polyline(_) => false,
                    }) {
                        return None;
                    }
                    rings.push(PassRing::Circle(grown));
                }
                Hole::Ring(ring) => {
                    let grown = offset_ring(ring, distance)?;
                    if rings_cross(&outer, &grown) {
                        return None;
                    }
                    rings.push(PassRing::Polyline(grown));
                }
            }
        }
        rings.push(PassRing::Polyline(outer));
        Some(rings)
    }
}

fn holes_overlap(first: &Hole, second: &Hole) -> bool {
    match (first, second) {
        (Hole::Circle(a), Hole::Circle(b)) => within_dist(a.center, b.center, a.radius + b.radius),
        (Hole::Circle(circle), Hole::Ring(ring)) | (Hole::Ring(ring), Hole::Circle(circle)) => {
            if circle.radius < 0.0 || circle.radius.is_nan() {
                return false;
            }
            let r_sq = circle.radius * circle.radius;
            if r_sq.is_finite() {
                distance_sq_to_ring(circle.center, ring) <= r_sq
            } else {
                distance_to_ring(circle.center, ring) <= circle.radius
            }
        }
        (Hole::Ring(a), Hole::Ring(b)) => rings_cross(a, b),
    }
}
