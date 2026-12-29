use core::ops::{Add, Mul, Neg, Sub};

use crate::math::error::MathError;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dual {
    pub val: f64,
    pub der: f64,
}

impl Dual {
    #[must_use]
    pub const fn constant(val: f64) -> Self {
        Self { val, der: 0.0 }
    }

    #[must_use]
    pub const fn var(val: f64) -> Self {
        Self { val, der: 1.0 }
    }

    pub fn try_div(self, rhs: Self) -> Result<Self, MathError> {
        if rhs.val == 0.0 {
            return Err(MathError::DivisionByZero);
        }
        let val = self.val / rhs.val;
        let der = (self.der - val * rhs.der) / rhs.val;
        Ok(Self { val, der })
    }

    pub fn pow_int(self, exp: i32) -> Result<Self, MathError> {
        if exp == 0 {
            return Ok(Self::constant(1.0));
        }
        if exp < 0 && self.val == 0.0 {
            return Err(MathError::DivisionByZero);
        }
        let val = self.val.powi(exp);
        let der = if exp < 0 {
            f64::from(exp) * (val / self.val) * self.der
        } else {
            f64::from(exp) * self.val.powi(exp.saturating_sub(1)) * self.der
        };
        Ok(Self { val, der })
    }

    pub fn sqrt(self) -> Result<Self, MathError> {
        if self.val.is_nan() || self.val <= 0.0 {
            return Err(MathError::DomainError { op: "sqrt" });
        }
        let s = self.val.sqrt();
        Ok(Self {
            val: s,
            der: self.der / (2.0 * s),
        })
    }

    #[must_use]
    pub fn sin(self) -> Self {
        Self {
            val: self.val.sin(),
            der: self.val.cos() * self.der,
        }
    }

    #[must_use]
    pub fn cos(self) -> Self {
        Self {
            val: self.val.cos(),
            der: -self.val.sin() * self.der,
        }
    }

    #[must_use]
    pub fn exp(self) -> Self {
        let e = self.val.exp();
        Self {
            val: e,
            der: e * self.der,
        }
    }

    pub fn ln(self) -> Result<Self, MathError> {
        if self.val.is_nan() || self.val <= 0.0 {
            return Err(MathError::DomainError { op: "ln" });
        }
        Ok(Self {
            val: self.val.ln(),
            der: self.der / self.val,
        })
    }
}

impl Neg for Dual {
    type Output = Self;

    fn neg(self) -> Self {
        Self {
            val: -self.val,
            der: -self.der,
        }
    }
}

impl Add for Dual {
    type Output = Self;

    fn add(self, rhs: Self) -> Self {
        Self {
            val: self.val + rhs.val,
            der: self.der + rhs.der,
        }
    }
}

impl Sub for Dual {
    type Output = Self;

    fn sub(self, rhs: Self) -> Self {
        Self {
            val: self.val - rhs.val,
            der: self.der - rhs.der,
        }
    }
}

impl Mul for Dual {
    type Output = Self;

