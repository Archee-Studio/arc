use std::f64::consts::TAU;

use crate::body::{Body, Leaf};
use crate::outline::Outline;
use crate::route::{RouteError, RouteResult};
use crate::shape::Shape;
use crate::sweep::{Spine, SpineSeg, SweepProfile, SweepSpec};
use crate::vector::{Box3, Pose, V3};

pub(super) const EPS: f64 = 1e-9;

pub(super) fn point_aabb_dist(p: V3, b: &Box3) -> f64 {
    let dx = (b.low.x - p.x).max(0.0).max(p.x - b.high.x);
    let dy = (b.low.y - p.y).max(0.0).max(p.y - b.high.y);
    let dz = (b.low.z - p.z).max(0.0).max(p.z - b.high.z);
    dx.mul_add(dx, dy.mul_add(dy, dz * dz)).sqrt()
}

fn segment_segment_dist(p1: V3, p2: V3, q1: V3, q2: V3) -> f64 {
    let d1 = p2 - p1;
    let d2 = q2 - q1;
    let r = p1 - q1;
    let a = d1.dot(d1);
    let e = d2.dot(d2);
    let f = d2.dot(r);
    let (s, t) = if a <= EPS && e <= EPS {
        (0.0, 0.0)
    } else if a <= EPS {
        (0.0, (f / e).clamp(0.0, 1.0))
    } else {
        let c = d1.dot(r);
        if e <= EPS {
            ((-c / a).clamp(0.0, 1.0), 0.0)
        } else {
            let b = d1.dot(d2);
            let denom = a.mul_add(e, -(b * b));
            let mut s = if denom > EPS {
                b.mul_add(f, -(c * e)) / denom
            } else {
                0.0
            }
            .clamp(0.0, 1.0);
            let mut t = b.mul_add(s, f) / e;
            if t < 0.0 {
                t = 0.0;
                s = (-c / a).clamp(0.0, 1.0);
            } else if t > 1.0 {
                t = 1.0;
                s = ((b - c) / a).clamp(0.0, 1.0);
            }
            (s, t)
        }
    };
    ((p1 + d1 * s) - (q1 + d2 * t)).size()
}

#[must_use]
pub fn segment_aabb_dist(a: V3, b: V3, box3: &Box3) -> f64 {
    let d = b - a;
    let mut near = 0.0_f64;
    let mut far = 1.0_f64;
    let pairs = [
        (a.x, d.x, box3.low.x, box3.high.x),
        (a.y, d.y, box3.low.y, box3.high.y),
        (a.z, d.z, box3.low.z, box3.high.z),
    ];
    let mut hit = true;
    for (o, dir, lo, hi) in pairs {
        if dir.abs() <= EPS {
            if o < lo || o > hi {
                hit = false;
                break;
            }
        } else {
            let t1 = (lo - o) / dir;
            let t2 = (hi - o) / dir;
            near = near.max(t1.min(t2));
            far = far.min(t1.max(t2));
            if near > far {
                hit = false;
                break;
            }
        }
    }
    if hit {
        return 0.0;
    }
    let mut best = point_aabb_dist(a, box3).min(point_aabb_dist(b, box3));
    for (o, dir, lo, hi) in pairs {
        if dir.abs() > EPS {
            for plane in [lo, hi] {
                let t = (plane - o) / dir;
                if (0.0..=1.0).contains(&t) {
                    best = best.min(point_aabb_dist(a + d * t, box3));
                }
            }
        }
    }
    let c = box3.corners();
    let edges = [
        (0, 1),
        (2, 3),
        (4, 5),
        (6, 7),
        (0, 2),
        (1, 3),
        (4, 6),
        (5, 7),
        (0, 4),
        (1, 5),
        (2, 6),
        (3, 7),
    ];
    for (i, j) in edges {
        if let (Some(&ci), Some(&cj)) = (c.get(i), c.get(j)) {
            best = best.min(segment_segment_dist(a, b, ci, cj));
        }
    }
    best
}

pub(super) fn min_segment_clearance(a: V3, b: V3, obstacles: &[Box3]) -> f64 {
    obstacles
        .iter()
        .map(|obs| segment_aabb_dist(a, b, obs))
        .fold(f64::INFINITY, f64::min)
}

