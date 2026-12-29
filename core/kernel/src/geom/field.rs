use std::f64::consts::TAU;

use crate::geom::math::{Transform3, Vec3};

const DEFAULT_NORMAL_EPS: f64 = 1e-5;
const DEFAULT_RAY_EPS: f64 = 1e-5;
const PROJECT_TOL: f64 = 1e-12;
const SEG_EPS_SQ: f64 = 1e-24;

pub trait ScalarField3 {
    fn eval(&self, p: Vec3) -> f64;
}

pub trait VectorField3 {
    fn eval(&self, p: Vec3) -> Vec3;
}

pub trait Sdf: ScalarField3 {
    fn distance(&self, p: Vec3) -> f64 {
        self.eval(p)
    }

    fn normal(&self, p: Vec3, eps: f64) -> Vec3 {
        let h = if eps.is_finite() && eps > 0.0 { eps } else { DEFAULT_NORMAL_EPS };
        let k0 = Vec3::new(1.0, -1.0, -1.0);
        let k1 = Vec3::new(-1.0, -1.0, 1.0);
        let k2 = Vec3::new(-1.0, 1.0, -1.0);
        let k3 = Vec3::new(1.0, 1.0, 1.0);
        let grad = k0.scale(self.distance(p + k0.scale(h)))
            + k1.scale(self.distance(p + k1.scale(h)))
            + k2.scale(self.distance(p + k2.scale(h)))
            + k3.scale(self.distance(p + k3.scale(h)));
        grad.try_normalize().unwrap_or(Vec3::UNIT_Z)
    }

    fn project_point(&self, p: Vec3, steps: usize, eps: f64) -> Vec3 {
        let mut cur = p;
        for _ in 0..steps {
            let d = self.distance(cur);
            if !d.is_finite() || d.abs() <= PROJECT_TOL {
                break;
            }
            let next = cur - self.normal(cur, eps).scale(d);
            if !next.is_finite() {
                break;
            }
            cur = next;
        }
        cur
    }

