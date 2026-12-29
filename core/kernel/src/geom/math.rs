use crate::geom::error::GeomError;

const ORTHO_EPS: f64 = 1e-9;
const NORM_EPS: f64 = 1e-12;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vec3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl Vec3 {
    pub const ZERO: Self = Self { x: 0.0, y: 0.0, z: 0.0 };
    pub const UNIT_X: Self = Self { x: 1.0, y: 0.0, z: 0.0 };
    pub const UNIT_Y: Self = Self { x: 0.0, y: 1.0, z: 0.0 };
    pub const UNIT_Z: Self = Self { x: 0.0, y: 0.0, z: 1.0 };

    #[must_use]
    pub const fn new(x: f64, y: f64, z: f64) -> Self {
        Self { x, y, z }
    }

    #[must_use]
    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.z.is_finite()
    }

    #[must_use]
    pub fn scale(self, s: f64) -> Self {
        Self { x: self.x * s, y: self.y * s, z: self.z * s }
    }

    #[must_use]
    pub fn dot(self, other: Self) -> f64 {
        self.x * other.x + self.y * other.y + self.z * other.z
    }

    #[must_use]
    pub fn cross(self, other: Self) -> Self {
        Self {
            x: self.y * other.z - self.z * other.y,
            y: self.z * other.x - self.x * other.z,
            z: self.x * other.y - self.y * other.x,
        }
    }

    #[must_use]
    pub fn norm_sq(self) -> f64 {
        self.dot(self)
    }

    #[must_use]
    pub fn norm(self) -> f64 {
        self.norm_sq().sqrt()
    }

    pub fn try_normalize(self) -> Result<Self, GeomError> {
        if !self.is_finite() {
            return Err(GeomError::InvalidAxis);
        }
        let len = self.x.hypot(self.y).hypot(self.z);
        if !len.is_finite() || len <= NORM_EPS {
            return Err(GeomError::InvalidAxis);
        }
        Ok(Self { x: self.x / len, y: self.y / len, z: self.z / len })
    }

    #[must_use]
    pub fn distance_sq(self, other: Self) -> f64 {
        (self - other).norm_sq()
    }

    #[must_use]
    pub fn distance(self, other: Self) -> f64 {
        self.distance_sq(other).sqrt()
    }

    #[must_use]
    pub fn min_components(self, other: Self) -> Self {
        Self {
            x: self.x.min(other.x),
            y: self.y.min(other.y),
            z: self.z.min(other.z),
        }
    }

    #[must_use]
    pub fn max_components(self, other: Self) -> Self {
        Self {
            x: self.x.max(other.x),
            y: self.y.max(other.y),
            z: self.z.max(other.z),
        }
    }

    #[must_use]
    pub fn component(self, axis: usize) -> f64 {
        match axis {
            0 => self.x,
            1 => self.y,
            _ => self.z,
        }
    }

    pub fn orthonormal_basis(normal: Self) -> Result<(Self, Self), GeomError> {
        let n = normal.try_normalize()?;
        let ref_vec = if n.z.abs() < 0.9 { Self::UNIT_Z } else { Self::UNIT_X };
        let u = ref_vec.cross(n).try_normalize()?;
        let v = n.cross(u);
        Ok((u, v))
    }
}

impl std::ops::Add for Vec3 {
    type Output = Self;

    fn add(self, rhs: Self) -> Self {
        Self { x: self.x + rhs.x, y: self.y + rhs.y, z: self.z + rhs.z }
    }
}

impl std::ops::Sub for Vec3 {
    type Output = Self;

    fn sub(self, rhs: Self) -> Self {
        Self { x: self.x - rhs.x, y: self.y - rhs.y, z: self.z - rhs.z }
    }
}

impl std::ops::Neg for Vec3 {
    type Output = Self;