    fn mul(self, rhs: Self) -> Self {
        Self {
            val: self.val * rhs.val,
            der: self.der * rhs.val + self.val * rhs.der,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SparseDual {
    pub val: f64,
    grads: Vec<(u32, f64)>,
}

fn push_nz(out: &mut Vec<(u32, f64)>, id: u32, g: f64) {
    if g != 0.0 {
        out.push((id, g));
    }
}

impl SparseDual {
    #[must_use]
    pub const fn constant(val: f64) -> Self {
        Self {
            val,
            grads: Vec::new(),
        }
    }

    #[must_use]
    pub fn var(id: u32, val: f64) -> Self {
        Self {
            val,
            grads: vec![(id, 1.0)],
        }
    }

    #[must_use]
    pub fn nnz(&self) -> usize {
        self.grads.len()
    }

    #[must_use]
    pub fn entries(&self) -> &[(u32, f64)] {
        &self.grads
    }

    #[must_use]
    pub fn partial(&self, id: u32) -> f64 {
        match self.grads.binary_search_by_key(&id, |&(k, _)| k) {
            Ok(idx) => self.grads.get(idx).map_or(0.0, |&(_, g)| g),
            Err(_idx) => 0.0,
        }
    }

    #[must_use]
    pub fn linear_combine(&self, a: f64, rhs: &Self, b: f64, val: f64) -> Self {
        let mut grads = Vec::with_capacity(self.grads.len() + rhs.grads.len());
        let mut i = 0usize;
        let mut j = 0usize;
        loop {
            match (self.grads.get(i), rhs.grads.get(j)) {
                (Some(&(ia, ga)), Some(&(ib, gb))) => {
                    if ia < ib {
                        push_nz(&mut grads, ia, a * ga);
                        i = i.saturating_add(1);
                    } else if ib < ia {
                        push_nz(&mut grads, ib, b * gb);
                        j = j.saturating_add(1);
                    } else {
                        push_nz(&mut grads, ia, a * ga + b * gb);
                        i = i.saturating_add(1);
                        j = j.saturating_add(1);
                    }
                }
                (Some(&(ia, ga)), None) => {
                    push_nz(&mut grads, ia, a * ga);
                    i = i.saturating_add(1);
                }
                (None, Some(&(ib, gb))) => {
                    push_nz(&mut grads, ib, b * gb);
                    j = j.saturating_add(1);
                }
                (None, None) => break,
            }
        }
        Self { val, grads }
    }

    #[must_use]
    pub fn scale(&self, k: f64, val: f64) -> Self {
        let mut grads = Vec::with_capacity(self.grads.len());
        for &(id, g) in &self.grads {
            push_nz(&mut grads, id, k * g);
        }
        Self { val, grads }
    }

    #[must_use]
    pub fn neg(&self) -> Self {
        self.scale(-1.0, -self.val)
    }

    #[must_use]
    pub fn add(&self, rhs: &Self) -> Self {
        self.linear_combine(1.0, rhs, 1.0, self.val + rhs.val)
    }

    #[must_use]
    pub fn sub(&self, rhs: &Self) -> Self {
        self.linear_combine(1.0, rhs, -1.0, self.val - rhs.val)
    }

    #[must_use]
    pub fn mul(&self, rhs: &Self) -> Self {
        self.linear_combine(rhs.val, rhs, self.val, self.val * rhs.val)
    }

    pub fn div(&self, rhs: &Self) -> Result<Self, MathError> {
        if rhs.val == 0.0 {
            return Err(MathError::DivisionByZero);
        }
        let inv = 1.0 / rhs.val;
        let val = self.val * inv;
        Ok(self.linear_combine(inv, rhs, -val * inv, val))
    }

    pub fn pow_int(&self, exp: i32) -> Result<Self, MathError> {
        if exp == 0 {
            return Ok(Self::constant(1.0));
        }
        if exp < 0 && self.val == 0.0 {
            return Err(MathError::DivisionByZero);
        }
        let val = self.val.powi(exp);
        let k = if exp < 0 {
            f64::from(exp) * (val / self.val)
        } else {
            f64::from(exp) * self.val.powi(exp.saturating_sub(1))
        };
        Ok(self.scale(k, val))
    }

    pub fn sqrt(&self) -> Result<Self, MathError> {
        if self.val.is_nan() || self.val <= 0.0 {
            return Err(MathError::DomainError { op: "sqrt" });
        }
        let s = self.val.sqrt();
        Ok(self.scale(0.5 / s, s))
    }

    #[must_use]
    pub fn sin(&self) -> Self {
        self.scale(self.val.cos(), self.val.sin())
    }

    #[must_use]
    pub fn cos(&self) -> Self {
        self.scale(-self.val.sin(), self.val.cos())
    }

    #[must_use]
    pub fn exp(&self) -> Self {
        let e = self.val.exp();
        self.scale(e, e)
    }

    pub fn ln(&self) -> Result<Self, MathError> {
        if self.val.is_nan() || self.val <= 0.0 {
            return Err(MathError::DomainError { op: "ln" });
        }
        Ok(self.scale(1.0 / self.val, self.val.ln()))
    }
}

pub fn sparse_jacobian<F>(n_vars: usize, values: &[f64], mut eval: F) -> Result<Vec<(usize, u32, f64)>, MathError>
where
    F: FnMut(&[SparseDual]) -> Result<Vec<SparseDual>, MathError>,
{
    if values.len() != n_vars {
        return Err(MathError::InvalidDimension {
            expected: n_vars,
            actual: values.len(),
        });
    }
    let mut vars = Vec::with_capacity(n_vars);
    for (idx, &v) in values.iter().enumerate() {
        let id = u32::try_from(idx).map_err(|_err| MathError::NoiseIdOverflow)?;
        vars.push(SparseDual::var(id, v));
    }
    let residuals = eval(&vars)?;
    let mut triplets = Vec::new();
    for (row, res) in residuals.iter().enumerate() {
        for &(col, grad) in res.entries() {
            triplets.push((row, col, grad));
        }
    }
    Ok(triplets)
}