impl RouteResult {
    pub fn to_sweep_spec(
        &self,
        pipe_radius: f64,
        bend_radius: f64,
        sides: usize,
    ) -> Result<SweepSpec, RouteError> {
        if !pipe_radius.is_finite() || pipe_radius <= EPS {
            return Err(RouteError::InvalidRadius);
        }
        if !bend_radius.is_finite() || bend_radius <= pipe_radius {
            return Err(RouteError::InvalidBendRadius);
        }
        let pts = &self.waypoints;
        let Some(&start) = pts.first() else {
            return Err(RouteError::NoPath {
                visited: self.visited,
            });
        };
        if pts.len() < 2 {
            return Err(RouteError::NoPath {
                visited: self.visited,
            });
        }
        let mut segments = Vec::new();
        for i in 1..pts.len() {
            let Some(&b) = pts.get(i) else { continue };
            if i + 1 == pts.len() {
                segments.push(SpineSeg::Line {
                    to: [b.x, b.y, b.z],
                });
                break;
            }
            let (Some(&a), Some(&c)) = (pts.get(i - 1), pts.get(i + 1)) else {
                continue;
            };
            let u = (b - a).unit();
            let v = (c - b).unit();
            let dot = u.dot(v).clamp(-1.0, 1.0);
            let angle = u.cross(v).size().atan2(dot);
            if angle < 1e-4 {
                segments.push(SpineSeg::Line {
                    to: [b.x, b.y, b.z],
                });
                continue;
            }
            let max_reach = 0.45 * (b - a).size().min((c - b).size());
            let desired_reach = bend_radius * (angle * 0.5).tan();
            let reach = desired_reach.min(max_reach);
            let eff_r = reach / (angle * 0.5).tan();
            if eff_r <= pipe_radius * 1.01 {
                segments.push(SpineSeg::Line {
                    to: [b.x, b.y, b.z],
                });
                continue;
            }
            let p0 = b - u * reach;
            let p2 = b + v * reach;
            let axis = u.cross(v).unit();
            let out_way = u.cross(axis);
            let center = p0 - out_way * eff_r;
            let half_bisect = (out_way * (angle * 0.5).cos() + u * (angle * 0.5).sin()).unit();
            let mid = center + half_bisect * eff_r;
            segments.push(SpineSeg::Line {
                to: [p0.x, p0.y, p0.z],
            });
            segments.push(SpineSeg::Arc3 {
                mid: [mid.x, mid.y, mid.z],
                to: [p2.x, p2.y, p2.z],
            });
        }
        Ok(SweepSpec {
            profile: SweepProfile::Circle {
                radius: pipe_radius,
                sides: sides.max(8),
            },
            spine: Spine {
                start: [start.x, start.y, start.z],
                segments,
                closed: false,
            },
            scale_end: 1.0,
            twist_rad: 0.0,
        })
    }

    #[must_use]
    pub fn to_duct_points_m(&self) -> Vec<[f64; 3]> {
        self.waypoints
            .iter()
            .map(|p| [p.x * 1e-3, p.y * 1e-3, p.z * 1e-3])
            .collect()
    }

    pub fn to_body(
        &self,
        path: &str,
        pipe_radius: f64,
        bend_radius: f64,
    ) -> Result<Body, RouteError> {
        if !pipe_radius.is_finite() || pipe_radius <= EPS {
            return Err(RouteError::InvalidRadius);
        }
        if !bend_radius.is_finite() || bend_radius <= pipe_radius {
            return Err(RouteError::InvalidBendRadius);
        }
        let mut leaves = Vec::new();
        let Some(mut from) = self.waypoints.first().copied() else {
            return Err(RouteError::NoPath {
                visited: self.visited,
            });
        };
        for (idx, pair) in self.waypoints.windows(2).enumerate() {
            let [a, b] = *pair else { continue };
            let way = (b - a).unit();
            let after = self.waypoints.get(idx + 2).map(|c| (*c - b).unit());
            let angle = after.map_or(0.0, |next| way.cross(next).size().atan2(way.dot(next)));
            let reach = if angle > 1e-4 {
                let max_r = 0.45
                    * (b - a).size().min(
                        self.waypoints
                            .get(idx + 2)
                            .map_or(f64::INFINITY, |c| (*c - b).size()),
                    );
                (bend_radius * (angle * 0.5).tan()).min(max_r)
            } else {
                0.0
            };
            let to = b - way * reach;
            let len = (to - from).dot(way);
            if len > EPS {
                leaves.push(Leaf::new(
                    format!("{path}.seg{idx}"),
                    Shape::Turn {
                        outline: Outline::polygon(&[
                            (0.0, 0.0),
                            (0.0, pipe_radius),
                            (len, pipe_radius),
                            (len, 0.0),
                        ]),
                        sweep: TAU,
                    },
                    Pose::new(from, way, way.normal()),
                ));
            }
            if let Some(next) = after.filter(|_| angle > 1e-4 && reach > EPS) {
                let eff_bend = reach / (angle * 0.5).tan();
                let axis = way.cross(next).unit();
                let out_way = way.cross(axis);
                leaves.push(Leaf::new(
                    format!("{path}.bend{idx}"),
                    Shape::Turn {
                        outline: Outline::circle(0.0, eff_bend, pipe_radius),
                        sweep: angle,
                    },
                    Pose::new(to - out_way * eff_bend, axis, out_way),
                ));
                from = b + next * reach;
            } else {
                from = b;
            }
        }
        Ok(Body {
            path: path.to_owned(),
            leaves,
        })
    }
}