    fn neg(self) -> Self {
        Self { x: -self.x, y: -self.y, z: -self.z }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Aabb3 {
    pub min: Vec3,
    pub max: Vec3,
}

impl Aabb3 {
    pub fn try_new(min: Vec3, max: Vec3) -> Result<Self, GeomError> {
        if !min.is_finite() || !max.is_finite() {
            return Err(GeomError::NonFiniteValue);
        }
        if min.x > max.x || min.y > max.y || min.z > max.z {
            return Err(GeomError::InvertedBounds);
        }
        Ok(Self { min, max })
    }

    pub fn from_points(points: &[Vec3]) -> Result<Self, GeomError> {
        let first = points.first().copied().ok_or(GeomError::EmptyPointSet)?;
        if !first.is_finite() {
            return Err(GeomError::NonFiniteValue);
        }
        let mut min = first;
        let mut max = first;
        for pt in points.iter().copied().skip(1) {
            if !pt.is_finite() {
                return Err(GeomError::NonFiniteValue);
            }
            min = min.min_components(pt);
            max = max.max_components(pt);
        }
        Ok(Self { min, max })
    }

    #[must_use]
    pub fn union(self, other: Self) -> Self {
        Self {
            min: self.min.min_components(other.min),
            max: self.max.max_components(other.max),
        }
    }

    #[must_use]
    pub fn expand_point(self, point: Vec3) -> Self {
        Self {
            min: self.min.min_components(point),
            max: self.max.max_components(point),
        }
    }

    #[must_use]
    pub fn expanded(self, margin: f64) -> Self {
        let pad = Vec3::new(margin, margin, margin);
        Self { min: self.min - pad, max: self.max + pad }
    }

    #[must_use]
    pub fn intersects(self, other: Self) -> bool {
        self.min.x <= other.max.x
            && self.max.x >= other.min.x
            && self.min.y <= other.max.y
            && self.max.y >= other.min.y
            && self.min.z <= other.max.z
            && self.max.z >= other.min.z
    }

    #[must_use]
    pub fn contains_point(self, point: Vec3) -> bool {
        point.x >= self.min.x
            && point.x <= self.max.x
            && point.y >= self.min.y
            && point.y <= self.max.y
            && point.z >= self.min.z
            && point.z <= self.max.z
    }

    #[must_use]
    pub fn center(self) -> Vec3 {
        let sum = self.min + self.max;
        if sum.is_finite() {
            sum.scale(0.5)
        } else {
            self.min.scale(0.5) + self.max.scale(0.5)
        }
    }

    #[must_use]
    pub fn extents(self) -> Vec3 {
        self.max - self.min
    }

    #[must_use]
    pub fn surface_area(self) -> f64 {
        let e = self.extents();
        2.0 * (e.x * e.y + e.y * e.z + e.z * e.x)
    }

    #[must_use]
    pub fn volume(self) -> f64 {
        let e = self.extents();
        e.x * e.y * e.z
    }

    #[must_use]
    pub fn distance_sq_to_point(self, point: Vec3) -> f64 {
        let dx = axis_gap(point.x, self.min.x, self.max.x);
        let dy = axis_gap(point.y, self.min.y, self.max.y);
        let dz = axis_gap(point.z, self.min.z, self.max.z);
        dx * dx + dy * dy + dz * dz
    }

    #[must_use]
    pub fn distance_sq_to_aabb(self, other: Self) -> f64 {
        let dx = interval_gap(self.min.x, self.max.x, other.min.x, other.max.x);
        let dy = interval_gap(self.min.y, self.max.y, other.min.y, other.max.y);
        let dz = interval_gap(self.min.z, self.max.z, other.min.z, other.max.z);
        dx * dx + dy * dy + dz * dz
    }

    #[must_use]
    pub fn ray_intersect(self, origin: Vec3, dir: Vec3, max_t: f64) -> Option<f64> {
        if !origin.is_finite() || !dir.is_finite() || max_t.is_nan() || max_t < 0.0 {
            return None;
        }
        let mut t_min = 0.0_f64;
        let mut t_max = max_t;
        for (o, d, lo, hi) in [
            (origin.x, dir.x, self.min.x, self.max.x),
            (origin.y, dir.y, self.min.y, self.max.y),
            (origin.z, dir.z, self.min.z, self.max.z),
        ] {
            if d.abs() <= NORM_EPS {
                if o < lo || o > hi {
                    return None;
                }
            } else {
                let inv = 1.0 / d;
                let t0 = (lo - o) * inv;
                let t1 = (hi - o) * inv;
                let (near, far) = if t0 <= t1 { (t0, t1) } else { (t1, t0) };
                t_min = t_min.max(near);
                t_max = t_max.min(far);
                if t_min > t_max {
                    return None;
                }
            }
        }
        Some(t_min)
    }

    #[must_use]
    pub fn corners(self) -> [Vec3; 8] {
        [
            Vec3::new(self.min.x, self.min.y, self.min.z),
            Vec3::new(self.max.x, self.min.y, self.min.z),
            Vec3::new(self.min.x, self.max.y, self.min.z),
            Vec3::new(self.max.x, self.max.y, self.min.z),
            Vec3::new(self.min.x, self.min.y, self.max.z),
            Vec3::new(self.max.x, self.min.y, self.max.z),
            Vec3::new(self.min.x, self.max.y, self.max.z),
            Vec3::new(self.max.x, self.max.y, self.max.z),
        ]
    }
}

fn axis_gap(p: f64, lo: f64, hi: f64) -> f64 {
    if p < lo {
        lo - p
    } else if p > hi {
        p - hi
    } else {
        0.0
    }
}

fn interval_gap(a_lo: f64, a_hi: f64, b_lo: f64, b_hi: f64) -> f64 {
    if a_hi < b_lo {
        b_lo - a_hi
    } else if b_hi < a_lo {
        a_lo - b_hi
    } else {
        0.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Transform3 {
    rotation: [Vec3; 3],
    translation: Vec3,
}

impl Transform3 {
    pub const IDENTITY: Self = Self {
        rotation: [Vec3::UNIT_X, Vec3::UNIT_Y, Vec3::UNIT_Z],
        translation: Vec3::ZERO,
    };

    pub fn try_new(rotation: [Vec3; 3], translation: Vec3) -> Result<Self, GeomError> {
        if !translation.is_finite()
            || !rotation[0].is_finite()
            || !rotation[1].is_finite()
            || !rotation[2].is_finite()
        {
            return Err(GeomError::InvalidTransform);
        }
        let r0 = rotation[0];
        let r1 = rotation[1];
        let r2 = rotation[2];
        let ortho_ok = (r0.norm_sq() - 1.0).abs() <= ORTHO_EPS
            && (r1.norm_sq() - 1.0).abs() <= ORTHO_EPS
            && (r2.norm_sq() - 1.0).abs() <= ORTHO_EPS
            && r0.dot(r1).abs() <= ORTHO_EPS
            && r1.dot(r2).abs() <= ORTHO_EPS
            && r2.dot(r0).abs() <= ORTHO_EPS;
        let det = r0.dot(r1.cross(r2));
        if !ortho_ok || (det - 1.0).abs() > ORTHO_EPS {
            return Err(GeomError::InvalidTransform);
        }
        Ok(Self { rotation, translation })
    }

    pub fn from_translation(translation: Vec3) -> Result<Self, GeomError> {
        if !translation.is_finite() {
            return Err(GeomError::NonFiniteValue);
        }
        Ok(Self { rotation: Self::IDENTITY.rotation, translation })
    }

    pub fn from_axis_angle(axis: Vec3, angle_rad: f64, translation: Vec3) -> Result<Self, GeomError> {
        if !angle_rad.is_finite() || !translation.is_finite() {
            return Err(GeomError::NonFiniteValue);
        }
        let k = axis.try_normalize()?;
        let (s, c) = angle_rad.sin_cos();
        let one_c = 1.0 - c;
        let r0 = Vec3::new(
            c + k.x * k.x * one_c,
            k.x * k.y * one_c - k.z * s,
            k.x * k.z * one_c + k.y * s,
        );
        let r1 = Vec3::new(
            k.y * k.x * one_c + k.z * s,
            c + k.y * k.y * one_c,
            k.y * k.z * one_c - k.x * s,
        );
        let r2 = Vec3::new(
            k.z * k.x * one_c - k.y * s,
            k.z * k.y * one_c + k.x * s,
            c + k.z * k.z * one_c,
        );
        Self::try_new([r0, r1, r2], translation)
    }

    #[must_use]
    pub const fn rotation_rows(&self) -> [Vec3; 3] {
        self.rotation
    }

    #[must_use]
    pub const fn translation(&self) -> Vec3 {
        self.translation
    }

    #[must_use]
    pub fn apply_vector(&self, v: Vec3) -> Vec3 {
        Vec3::new(self.rotation[0].dot(v), self.rotation[1].dot(v), self.rotation[2].dot(v))
    }

    #[must_use]
    pub fn apply_point(&self, p: Vec3) -> Vec3 {
        self.apply_vector(p) + self.translation
    }

    #[must_use]
    pub fn apply_aabb(&self, aabb: Aabb3) -> Aabb3 {
        let mid = aabb.center();
        let half = aabb.extents().scale(0.5);
        let c = self.apply_point(mid);
        let r0 = self.rotation[0];
        let r1 = self.rotation[1];
        let r2 = self.rotation[2];
        let ext = Vec3::new(
            r0.x.abs() * half.x + r0.y.abs() * half.y + r0.z.abs() * half.z,
            r1.x.abs() * half.x + r1.y.abs() * half.y + r1.z.abs() * half.z,
            r2.x.abs() * half.x + r2.y.abs() * half.y + r2.z.abs() * half.z,
        );
        Aabb3 { min: c - ext, max: c + ext }
    }

    #[must_use]
    pub fn compose(&self, rhs: &Self) -> Self {
        let col0 = Vec3::new(rhs.rotation[0].x, rhs.rotation[1].x, rhs.rotation[2].x);
        let col1 = Vec3::new(rhs.rotation[0].y, rhs.rotation[1].y, rhs.rotation[2].y);
        let col2 = Vec3::new(rhs.rotation[0].z, rhs.rotation[1].z, rhs.rotation[2].z);
        let r0 = Vec3::new(self.rotation[0].dot(col0), self.rotation[0].dot(col1), self.rotation[0].dot(col2));
        let r1 = Vec3::new(self.rotation[1].dot(col0), self.rotation[1].dot(col1), self.rotation[1].dot(col2));
        let r2 = Vec3::new(self.rotation[2].dot(col0), self.rotation[2].dot(col1), self.rotation[2].dot(col2));
        Self { rotation: [r0, r1, r2], translation: self.apply_point(rhs.translation) }
    }

    #[must_use]
    pub fn inverse(&self) -> Self {
        let r0 = Vec3::new(self.rotation[0].x, self.rotation[1].x, self.rotation[2].x);
        let r1 = Vec3::new(self.rotation[0].y, self.rotation[1].y, self.rotation[2].y);
        let r2 = Vec3::new(self.rotation[0].z, self.rotation[1].z, self.rotation[2].z);
        let inv_rot = [r0, r1, r2];
        let inv_t = Vec3::new(
            -r0.dot(self.translation),
            -r1.dot(self.translation),
            -r2.dot(self.translation),
        );
        Self { rotation: inv_rot, translation: inv_t }
    }

    #[must_use]
    pub fn rotate_diag_inertia(&self, diag: Vec3) -> Vec3 {
        let r0 = self.rotation[0];
        let r1 = self.rotation[1];
        let r2 = self.rotation[2];
        Vec3::new(
            r0.x * r0.x * diag.x + r0.y * r0.y * diag.y + r0.z * r0.z * diag.z,
            r1.x * r1.x * diag.x + r1.y * r1.y * diag.y + r1.z * r1.z * diag.z,
            r2.x * r2.x * diag.x + r2.y * r2.y * diag.y + r2.z * r2.z * diag.z,
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vec2 {
    pub x: f64,
    pub y: f64,
}

impl Vec2 {
    pub const ZERO: Self = Self { x: 0.0, y: 0.0 };

    #[must_use]
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    #[must_use]
    pub fn scale(self, s: f64) -> Self {
        Self { x: self.x * s, y: self.y * s }
    }

    #[must_use]
    pub fn dot(self, other: Self) -> f64 {
        self.x * other.x + self.y * other.y
    }

    #[must_use]
    pub fn len(self) -> f64 {
        self.x.hypot(self.y)
    }

    #[must_use]
    pub fn dist(self, other: Self) -> f64 {
        (self - other).len()
    }
}

impl std::ops::Add for Vec2 {
    type Output = Self;

    fn add(self, rhs: Self) -> Self {
        Self { x: self.x + rhs.x, y: self.y + rhs.y }
    }
}

impl std::ops::Sub for Vec2 {
    type Output = Self;

    fn sub(self, rhs: Self) -> Self {
        Self { x: self.x - rhs.x, y: self.y - rhs.y }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Aabb2 {
    pub min: Vec2,
    pub max: Vec2,
}

impl Aabb2 {
    #[must_use]
    pub const fn empty() -> Self {
        Self {
            min: Vec2::new(f64::INFINITY, f64::INFINITY),
            max: Vec2::new(f64::NEG_INFINITY, f64::NEG_INFINITY),
        }
    }

    pub fn include(&mut self, pt: Vec2) {
        self.min.x = self.min.x.min(pt.x);
        self.min.y = self.min.y.min(pt.y);
        self.max.x = self.max.x.max(pt.x);
        self.max.y = self.max.y.max(pt.y);
    }

    #[must_use]
    pub fn overlaps(self, other: Self) -> bool {
        self.min.x <= other.max.x
            && self.max.x >= other.min.x
            && self.min.y <= other.max.y
            && self.max.y >= other.min.y
    }

    #[must_use]
    pub fn contains_pt(self, pt: Vec2) -> bool {
        pt.x >= self.min.x && pt.x <= self.max.x && pt.y >= self.min.y && pt.y <= self.max.y
    }

    #[must_use]
    pub fn width(self) -> f64 {
        (self.max.x - self.min.x).max(0.0)
    }

    #[must_use]
    pub fn height(self) -> f64 {
        (self.max.y - self.min.y).max(0.0)
    }
}
