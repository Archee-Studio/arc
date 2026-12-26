use std::ops::{Add, Mul, Neg, Sub};

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct V3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl V3 {
    pub const X: Self = Self::new(1.0, 0.0, 0.0);
    pub const Y: Self = Self::new(0.0, 1.0, 0.0);
    pub const Z: Self = Self::new(0.0, 0.0, 1.0);

    #[must_use]
    pub const fn new(x: f64, y: f64, z: f64) -> Self {
        Self { x, y, z }
    }

    #[must_use]
    pub fn dot(self, other: Self) -> f64 {
        self.x
            .mul_add(other.x, self.y.mul_add(other.y, self.z * other.z))
    }

    #[must_use]
    pub fn cross(self, other: Self) -> Self {
        Self::new(
            self.y.mul_add(other.z, -(self.z * other.y)),
            self.z.mul_add(other.x, -(self.x * other.z)),
            self.x.mul_add(other.y, -(self.y * other.x)),
        )
    }

    #[must_use]
    pub fn size(self) -> f64 {
        self.dot(self).sqrt()
    }

    #[must_use]
    pub fn unit(self) -> Self {
        let size = self.size();
        if size > 0.0 {
            self * (1.0 / size)
        } else {
            Self::X
        }
    }

    #[must_use]
    pub fn normal(self) -> Self {
        let other = if self.x.abs() < 0.6 * self.size() {
            Self::X
        } else {
            Self::Y
        };
        self.cross(other).unit()
    }

    #[must_use]
    pub fn mix(self, other: Self, t: f64) -> Self {
        self + (other - self) * t
    }
}

impl Add for V3 {
    type Output = Self;
    fn add(self, other: Self) -> Self {
        Self::new(self.x + other.x, self.y + other.y, self.z + other.z)
    }
}

impl Sub for V3 {
    type Output = Self;
    fn sub(self, other: Self) -> Self {
        Self::new(self.x - other.x, self.y - other.y, self.z - other.z)
    }
}

impl Mul<f64> for V3 {
    type Output = Self;
    fn mul(self, scale: f64) -> Self {
        Self::new(self.x * scale, self.y * scale, self.z * scale)
    }
}

