use arc_solid::{Edge, Pose, V3};

const NEAR: f64 = 1e-6;

#[derive(Clone, Debug, PartialEq)]
pub struct BsplinePatch {
    pub u_degree: usize,
    pub v_degree: usize,
    pub u_knots: Vec<f64>,
    pub u_mults: Vec<usize>,
    pub v_knots: Vec<f64>,
    pub v_mults: Vec<usize>,
    pub control_points: Vec<Vec<V3>>,
    pub closed_v: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RingWrap {
    Open,
    Closed,
}

impl BsplinePatch {
    #[must_use]
    pub fn from_rings(rings: &[Vec<V3>], wrap: RingWrap) -> Option<Self> {
        let closed_v = matches!(wrap, RingWrap::Closed);
        let u_count = rings.len();
        let v_count = rings.first()?.len();
        if u_count < 2 || v_count < 3 || rings.iter().any(|r| r.len() != v_count) {
            return None;
        }
        let u_degree = 3.min(u_count - 1);
        let v_degree = 1;
        let (u_knots, u_mults) = clamped_knots(u_count, u_degree);
        let mut control_points: Vec<Vec<V3>> = Vec::with_capacity(u_count);
        for ring in rings {
            let mut row = ring.clone();
            if closed_v && let Some(first) = ring.first().copied() {
                row.push(first);
            }
            control_points.push(row);
        }
        let v_ctrl = control_points.first()?.len();
        let (v_knots, v_mults) = clamped_knots(v_ctrl, v_degree);
        Some(Self {
            u_degree,
            v_degree,
            u_knots,
            u_mults,
            v_knots,
            v_mults,
            control_points,
            closed_v,
        })
    }
}

fn clamped_knots(ctrl_count: usize, degree: usize) -> (Vec<f64>, Vec<usize>) {
    let internal = ctrl_count.saturating_sub(degree + 1);
    let unique = internal + 2;
    let denom = f64::from(u32::try_from(unique - 1).unwrap_or(1));
    let mut knots = Vec::with_capacity(unique);
    let mut mults = Vec::with_capacity(unique);
    for idx in 0..unique {
        let t = f64::from(u32::try_from(idx).unwrap_or(0)) / denom;
        knots.push(t);
        mults.push(if idx == 0 || idx + 1 == unique {
            degree + 1
        } else {
            1
        });
    }
    (knots, mults)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Surface {
    Plane {
        at: V3,
        normal: V3,
    },
    Cylinder {
        at: V3,
        axis: V3,
        radius: f64,
    },
    Cone {
        at: V3,
        axis: V3,
        radius: f64,
        slope: f64,
    },
    Sphere {
        at: V3,
        radius: f64,
    },
    Torus {
        at: V3,
        axis: V3,
        major: f64,
        minor: f64,
    },
}

fn line(a: V3, b: V3, p: V3) -> f64 {
    (p - a).cross(b).size()
}

impl Surface {
    pub(crate) fn turned(edge: &Edge, pose: &Pose) -> Self {
        let ((x0, r0), (x1, r1)) = (edge.a, edge.b);
        let on = |x: f64| pose.apply(V3::X * x);
        if let Some(round) = edge.round() {
            let (x, major) = round.center;
            return if major.abs() < NEAR {
                Self::Sphere {
                    at: on(x),
                    radius: round.radius,
                }
            } else {
                Self::Torus {
                    at: on(x),
                    axis: pose.x,
                    major,
                    minor: round.radius,
                }
            };
        }
        if (x1 - x0).abs() < NEAR {
            return Self::Plane {
                at: on(x0),
                normal: pose.x,
            };
        }
        if (r1 - r0).abs() < NEAR {
            return Self::Cylinder {
                at: on(x0),
                axis: pose.x,
                radius: r0,
            };
        }
        Self::Cone {
            at: on(x0),
            axis: pose.x,
            radius: r0,
            slope: (r1 - r0) / (x1 - x0),
        }
    }

    pub(crate) fn pushed(edge: &Edge, pose: &Pose) -> Self {
        if let Some(round) = edge.round() {
            return Self::Cylinder {
                at: pose.apply(V3::new(0.0, round.center.0, round.center.1)),
                axis: pose.x,
                radius: round.radius,
            };
        }
        let (dy, dz) = (edge.b.0 - edge.a.0, edge.b.1 - edge.a.1);
        Self::Plane {
            at: pose.apply(V3::new(0.0, edge.a.0, edge.a.1)),
            normal: pose.turn(V3::new(0.0, dz, -dy).unit()),
        }
    }

    pub(crate) fn shift(&mut self, offset: V3) {
        let at = match self {
            Self::Plane { at, .. }
            | Self::Cylinder { at, .. }
            | Self::Cone { at, .. }
            | Self::Sphere { at, .. }
            | Self::Torus { at, .. } => at,
        };
        *at = *at + offset;
    }

    pub(crate) fn same(&self, other: &Self) -> bool {
        let close = |a: f64, b: f64| (a - b).abs() < NEAR;
        let along = |a: V3, b: V3| a.cross(b).size() < NEAR;
        match (self, other) {
            (Self::Plane { at, normal }, Self::Plane { at: b, normal: n }) => {
                along(*normal, *n) && normal.dot(*b - *at).abs() < NEAR
            }
            (
                Self::Cylinder { at, axis, radius },
                Self::Cylinder {
                    at: b,
                    axis: n,
                    radius: r,
                },
            ) => along(*axis, *n) && close(*radius, *r) && line(*at, *axis, *b) < NEAR,
            (
                Self::Cone {
                    at,
                    axis,
                    radius,
                    slope,
                },
                Self::Cone {
                    at: b,
                    axis: n,
                    radius: r,
                    slope: s,
                },
            ) => {
                let turn = axis.dot(*n).signum();
                along(*axis, *n)
                    && line(*at, *axis, *b) < NEAR
                    && close(*slope, s * turn)
                    && close(slope.mul_add(axis.dot(*b - *at), *radius), *r)
            }
            (Self::Sphere { at, radius }, Self::Sphere { at: b, radius: r }) => {
                (*at - *b).size() < NEAR && close(*radius, *r)
            }
            (
                Self::Torus {
                    at,
                    axis,
                    major,
                    minor,
                },
                Self::Torus {
                    at: b,
                    axis: n,
                    major: m,
                    minor: r,
                },
            ) => {
                (*at - *b).size() < NEAR
                    && along(*axis, *n)
                    && close(*major, *m)
                    && close(*minor, *r)
            }
            _ => false,
        }
    }
}
