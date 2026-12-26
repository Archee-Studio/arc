#[must_use]
pub fn dot3(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0].mul_add(b[0], a[1].mul_add(b[1], a[2] * b[2]))
}

#[must_use]
pub fn cross3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1].mul_add(b[2], -(a[2] * b[1])),
        a[2].mul_add(b[0], -(a[0] * b[2])),
        a[0].mul_add(b[1], -(a[1] * b[0])),
    ]
}

#[must_use]
pub fn add3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

#[must_use]
pub fn sub3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

#[must_use]
pub fn scale3(v: [f64; 3], s: f64) -> [f64; 3] {
    [v[0] * s, v[1] * s, v[2] * s]
}

#[must_use]
pub fn norm3(v: [f64; 3]) -> f64 {
    dot3(v, v).sqrt()
}

#[must_use]
pub fn normalize3(v: [f64; 3]) -> Option<[f64; 3]> {
    let n = norm3(v);
    (n.is_finite() && n > 1e-15).then(|| scale3(v, 1.0 / n))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mat3 {
    pub rows: [[f64; 3]; 3],
}

impl Default for Mat3 {
    fn default() -> Self {
        Self::identity()
    }
}

impl Mat3 {
    #[must_use]
    pub const fn identity() -> Self {
        Self {
            rows: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        }
    }

    #[must_use]
    pub const fn from_rows(rows: [[f64; 3]; 3]) -> Self {
        Self { rows }
    }

    #[must_use]
    pub fn from_axis_angle(axis: [f64; 3], angle: f64) -> Self {
        let Some(u) = normalize3(axis) else {
            return Self::identity();
        };
        Self::from_unit_axis_angle(u, angle)
    }

    pub(super) fn from_unit_axis_angle(u: [f64; 3], angle: f64) -> Self {
        if !angle.is_finite() || angle.abs() < 1e-15 {
            return Self::identity();
        }
        let (s, c) = angle.sin_cos();
        let t = 1.0 - c;
        let [ux, uy, uz] = u;
        Self {
            rows: [
                [
                    t.mul_add(ux * ux, c),
                    t.mul_add(ux * uy, -(s * uz)),
                    t.mul_add(ux * uz, s * uy),
                ],
                [
                    t.mul_add(ux * uy, s * uz),
                    t.mul_add(uy * uy, c),
                    t.mul_add(uy * uz, -(s * ux)),
                ],
                [
                    t.mul_add(ux * uz, -(s * uy)),
                    t.mul_add(uy * uz, s * ux),
                    t.mul_add(uz * uz, c),
                ],
            ],
        }
    }

    #[must_use]
    pub const fn transpose(&self) -> Self {
        let r = self.rows;
        Self {
            rows: [
                [r[0][0], r[1][0], r[2][0]],
                [r[0][1], r[1][1], r[2][1]],
                [r[0][2], r[1][2], r[2][2]],
            ],
        }
    }

    #[must_use]
    pub fn mul(&self, rhs: &Self) -> Self {
        let a = self.rows;
        let b = rhs.transpose().rows;
        Self {
            rows: [
                [dot3(a[0], b[0]), dot3(a[0], b[1]), dot3(a[0], b[2])],
                [dot3(a[1], b[0]), dot3(a[1], b[1]), dot3(a[1], b[2])],
                [dot3(a[2], b[0]), dot3(a[2], b[1]), dot3(a[2], b[2])],
            ],
        }
    }

    #[must_use]
    pub fn mul_vec(&self, v: [f64; 3]) -> [f64; 3] {
        let r = self.rows;
        [dot3(r[0], v), dot3(r[1], v), dot3(r[2], v)]
    }

    #[must_use]
    pub fn col(&self, idx: usize) -> [f64; 3] {
        let r = self.rows;
        match idx {
            0 => [r[0][0], r[1][0], r[2][0]],
            1 => [r[0][1], r[1][1], r[2][1]],
            _ => [r[0][2], r[1][2], r[2][2]],
        }
    }

    #[must_use]
    pub fn trace(&self) -> f64 {
        self.rows[0][0] + self.rows[1][1] + self.rows[2][2]
    }

    #[must_use]
    pub fn det(&self) -> f64 {
        let r = self.rows;
        r[0][0] * r[1][1].mul_add(r[2][2], -(r[1][2] * r[2][1]))
            - r[0][1] * r[1][0].mul_add(r[2][2], -(r[1][2] * r[2][0]))
            + r[0][2] * r[1][0].mul_add(r[2][1], -(r[1][1] * r[2][0]))
    }

    #[must_use]
    pub fn is_proper_rotation(&self, tol: f64) -> bool {
        let prod = self.transpose().mul(self);
        let id = Self::identity().rows;
        let ortho = prod
            .rows
            .iter()
            .zip(&id)
            .all(|(ra, rb)| ra.iter().zip(rb).all(|(a, b)| (a - b).abs() <= tol));
        ortho && (self.det() - 1.0).abs() <= tol
    }

    #[must_use]
    pub fn to_rpy(&self) -> [f64; 3] {
        let r = self.rows;
        let sp = (-r[2][0]).clamp(-1.0, 1.0);
        let pitch = sp.asin();
        if pitch.cos().abs() > 1e-10 {
            let roll = r[2][1].atan2(r[2][2]);
            let yaw = r[1][0].atan2(r[0][0]);
            [roll, pitch, yaw]
        } else {
            let roll = (-r[1][2]).atan2(r[1][1]);
            [roll, pitch, 0.0]
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quat {
    pub w: f64,
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl Default for Quat {
    fn default() -> Self {
        Self::identity()
    }
}

impl Quat {
    #[must_use]
    pub const fn identity() -> Self {
        Self {
            w: 1.0,
            x: 0.0,
            y: 0.0,
            z: 0.0,
        }
    }

    #[must_use]
    pub const fn new(w: f64, x: f64, y: f64, z: f64) -> Self {
        Self { w, x, y, z }
    }

    #[must_use]
    pub fn from_axis_angle(axis: [f64; 3], angle: f64) -> Self {
        let Some(u) = normalize3(axis) else {
            return Self::identity();
        };
        if !angle.is_finite() {
            return Self::identity();
        }
        let (s, c) = (0.5 * angle).sin_cos();
        Self::new(c, u[0] * s, u[1] * s, u[2] * s).normalized()
    }

    #[must_use]
    pub fn dot(&self, rhs: &Self) -> f64 {
        self.w.mul_add(
            rhs.w,
            self.x.mul_add(rhs.x, self.y.mul_add(rhs.y, self.z * rhs.z)),
        )
    }

    #[must_use]
    pub fn norm(&self) -> f64 {
        self.dot(self).sqrt()
    }

    #[must_use]
    pub fn normalized(&self) -> Self {
        let n = self.norm();
        if n.is_finite() && n > 1e-15 {
            let inv = 1.0 / n;
            Self::new(self.w * inv, self.x * inv, self.y * inv, self.z * inv)
        } else {
            Self::identity()
        }
    }

    #[must_use]
    pub fn conjugate(&self) -> Self {
        Self::new(self.w, -self.x, -self.y, -self.z)
    }

    #[must_use]
    pub fn mul(&self, rhs: &Self) -> Self {
        Self {
            w: self.w.mul_add(
                rhs.w,
                (-self.x).mul_add(rhs.x, (-self.y).mul_add(rhs.y, -(self.z * rhs.z))),
            ),
            x: self.w.mul_add(
                rhs.x,
                self.x
                    .mul_add(rhs.w, self.y.mul_add(rhs.z, -(self.z * rhs.y))),
            ),
            y: self.w.mul_add(
                rhs.y,
                (-self.x).mul_add(rhs.z, self.y.mul_add(rhs.w, self.z * rhs.x)),
            ),
            z: self.w.mul_add(
                rhs.z,
                self.x
                    .mul_add(rhs.y, (-self.y).mul_add(rhs.x, self.z * rhs.w)),
            ),
        }
    }

    #[must_use]
    pub fn to_mat3(&self) -> Mat3 {
        let q = self.normalized();
        let (xx, yy, zz) = (q.x * q.x, q.y * q.y, q.z * q.z);
        let (xy, xz, yz) = (q.x * q.y, q.x * q.z, q.y * q.z);
        let (wx, wy, wz) = (q.w * q.x, q.w * q.y, q.w * q.z);
        Mat3 {
            rows: [
                [1.0 - 2.0 * (yy + zz), 2.0 * (xy - wz), 2.0 * (xz + wy)],
                [2.0 * (xy + wz), 1.0 - 2.0 * (xx + zz), 2.0 * (yz - wx)],
                [2.0 * (xz - wy), 2.0 * (yz + wx), 1.0 - 2.0 * (xx + yy)],
            ],
        }
    }

    #[must_use]
    pub fn from_mat3(m: &Mat3) -> Self {
        let r = m.rows;
        let tr = r[0][0] + r[1][1] + r[2][2];
        let q = if tr > 0.0 {
            let s = (tr + 1.0).sqrt() * 2.0;
            Self::new(
                0.25 * s,
                (r[2][1] - r[1][2]) / s,
                (r[0][2] - r[2][0]) / s,
                (r[1][0] - r[0][1]) / s,
            )
        } else if r[0][0] > r[1][1] && r[0][0] > r[2][2] {
            let s = (1.0 + r[0][0] - r[1][1] - r[2][2]).sqrt() * 2.0;
            Self::new(
                (r[2][1] - r[1][2]) / s,
                0.25 * s,
                (r[0][1] + r[1][0]) / s,
                (r[0][2] + r[2][0]) / s,
            )
        } else if r[1][1] > r[2][2] {
            let s = (1.0 + r[1][1] - r[0][0] - r[2][2]).sqrt() * 2.0;
            Self::new(
                (r[0][2] - r[2][0]) / s,
                (r[0][1] + r[1][0]) / s,
                0.25 * s,
                (r[1][2] + r[2][1]) / s,
            )
        } else {
            let s = (1.0 + r[2][2] - r[0][0] - r[1][1]).sqrt() * 2.0;
            Self::new(
                (r[1][0] - r[0][1]) / s,
                (r[0][2] + r[2][0]) / s,
                (r[1][2] + r[2][1]) / s,
                0.25 * s,
            )
        };
        q.normalized()
    }

    #[must_use]
    pub fn slerp(&self, other: &Self, t: f64) -> Self {
        let a = self.normalized();
        let mut b = other.normalized();
        let mut d = a.dot(&b);
        if d < 0.0 {
            b = Self::new(-b.w, -b.x, -b.y, -b.z);
            d = -d;
        }
        if d > 0.999_999 {
            let w0 = 1.0 - t;
            return Self::new(
                w0.mul_add(a.w, t * b.w),
                w0.mul_add(a.x, t * b.x),
                w0.mul_add(a.y, t * b.y),
                w0.mul_add(a.z, t * b.z),
            )
            .normalized();
        }
        let theta = d.clamp(-1.0, 1.0).acos();
        let sin_theta = theta.sin();
        let w0 = ((1.0 - t) * theta).sin() / sin_theta;
        let w1 = (t * theta).sin() / sin_theta;
        Self::new(
            w0.mul_add(a.w, w1 * b.w),
            w0.mul_add(a.x, w1 * b.x),
            w0.mul_add(a.y, w1 * b.y),
            w0.mul_add(a.z, w1 * b.z),
        )
        .normalized()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Se3 {
    pub rot: Mat3,
    pub pos: [f64; 3],
}

impl Default for Se3 {
    fn default() -> Self {
        Self::identity()
    }
}

impl Se3 {
    #[must_use]
    pub const fn identity() -> Self {
        Self {
            rot: Mat3::identity(),
            pos: [0.0, 0.0, 0.0],
        }
    }

    #[must_use]
    pub const fn from_translation(pos: [f64; 3]) -> Self {
        Self {
            rot: Mat3::identity(),
            pos,
        }
    }

    #[must_use]
    pub fn from_axis_angle(axis: [f64; 3], angle: f64, pos: [f64; 3]) -> Self {
        Self {
            rot: Mat3::from_axis_angle(axis, angle),
            pos,
        }
    }

    #[must_use]
    pub fn compose(&self, rhs: &Self) -> Self {
        Self {
            rot: self.rot.mul(&rhs.rot),
            pos: add3(self.pos, self.rot.mul_vec(rhs.pos)),
        }
    }

    #[must_use]
    pub fn inverse(&self) -> Self {
        let rt = self.rot.transpose();
        Self {
            rot: rt,
            pos: scale3(rt.mul_vec(self.pos), -1.0),
        }
    }

    #[must_use]
    pub fn transform_point(&self, p: [f64; 3]) -> [f64; 3] {
        add3(self.pos, self.rot.mul_vec(p))
    }

    #[must_use]
    pub fn transform_vec(&self, v: [f64; 3]) -> [f64; 3] {
        self.rot.mul_vec(v)
    }
}
