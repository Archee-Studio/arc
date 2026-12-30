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
