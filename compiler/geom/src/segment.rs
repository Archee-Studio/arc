use crate::EPSILON;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

impl Point {
    #[must_use]
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    #[must_use]
    pub(crate) fn distance_sq(self, other: Self) -> f64 {
        let dx = self.x - other.x;
        let dy = self.y - other.y;
        dx.mul_add(dx, dy * dy)
    }

    #[must_use]
    pub fn distance(self, other: Self) -> f64 {
        let dx = self.x - other.x;
        let dy = self.y - other.y;
        let max = dx.abs().max(dy.abs());
        if max == 0.0 {
            0.0
        } else if max > 1e-150 && max < 1e150 {
            dx.mul_add(dx, dy * dy).sqrt()
        } else {
            dx.hypot(dy)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Segment {
    pub a: Point,
    pub b: Point,
}

impl Segment {
    #[must_use]
    pub const fn new(a: Point, b: Point) -> Self {
        Self { a, b }
    }

    #[must_use]
    pub fn length(self) -> f64 {
        self.a.distance(self.b)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hit {
    pub point: Point,
    pub t: f64,
    pub u: f64,
}

fn finite_point(point: Point) -> bool {
    point.x.is_finite() && point.y.is_finite()
}

#[must_use]
pub fn segment_intersection(p: Segment, q: Segment) -> Option<Hit> {
    if !finite_point(p.a) || !finite_point(p.b) || !finite_point(q.a) || !finite_point(q.b) {
        return None;
    }
    if p.a.x.max(p.b.x) + EPSILON < q.a.x.min(q.b.x)
        || q.a.x.max(q.b.x) + EPSILON < p.a.x.min(p.b.x)
        || p.a.y.max(p.b.y) + EPSILON < q.a.y.min(q.b.y)
        || q.a.y.max(q.b.y) + EPSILON < p.a.y.min(p.b.y)
    {
        return None;
    }
    let rx = p.b.x - p.a.x;
    let ry = p.b.y - p.a.y;
    let sx = q.b.x - q.a.x;
    let sy = q.b.y - q.a.y;
    let r2 = rx.mul_add(rx, ry * ry);
    let s2 = sx.mul_add(sx, sy * sy);
    let (t, u) = if r2 > 1e-150 && r2 < 1e150 && s2 > 1e-150 && s2 < 1e150 {
        let cross = rx * sy - ry * sx;
        let eps2 = EPSILON * EPSILON;
        if !cross.is_finite() || cross * cross <= eps2 * r2 * s2 {
            return None;
        }
        let qpx = q.a.x - p.a.x;
        let qpy = q.a.y - p.a.y;
        let t = (qpx * sy - qpy * sx) / cross;
        let u = (qpx * ry - qpy * rx) / cross;
        if !t.is_finite() || !u.is_finite() {
            return None;
        }
        if t < 0.0 && t * t * r2 > eps2 {
            return None;
        }
        if t > 1.0 && (t - 1.0) * (t - 1.0) * r2 > eps2 {
            return None;
        }
        if u < 0.0 && u * u * s2 > eps2 {
            return None;
        }
        if u > 1.0 && (u - 1.0) * (u - 1.0) * s2 > eps2 {
            return None;
        }
        (t, u)
    } else {
        let r_len = if r2 > 1e-300 && r2 < 1e300 {
            r2.sqrt()
        } else {
            rx.hypot(ry)
        };
        let s_len = if s2 > 1e-300 && s2 < 1e300 {
            s2.sqrt()
        } else {
            sx.hypot(sy)
        };
        if r_len == 0.0 || s_len == 0.0 || !r_len.is_finite() || !s_len.is_finite() {
            return None;
        }
        let (urx, ury) = (rx / r_len, ry / r_len);
        let (usx, usy) = (sx / s_len, sy / s_len);
        let sin_angle = urx * usy - ury * usx;
        if !sin_angle.is_finite() || sin_angle.abs() <= EPSILON {
            return None;
        }
        let qpx = q.a.x - p.a.x;
        let qpy = q.a.y - p.a.y;
        let t = (qpx * usy - qpy * usx) / (sin_angle * r_len);
        let u = (qpx * ury - qpy * urx) / (sin_angle * s_len);
        let t_slack = EPSILON / r_len.max(EPSILON);
        if !t.is_finite() || t < -t_slack || t > 1.0 + t_slack {
            return None;
        }
        let u_slack = EPSILON / s_len.max(EPSILON);
        if !u.is_finite() || u < -u_slack || u > 1.0 + u_slack {
            return None;
        }
        (t, u)
    };
    let (t, u) = (t.clamp(0.0, 1.0), u.clamp(0.0, 1.0));
    let point = Point::new(p.a.x + t * rx, p.a.y + t * ry);
    if !finite_point(point) {
        return None;
    }
    Some(Hit { point, t, u })
}

pub(crate) fn segment_param(point: Point, segment: Segment) -> f64 {
    let dx = segment.b.x - segment.a.x;
    let dy = segment.b.y - segment.a.y;
    let scale = dx.abs().max(dy.abs());
    if !scale.is_finite() || scale == 0.0 {
        return 0.0;
    }
    let (sdx, sdy) = (dx / scale, dy / scale);
    let (px, py) = (
        (point.x - segment.a.x) / scale,
        (point.y - segment.a.y) / scale,
    );
    let denom = sdx.mul_add(sdx, sdy * sdy);
    if !denom.is_finite() || denom == 0.0 {
        0.0
    } else {
        px.mul_add(sdx, py * sdy) / denom
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[must_use]
pub(crate) fn point_segment_distance_sq(point: Point, segment: Segment) -> f64 {
    let dx = segment.b.x - segment.a.x;
    let dy = segment.b.y - segment.a.y;
    let t = segment_param(point, segment).clamp(0.0, 1.0);
    point.distance_sq(Point::new(segment.a.x + t * dx, segment.a.y + t * dy))
}

#[must_use]
pub fn point_segment_distance(point: Point, segment: Segment) -> f64 {
    let dx = segment.b.x - segment.a.x;
    let dy = segment.b.y - segment.a.y;
    let t = segment_param(point, segment).clamp(0.0, 1.0);
    point.distance(Point::new(segment.a.x + t * dx, segment.a.y + t * dy))
}

#[cfg(test)]
#[path = "segment.test.rs"]
mod tests;