impl Neg for V3 {
    type Output = Self;
    fn neg(self) -> Self {
        self * -1.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pose {
    pub at: V3,
    pub x: V3,
    pub y: V3,
    pub z: V3,
}

impl Default for Pose {
    fn default() -> Self {
        Self {
            at: V3::default(),
            x: V3::X,
            y: V3::Y,
            z: V3::Z,
        }
    }
}

impl Pose {
    #[must_use]
    pub fn new(at: V3, x: V3, y: V3) -> Self {
        Self {
            at,
            x,
            y,
            z: x.cross(y),
        }
    }

    #[must_use]
    pub fn turn(&self, v: V3) -> V3 {
        self.x * v.x + self.y * v.y + self.z * v.z
    }

    #[must_use]
    pub fn apply(&self, p: V3) -> V3 {
        self.at + self.turn(p)
    }

    #[must_use]
    pub fn unturn(&self, v: V3) -> V3 {
        V3::new(self.x.dot(v), self.y.dot(v), self.z.dot(v))
    }

    #[must_use]
    pub fn undo(&self, p: V3) -> V3 {
        self.unturn(p - self.at)
    }

    #[must_use]
    pub fn then(&self, inner: &Self) -> Self {
        Self {
            at: self.apply(inner.at),
            x: self.turn(inner.x),
            y: self.turn(inner.y),
            z: self.turn(inner.z),
        }
    }

    #[must_use]
    pub fn inverse(&self) -> Self {
        Self {
            at: self.undo(V3::default()),
            x: self.unturn(V3::X),
            y: self.unturn(V3::Y),
            z: self.unturn(V3::Z),
        }
    }

    #[must_use]
    pub fn about_x(angle: f64) -> Self {
        let (sin, cos) = angle.sin_cos();
        Self::new(V3::default(), V3::X, V3::new(0.0, cos, sin))
    }

    #[must_use]
    pub fn shift(at: V3) -> Self {
        Self {
            at,
            ..Self::default()
        }
    }

    #[must_use]
    pub fn same(&self, other: &Self, near: f64) -> bool {
        (self.at - other.at).size() < near
            && (self.x - other.x).size() < 1e-6
            && (self.y - other.y).size() < 1e-6
    }
}

#[derive(Clone, Copy, Debug)]
pub struct RayInv {
    pub inv: V3,
    pub par: [bool; 3],
}

impl RayInv {
    #[must_use]
    pub fn new(way: V3) -> Self {
        let px = way.x.abs() < 1e-12;
        let py = way.y.abs() < 1e-12;
        let pz = way.z.abs() < 1e-12;
        Self {
            inv: V3::new(
                if px { 0.0 } else { 1.0 / way.x },
                if py { 0.0 } else { 1.0 / way.y },
                if pz { 0.0 } else { 1.0 / way.z },
            ),
            par: [px, py, pz],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Box3 {
    pub low: V3,
    pub high: V3,
}

impl Box3 {
    #[must_use]
    pub fn around(points: impl IntoIterator<Item = V3>) -> Option<Self> {
        points.into_iter().fold(None, |found: Option<Self>, p| {
            Some(found.map_or(Self { low: p, high: p }, |b| Self {
                low: V3::new(b.low.x.min(p.x), b.low.y.min(p.y), b.low.z.min(p.z)),
                high: V3::new(b.high.x.max(p.x), b.high.y.max(p.y), b.high.z.max(p.z)),
            }))
        })
    }

    #[must_use]
    pub fn corners(&self) -> [V3; 8] {
        let (a, b) = (self.low, self.high);
        [
            a,
            V3::new(b.x, a.y, a.z),
            V3::new(a.x, b.y, a.z),
            V3::new(b.x, b.y, a.z),
            V3::new(a.x, a.y, b.z),
            V3::new(b.x, a.y, b.z),
            V3::new(a.x, b.y, b.z),
            b,
        ]
    }

    #[must_use]
    pub fn moved(&self, pose: &Pose) -> Self {
        let mid = self.middle();
        let half = (self.high - self.low) * 0.5;
        let c = pose.apply(mid);
        let ex = pose.x.x.abs().mul_add(
            half.x,
            pose.y.x.abs().mul_add(half.y, pose.z.x.abs() * half.z),
        );
        let ey = pose.x.y.abs().mul_add(
            half.x,
            pose.y.y.abs().mul_add(half.y, pose.z.y.abs() * half.z),
        );
        let ez = pose.x.z.abs().mul_add(
            half.x,
            pose.y.z.abs().mul_add(half.y, pose.z.z.abs() * half.z),
        );
        let ext = V3::new(ex, ey, ez);
        Self {
            low: c - ext,
            high: c + ext,
        }
    }

    #[must_use]
    pub fn joined(&self, other: &Self) -> Self {
        Self::around([self.low, self.high, other.low, other.high]).unwrap_or(*self)
    }

    #[must_use]
    pub fn meets(&self, other: &Self, gap: f64) -> bool {
        self.low.x <= other.high.x + gap
            && other.low.x <= self.high.x + gap
            && self.low.y <= other.high.y + gap
            && other.low.y <= self.high.y + gap
            && self.low.z <= other.high.z + gap
            && other.low.z <= self.high.z + gap
    }

    #[must_use]
    pub fn holds(&self, p: V3, gap: f64) -> bool {
        self.meets(&Self { low: p, high: p }, gap)
    }

    #[must_use]
    pub fn overlap(&self, other: &Self, gap: f64) -> Option<Self> {
        let low = V3::new(
            self.low.x.max(other.low.x) - gap,
            self.low.y.max(other.low.y) - gap,
            self.low.z.max(other.low.z) - gap,
        );
        let high = V3::new(
            self.high.x.min(other.high.x) + gap,
            self.high.y.min(other.high.y) + gap,
            self.high.z.min(other.high.z) + gap,
        );
        (low.x <= high.x && low.y <= high.y && low.z <= high.z).then_some(Self { low, high })
    }

    #[must_use]
    pub fn hit_span(&self, from: V3, ray: &RayInv) -> Option<(f64, f64)> {
        if !from.x.is_finite()
            || !from.y.is_finite()
            || !from.z.is_finite()
            || (!ray.par[0] && !ray.inv.x.is_finite())
            || (!ray.par[1] && !ray.inv.y.is_finite())
            || (!ray.par[2] && !ray.inv.z.is_finite())
        {
            return None;
        }
        let mut near = f64::NEG_INFINITY;
        let mut far = f64::INFINITY;
        if ray.par[0] {
            if from.x < self.low.x - 1e-9 || from.x > self.high.x + 1e-9 {
                return None;
            }
        } else {
            let a = (self.low.x - from.x) * ray.inv.x;
            let b = (self.high.x - from.x) * ray.inv.x;
            near = near.max(a.min(b));
            far = far.min(a.max(b));
        }
        if ray.par[1] {
            if from.y < self.low.y - 1e-9 || from.y > self.high.y + 1e-9 {
                return None;
            }
        } else {
            let a = (self.low.y - from.y) * ray.inv.y;
            let b = (self.high.y - from.y) * ray.inv.y;
            near = near.max(a.min(b));
            far = far.min(a.max(b));
        }
        if ray.par[2] {
            if from.z < self.low.z - 1e-9 || from.z > self.high.z + 1e-9 {
                return None;
            }
        } else {
            let a = (self.low.z - from.z) * ray.inv.z;
            let b = (self.high.z - from.z) * ray.inv.z;
            near = near.max(a.min(b));
            far = far.min(a.max(b));
        }
        (near <= far + 1e-9).then_some((near, far))
    }

    #[must_use]
    pub fn hit(&self, from: V3, way: V3) -> bool {
        self.hit_span(from, &RayInv::new(way)).is_some()
    }

    #[must_use]
    pub fn middle(&self) -> V3 {
        self.low.mix(self.high, 0.5)
    }

    #[must_use]
    pub fn size(&self) -> V3 {
        self.high - self.low
    }
}

#[cfg(test)]
#[path = "vector.test.rs"]
mod tests;
