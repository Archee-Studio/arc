use crate::solid::{Edge, Pose, V3};

const NEAR: f64 = 1e-6;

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