    fn raymarch(
        &self,
        origin: Vec3,
        dir: Vec3,
        max_t: f64,
        eps: f64,
        max_steps: usize,
    ) -> Option<f64> {
        if !origin.is_finite() || !dir.is_finite() || !max_t.is_finite() || max_t < 0.0 {
            return None;
        }
        let tol = if eps.is_finite() && eps > 0.0 { eps } else { DEFAULT_RAY_EPS };
        let mut t = 0.0_f64;
        for _ in 0..max_steps {
            let d = self.distance(origin + dir.scale(t));
            if !d.is_finite() {
                return None;
            }
            if d <= tol {
                return Some(t);
            }
            t += d;
            if t > max_t {
                return None;
            }
        }
        None
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SphereSdf {
    pub center: Vec3,
    pub radius: f64,
}

impl ScalarField3 for SphereSdf {
    fn eval(&self, p: Vec3) -> f64 {
        p.distance(self.center) - self.radius
    }
}

impl Sdf for SphereSdf {}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoxSdf {
    pub center: Vec3,
    pub half_extents: Vec3,
}

impl ScalarField3 for BoxSdf {
    fn eval(&self, p: Vec3) -> f64 {
        let d = p - self.center;
        let q = Vec3::new(
            d.x.abs() - self.half_extents.x,
            d.y.abs() - self.half_extents.y,
            d.z.abs() - self.half_extents.z,
        );
        Vec3::new(q.x.max(0.0), q.y.max(0.0), q.z.max(0.0)).norm() + q.x.max(q.y).max(q.z).min(0.0)
    }
}

impl Sdf for BoxSdf {}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CapsuleSdf {
    pub a: Vec3,
    pub b: Vec3,
    pub radius: f64,
}

impl ScalarField3 for CapsuleSdf {
    fn eval(&self, p: Vec3) -> f64 {
        let pa = p - self.a;
        let ba = self.b - self.a;
        let ba_sq = ba.norm_sq();
        let h = if ba_sq <= SEG_EPS_SQ { 0.0 } else { (pa.dot(ba) / ba_sq).clamp(0.0, 1.0) };
        (pa - ba.scale(h)).norm() - self.radius
    }
}

impl Sdf for CapsuleSdf {}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlaneSdf {
    pub origin: Vec3,
    pub normal: Vec3,
}

impl ScalarField3 for PlaneSdf {
    fn eval(&self, p: Vec3) -> f64 {
        (p - self.origin).dot(self.normal.try_normalize().unwrap_or(Vec3::UNIT_Z))
    }
}

impl Sdf for PlaneSdf {}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CylinderSdf {
    pub center: Vec3,
    pub radius: f64,
    pub half_height: f64,
}

impl ScalarField3 for CylinderSdf {
    fn eval(&self, p: Vec3) -> f64 {
        let d = p - self.center;
        let r = d.x.hypot(d.y) - self.radius;
        let z = d.z.abs() - self.half_height;
        r.max(0.0).hypot(z.max(0.0)) + r.max(z).min(0.0)
    }
}

impl Sdf for CylinderSdf {}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TorusSdf {
    pub center: Vec3,
    pub major_radius: f64,
    pub minor_radius: f64,
}

impl ScalarField3 for TorusSdf {
    fn eval(&self, p: Vec3) -> f64 {
        let d = p - self.center;
        (d.x.hypot(d.y) - self.major_radius).hypot(d.z) - self.minor_radius
    }
}

impl Sdf for TorusSdf {}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GyroidSdf {
    pub period: f64,
    pub wall_half_thickness: f64,
}

impl ScalarField3 for GyroidSdf {
    fn eval(&self, p: Vec3) -> f64 {
        if !self.period.is_finite() || self.period <= 0.0 {
            return f64::NAN;
        }
        let k = TAU / self.period;
        let (x, y, z) = (p.x * k, p.y * k, p.z * k);
        let g = x.sin() * y.cos() + y.sin() * z.cos() + z.sin() * x.cos();
        g.abs() / k - self.wall_half_thickness
    }
}

impl Sdf for GyroidSdf {}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SdfUnion<A, B> {
    pub a: A,
    pub b: B,
}

impl<A: ScalarField3, B: ScalarField3> ScalarField3 for SdfUnion<A, B> {
    fn eval(&self, p: Vec3) -> f64 {
        self.a.eval(p).min(self.b.eval(p))
    }
}

impl<A: Sdf, B: Sdf> Sdf for SdfUnion<A, B> {}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SdfIntersect<A, B> {
    pub a: A,
    pub b: B,
}

impl<A: ScalarField3, B: ScalarField3> ScalarField3 for SdfIntersect<A, B> {
    fn eval(&self, p: Vec3) -> f64 {
        self.a.eval(p).max(self.b.eval(p))
    }
}

impl<A: Sdf, B: Sdf> Sdf for SdfIntersect<A, B> {}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SdfSubtract<A, B> {
    pub a: A,
    pub b: B,
}

impl<A: ScalarField3, B: ScalarField3> ScalarField3 for SdfSubtract<A, B> {
    fn eval(&self, p: Vec3) -> f64 {
        self.a.eval(p).max(-self.b.eval(p))
    }
}

impl<A: Sdf, B: Sdf> Sdf for SdfSubtract<A, B> {}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SdfSmoothUnion<A, B> {
    pub a: A,
    pub b: B,
    pub k: f64,
}

impl<A: ScalarField3, B: ScalarField3> ScalarField3 for SdfSmoothUnion<A, B> {
    fn eval(&self, p: Vec3) -> f64 {
        let a = self.a.eval(p);
        let b = self.b.eval(p);
        if !self.k.is_finite() || self.k <= 0.0 {
            return a.min(b);
        }
        let h = (0.5 + 0.5 * (b - a) / self.k).clamp(0.0, 1.0);
        b * (1.0 - h) + a * h - self.k * h * (1.0 - h)
    }
}

impl<A: Sdf, B: Sdf> Sdf for SdfSmoothUnion<A, B> {}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SdfOffset<A> {
    pub inner: A,
    pub offset: f64,
}

impl<A: ScalarField3> ScalarField3 for SdfOffset<A> {
    fn eval(&self, p: Vec3) -> f64 {
        self.inner.eval(p) - self.offset
    }
}

impl<A: Sdf> Sdf for SdfOffset<A> {}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SdfShell<A> {
    pub inner: A,
    pub half_thickness: f64,
}

impl<A: ScalarField3> ScalarField3 for SdfShell<A> {
    fn eval(&self, p: Vec3) -> f64 {
        self.inner.eval(p).abs() - self.half_thickness
    }
}

impl<A: Sdf> Sdf for SdfShell<A> {}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SdfTransform<A> {
    pub inner: A,
    pub inv_transform: Transform3,
}

impl<A> SdfTransform<A> {
    #[must_use]
    pub fn from_transform(inner: A, transform: &Transform3) -> Self {
        Self { inner, inv_transform: transform.inverse() }
    }
}

impl<A: ScalarField3> ScalarField3 for SdfTransform<A> {
    fn eval(&self, p: Vec3) -> f64 {
        self.inner.eval(self.inv_transform.apply_point(p))
    }
}

impl<A: Sdf> Sdf for SdfTransform<A> {}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SdfScale<A> {
    pub inner: A,
    pub scale: f64,
}

impl<A: ScalarField3> ScalarField3 for SdfScale<A> {
    fn eval(&self, p: Vec3) -> f64 {
        if !self.scale.is_finite() || self.scale <= 0.0 {
            return f64::NAN;
        }
        self.inner.eval(p.scale(1.0 / self.scale)) * self.scale
    }
}

impl<A: Sdf> Sdf for SdfScale<A> {}

#[cfg(test)]
mod tests {
    use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, TAU};

    use super::{
        BoxSdf, CapsuleSdf, CylinderSdf, GyroidSdf, PlaneSdf, ScalarField3, Sdf, SdfIntersect,
        SdfOffset, SdfScale, SdfShell, SdfSmoothUnion, SdfSubtract, SdfTransform, SdfUnion,
        SphereSdf, TorusSdf,
    };
    use crate::geom::math::{Transform3, Vec3};

    const fn v(x: f64, y: f64, z: f64) -> Vec3 {
        Vec3::new(x, y, z)
    }

    fn near(actual: f64, expected: f64, tol: f64) {
        assert!((actual - expected).abs() <= tol);
    }

    fn vnear(actual: Vec3, expected: Vec3, tol: f64) {
        assert!(actual.distance(expected) <= tol);
    }

    #[test]
    fn primitives_distance_and_normal() {
        let sp = SphereSdf { center: v(1.0, -2.0, 3.0), radius: 2.5 };
        near(sp.distance(v(1.0, -2.0, 3.0)), -2.5, 1e-12);
        near(sp.distance(v(3.5, -2.0, 3.0)), 0.0, 1e-12);
        near(sp.distance(v(5.5, -2.0, 3.0)), 2.0, 1e-12);
        vnear(sp.normal(v(3.5, -2.0, 3.0), 1e-5), Vec3::UNIT_X, 1e-9);
        vnear(sp.normal(v(1.0, -4.5, 3.0), 1e-5), -Vec3::UNIT_Y, 1e-9);

        let bx = BoxSdf { center: Vec3::ZERO, half_extents: v(2.0, 3.0, 4.0) };
        near(bx.distance(v(2.0, 0.0, 0.0)), 0.0, 1e-12);
        near(bx.distance(v(3.5, 1.0, -2.0)), 1.5, 1e-12);
        near(bx.distance(v(3.0, 4.0, 5.0)), 3.0_f64.sqrt(), 1e-12);
        near(bx.distance(v(1.5, 0.0, 0.0)), -0.5, 1e-12);
        vnear(bx.normal(v(2.0, 0.0, 0.0), 1e-5), Vec3::UNIT_X, 1e-9);
        vnear(bx.normal(v(0.0, 0.0, -4.0), 1e-5), -Vec3::UNIT_Z, 1e-9);

        let cap = CapsuleSdf { a: v(0.0, 0.0, -1.0), b: v(0.0, 0.0, 1.0), radius: 0.5 };
        near(cap.distance(v(1.5, 0.0, 0.0)), 1.0, 1e-12);
        near(cap.distance(v(0.0, 0.0, 2.0)), 0.5, 1e-12);
        near(cap.distance(Vec3::ZERO), -0.5, 1e-12);
        vnear(cap.normal(v(0.5, 0.0, 0.0), 1e-5), Vec3::UNIT_X, 1e-9);
        vnear(cap.normal(v(0.0, 0.0, 1.5), 1e-5), Vec3::UNIT_Z, 1e-9);
        let degen = CapsuleSdf { a: v(1.0, 2.0, 3.0), b: v(1.0, 2.0, 3.0), radius: 1.0 };
        near(degen.distance(v(1.0, 4.0, 3.0)), 1.0, 1e-12);

        let pl = PlaneSdf { origin: v(0.0, 0.0, 2.0), normal: v(0.0, 0.0, 3.0) };
        near(pl.distance(v(4.0, -5.0, 2.0)), 0.0, 1e-12);
        near(pl.distance(v(0.0, 0.0, 5.0)), 3.0, 1e-12);
        near(pl.distance(v(0.0, 0.0, 0.5)), -1.5, 1e-12);
        vnear(pl.normal(v(1.0, 2.0, 2.0), 1e-5), Vec3::UNIT_Z, 1e-9);

        let cyl = CylinderSdf { center: Vec3::ZERO, radius: 1.0, half_height: 2.0 };
        near(cyl.distance(v(2.0, 0.0, 0.0)), 1.0, 1e-12);
        near(cyl.distance(v(0.0, 0.0, 3.5)), 1.5, 1e-12);
        near(cyl.distance(v(2.0, 0.0, 3.0)), 2.0_f64.sqrt(), 1e-12);
        near(cyl.distance(v(0.0, 0.0, 1.8)), -0.2, 1e-12);
        near(cyl.distance(v(0.9, 0.0, 0.0)), -0.1, 1e-12);
        vnear(cyl.normal(v(1.0, 0.0, 0.0), 1e-5), Vec3::UNIT_X, 1e-9);
        vnear(cyl.normal(v(0.0, 0.0, 2.0), 1e-5), Vec3::UNIT_Z, 1e-9);

        let tor = TorusSdf { center: Vec3::ZERO, major_radius: 3.0, minor_radius: 1.0 };
        near(tor.distance(v(4.0, 0.0, 0.0)), 0.0, 1e-12);
        near(tor.distance(v(2.0, 0.0, 0.0)), 0.0, 1e-12);
        near(tor.distance(v(3.0, 0.0, 1.0)), 0.0, 1e-12);
        near(tor.distance(v(3.0, 0.0, 0.0)), -1.0, 1e-12);
        near(tor.distance(Vec3::ZERO), 2.0, 1e-12);
        vnear(tor.normal(v(4.0, 0.0, 0.0), 1e-5), Vec3::UNIT_X, 1e-9);
        vnear(tor.normal(v(3.0, 0.0, 1.0), 1e-5), Vec3::UNIT_Z, 1e-9);
    }

    #[test]
    fn csg_and_transforms() {
        let a = SphereSdf { center: v(-0.5, 0.0, 0.0), radius: 1.0 };
        let b = SphereSdf { center: v(0.5, 0.0, 0.0), radius: 1.0 };
        let (u, i, s) = (SdfUnion { a, b }, SdfIntersect { a, b }, SdfSubtract { a, b });
        let su = SdfSmoothUnion { a, b, k: 0.4 };
        for p in [v(-1.0, 0.0, 0.0), Vec3::ZERO, v(0.0, 1.0, 0.0), v(1.0, 0.0, 0.0), v(3.0, 0.0, 0.0)] {
            let (da, db) = (a.eval(p), b.eval(p));
            near(u.eval(p), da.min(db), 1e-12);
            near(i.eval(p), da.max(db), 1e-12);
            near(s.eval(p), da.max(-db), 1e-12);
        }
        let seam = v(0.0, 1.0, 0.0);
        assert!(su.eval(seam) < u.eval(seam));
        near(su.eval(seam), a.eval(seam) - 0.1, 1e-12);
        near(su.eval(v(-3.0, 0.0, 0.0)), u.eval(v(-3.0, 0.0, 0.0)), 1e-12);
        let (pl, pm, pr) = (v(-0.2 - 1e-5, 0.0, 0.0), v(-0.2, 0.0, 0.0), v(-0.2 + 1e-5, 0.0, 0.0));
        near((su.eval(pm) - su.eval(pl)) / 1e-5, (su.eval(pr) - su.eval(pm)) / 1e-5, 1e-3);

        let sp = SphereSdf { center: Vec3::ZERO, radius: 1.0 };
        near(SdfOffset { inner: sp, offset: 0.25 }.distance(v(1.25, 0.0, 0.0)), 0.0, 1e-12);
        let sh = SdfShell { inner: sp, half_thickness: 0.1 };
        near(sh.distance(v(1.1, 0.0, 0.0)), 0.0, 1e-12);
        near(sh.distance(v(0.9, 0.0, 0.0)), 0.0, 1e-12);
        near(sh.distance(v(1.0, 0.0, 0.0)), -0.1, 1e-12);
        let sc = SdfScale { inner: sp, scale: 2.0 };
        near(sc.distance(v(2.0, 0.0, 0.0)), 0.0, 1e-12);
        near(sc.distance(v(4.0, 0.0, 0.0)), 2.0, 1e-12);

        let tf_res = Transform3::from_axis_angle(Vec3::UNIT_Z, FRAC_PI_2, v(3.0, 0.0, 0.0));
        assert!(tf_res.is_ok());
        if let Ok(tf) = tf_res {
            let bx = BoxSdf { center: Vec3::ZERO, half_extents: v(2.0, 1.0, 1.0) };
            let t_bx = SdfTransform::from_transform(bx, &tf);
            near(t_bx.distance(v(3.0, 2.0, 0.0)), 0.0, 1e-12);
            near(t_bx.distance(v(4.0, 0.0, 0.0)), 0.0, 1e-12);
            vnear(t_bx.normal(v(3.0, 2.0, 0.0), 1e-5), Vec3::UNIT_Y, 1e-9);
        }
    }

    #[test]
    fn gyroid_symmetry_and_wall_bounds() {
        let (period, half_t) = (10.0, 0.25);
        let k = TAU / period;
        let g = GyroidSdf { period, wall_half_thickness: half_t };
        let upper = 1.5 / k - half_t;
        near(g.eval(Vec3::ZERO), -half_t, 1e-12);
        near(g.eval(v(FRAC_PI_4 / k, FRAC_PI_4 / k, FRAC_PI_4 / k)), upper, 1e-12);
        let p = v(1.3, -2.1, 0.7);
        near(g.eval(p), g.eval(v(p.y, p.z, p.x)), 1e-12);
        near(g.eval(p), g.eval(-p), 1e-12);
        near(g.eval(p), g.eval(p + v(period, -period, period)), 1e-12);
        near(g.eval(p), g.eval(p + v(period * 0.5, period * 0.5, period * 0.5)), 1e-12);
        for ix in 0..5_u8 {
            for iy in 0..5_u8 {
                for iz in 0..5_u8 {
                    let d = g.eval(v(f64::from(ix) * 2.1, f64::from(iy) * 2.1, f64::from(iz) * 2.1));
                    assert!(d >= -half_t - 1e-12 && d <= upper + 1e-12);
                }
            }
        }
    }

    #[test]
    fn project_and_raymarch() {
        let s = SphereSdf { center: v(1.0, 2.0, -1.0), radius: 1.5 };
        let b = BoxSdf { center: Vec3::ZERO, half_extents: v(1.0, 2.0, 1.5) };
        let cyl = CylinderSdf { center: Vec3::ZERO, radius: 1.0, half_height: 2.0 };
        let tor = TorusSdf { center: Vec3::ZERO, major_radius: 2.5, minor_radius: 0.6 };
        let blend = SdfSmoothUnion { a: s, b, k: 0.5 };
        let start = v(4.0, 5.0, 3.0);
        assert!(s.distance(s.project_point(start, 16, 1e-5)).abs() < 1e-6);
        assert!(b.distance(b.project_point(start, 16, 1e-5)).abs() < 1e-6);
        assert!(cyl.distance(cyl.project_point(start, 16, 1e-5)).abs() < 1e-6);
        assert!(tor.distance(tor.project_point(start, 16, 1e-5)).abs() < 1e-6);
        assert!(blend.distance(blend.project_point(start, 24, 1e-5)).abs() < 1e-6);
        assert!(s.distance(s.project_point(v(1.2, 2.1, -1.0), 16, 1e-5)).abs() < 1e-6);

        let sp = SphereSdf { center: Vec3::ZERO, radius: 1.5 };
        let sp_hit = sp.raymarch(v(5.0, 0.0, 0.0), -Vec3::UNIT_X, 10.0, 1e-6, 64);
        assert!(sp_hit.is_some());
        if let Some(t) = sp_hit {
            near(t, 3.5, 1e-5);
        }
        assert!(sp.raymarch(v(5.0, 2.0, 0.0), -Vec3::UNIT_X, 10.0, 1e-6, 64).is_none());
        assert!(sp.raymarch(v(5.0, 0.0, 0.0), -Vec3::UNIT_X, 2.0, 1e-6, 64).is_none());

        let bx = BoxSdf { center: Vec3::ZERO, half_extents: v(1.0, 2.0, 1.0) };
        let bx_hit = bx.raymarch(v(0.0, 6.0, 0.0), -Vec3::UNIT_Y, 12.0, 1e-6, 64);
        assert!(bx_hit.is_some());
        if let Some(t) = bx_hit {
            near(t, 4.0, 1e-5);
        }
        assert!(bx.raymarch(v(3.0, 6.0, 0.0), -Vec3::UNIT_Y, 12.0, 1e-6, 64).is_none());
    }
}
