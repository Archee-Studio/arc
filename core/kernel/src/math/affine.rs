use crate::math::error::MathError;
use crate::math::interval::Interval;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NoiseGen {
    next_id: u32,
}

impl NoiseGen {
    #[must_use]
    pub const fn new() -> Self {
        Self { next_id: 1 }
    }

    pub fn next_id(&mut self) -> Result<u32, MathError> {
        let id = self.next_id;
        self.next_id = id.checked_add(1).ok_or(MathError::NoiseIdOverflow)?;
        Ok(id)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Affine {
    center: f64,
    terms: Vec<(u32, f64)>,
    err: f64,
}

fn two_sum(a: f64, b: f64) -> (f64, f64) {
    let s = a + b;
    if !s.is_finite() {
        return (s, 0.0);
    }
    let bb = s - a;
    let e = (a - (s - bb)) + (b - bb);
    (s, e)
}

fn mul_err_bound(a: f64, b: f64) -> f64 {
    let p = a * b;
    let up = p.next_up();
    let dn = p.next_down();
    (up - dn).max(0.0)
}

fn push_term(out: &mut Vec<(u32, f64)>, id: u32, coeff: f64) {
    if coeff != 0.0 {
        out.push((id, coeff));
    }
}

impl Affine {
    pub fn constant(value: f64) -> Result<Self, MathError> {
        if !value.is_finite() {
            return Err(MathError::NonFinite);
        }
        Ok(Self {
            center: value,
            terms: Vec::new(),
            err: 0.0,
        })
    }

    pub fn symbol(center: f64, radius: f64, id: u32) -> Result<Self, MathError> {
        if !center.is_finite() || !radius.is_finite() || radius < 0.0 {
            return Err(MathError::NonFinite);
        }
        let mut terms = Vec::new();
        push_term(&mut terms, id, radius);
        Ok(Self {
            center,
            terms,
            err: 0.0,
        })
    }

    pub fn from_interval(iv: Interval, id: u32) -> Result<Self, MathError> {
        if !iv.lo().is_finite() || !iv.hi().is_finite() {
            return Err(MathError::NonFinite);
        }
        let center = iv.midpoint();
        let radius = if iv.lo() == iv.hi() {
            0.0
        } else {
            iv.radius()
        };
        Self::symbol(center, radius, id)
    }

    #[must_use]
    pub const fn center(&self) -> f64 {
        self.center
    }

    #[must_use]
    pub fn noise_radius(&self) -> f64 {
        let mut rad = 0.0_f64;
        for &(_, coeff) in &self.terms {
            rad = (rad + coeff.abs()).next_up();
        }
        rad
    }

    #[must_use]
    pub fn total_radius(&self) -> f64 {
        let nr = self.noise_radius();
        if self.err == 0.0 {
            nr
        } else {
            (nr + self.err).next_up()
        }
    }

    #[must_use]
    pub fn to_interval(&self) -> Interval {
        let rad = self.total_radius();
        if !self.center.is_finite() || !rad.is_finite() {
            return Interval::new(f64::NEG_INFINITY, f64::INFINITY).unwrap_or(Interval::ZERO);
        }
        if rad == 0.0 {
            Interval::point(self.center).unwrap_or(Interval::ZERO)
        } else {
            let lo = (self.center - rad).next_down();
            let hi = (self.center + rad).next_up();
            Interval::new(lo, hi)
                .unwrap_or_else(|_| Interval::new(f64::NEG_INFINITY, f64::INFINITY).unwrap_or(Interval::ZERO))
        }
    }

    #[must_use]
    pub fn terms(&self) -> &[(u32, f64)] {
        &self.terms
    }

    #[must_use]
    pub fn neg(&self) -> Self {
        let mut terms = Vec::with_capacity(self.terms.len());
        for &(id, coeff) in &self.terms {
            terms.push((id, -coeff));
        }
        Self {
            center: -self.center,
            terms,
            err: self.err,
        }
    }

    #[must_use]
    pub fn add(&self, rhs: &Self) -> Self {
        self.combine(rhs, 1.0)
    }

    #[must_use]
    pub fn sub(&self, rhs: &Self) -> Self {
        self.combine(rhs, -1.0)
    }

    fn combine(&self, rhs: &Self, sign: f64) -> Self {
        let (center, c_err) = two_sum(self.center, sign * rhs.center);
        let mut err = self.err + rhs.err;
        if err != 0.0 {
            err = err.next_up();
        }
        if c_err != 0.0 {
            err = (err + c_err.abs()).next_up();
        }

        let mut terms = Vec::with_capacity(self.terms.len() + rhs.terms.len());
        let mut i = 0usize;
        let mut j = 0usize;
        loop {
            match (self.terms.get(i), rhs.terms.get(j)) {
                (Some(&(id_a, ca)), Some(&(id_b, cb))) => {
                    if id_a < id_b {
                        push_term(&mut terms, id_a, ca);
                        i = i.saturating_add(1);
                    } else if id_b < id_a {
                        push_term(&mut terms, id_b, sign * cb);
                        j = j.saturating_add(1);
                    } else {
                        let (sum, t_err) = two_sum(ca, sign * cb);
                        push_term(&mut terms, id_a, sum);
                        if t_err != 0.0 {
                            err = (err + t_err.abs()).next_up();
                        }
                        i = i.saturating_add(1);
                        j = j.saturating_add(1);
                    }
                }
                (Some(&(id_a, ca)), None) => {
                    push_term(&mut terms, id_a, ca);
                    i = i.saturating_add(1);
                }
                (None, Some(&(id_b, cb))) => {
                    push_term(&mut terms, id_b, sign * cb);
                    j = j.saturating_add(1);
                }
                (None, None) => break,
            }
        }
        Self { center, terms, err }
    }

    pub fn scale(&self, k: f64) -> Result<Self, MathError> {
        if !k.is_finite() {
            return Err(MathError::NonFinite);
        }
        if k == 0.0 {
            return Self::constant(0.0);
        }
        let mut err = (self.err * k.abs()).next_up();
        err = (err + mul_err_bound(self.center, k)).next_up();
        let mut terms = Vec::with_capacity(self.terms.len());
        for &(id, coeff) in &self.terms {
            let scaled = coeff * k;
            if !scaled.is_finite() {
                return Err(MathError::NonFinite);
            }
            err = (err + mul_err_bound(coeff, k)).next_up();
            push_term(&mut terms, id, scaled);
        }
        let center = self.center * k;
        if !center.is_finite() || !err.is_finite() {
            return Err(MathError::NonFinite);
        }
        Ok(Self {
            center,
            terms,
            err,
        })
    }

    pub fn mul(&self, rhs: &Self) -> Result<Self, MathError> {
        let a_rad = self.total_radius();
        let b_rad = rhs.total_radius();
        let nonlinear = (a_rad * b_rad).next_up();
        let lin_a = rhs.scale(self.center)?;
        let lin_b = self.scale(rhs.center)?;
        let mut combined = lin_a.add(&lin_b);
        let (center, c_err) = two_sum(self.center * rhs.center, 0.0);
        combined.center = center;
        let round_err = mul_err_bound(self.center, rhs.center);
        let base_err = (self.err * rhs.center.abs() + rhs.err * self.center.abs()).next_up();
        let extra = (nonlinear + round_err + c_err.abs() + base_err).next_up();
        combined.err = (combined.err + extra).next_up();
        if !combined.center.is_finite() || !combined.err.is_finite() {
            return Err(MathError::NonFinite);
        }
        Ok(combined)
    }

    pub fn div(&self, rhs: &Self) -> Result<Self, MathError> {
        let iv_b = rhs.to_interval();
        if iv_b.contains(0.0) {
            return Err(MathError::DivisionByZero);
        }
        let inv_iv = Interval::point(1.0)?.try_div(iv_b)?;
        let inv_mid = inv_iv.midpoint();
        let inv_rad = inv_iv.radius();
        let inv_approx = Self {
            center: inv_mid,
            terms: Vec::new(),
            err: inv_rad,
        };
        let a_iv = self.to_interval();
        let exact_iv = a_iv.try_div(iv_b)?;
        let raw = self.mul(&inv_approx)?;
        let raw_iv = raw.to_interval();
        if raw_iv.contains_interval(exact_iv) {
            Ok(raw)
        } else {
            let hull = raw_iv.hull(exact_iv);
            Ok(Self {
                center: hull.midpoint(),
                terms: Vec::new(),
                err: hull.radius(),
            })
        }
    }
}
