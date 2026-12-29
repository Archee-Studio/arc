use std::ops::{Add, Mul, Sub};

use arc_kernel::math::{Interval as MathInterval, MathError};

use crate::back::prove::error::ProveError;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Interval(Option<MathInterval>);

pub fn round_down(value: f64) -> f64 {
    if !value.is_finite() {
        return value;
    }
    value.next_down()
}

pub fn round_up(value: f64) -> f64 {
    if !value.is_finite() {
        return value;
    }
    value.next_up()
}

fn wrap(iv: MathInterval) -> Interval {
    if iv.lo() == f64::NEG_INFINITY && iv.hi() == f64::INFINITY {
        Interval::ENTIRE
    } else {
        Interval(Some(iv))
    }
}

fn from_bounds(lo: f64, hi: f64) -> Interval {
    match MathInterval::new(lo, hi) {
        Ok(iv) => wrap(iv),
        Err(err) => {
            let _ = err;
            Interval::ENTIRE
        }
    }
}

impl Interval {
    pub const ENTIRE: Self = Self(None);

    pub fn new(lo: f64, hi: f64) -> Result<Self, ProveError> {
        if lo.is_nan() || hi.is_nan() || lo > hi {
            return Err(ProveError::InvalidInterval { lo, hi });
        }
        MathInterval::new(lo, hi).map(wrap).map_err(|err| {
            let _ = err;
            ProveError::InvalidInterval { lo, hi }
        })
    }

    pub fn point(value: f64) -> Result<Self, ProveError> {
        if value.is_nan() {
            return Err(ProveError::NonFiniteBound);
        }
        MathInterval::point(value).map(wrap).map_err(|err| {
            let _ = err;
            ProveError::NonFiniteBound
        })
    }

    pub const fn lo(&self) -> f64 {
        match self.0 {
            Some(iv) => iv.lo(),
            None => f64::NEG_INFINITY,
        }
    }

    pub const fn hi(&self) -> f64 {
        match self.0 {
            Some(iv) => iv.hi(),
            None => f64::INFINITY,
        }
    }

    pub fn is_finite(&self) -> bool {
        self.lo().is_finite() && self.hi().is_finite()
    }

    pub fn width(&self) -> f64 {
        match self.0 {
            Some(iv) => iv.width(),
            None => f64::INFINITY,
        }
    }

    pub fn midpoint(&self) -> f64 {
        match self.0 {
            Some(iv) => iv.midpoint(),
            None => 0.0,
        }
    }

    pub fn split(&self) -> Option<(Self, Self)> {
        let (lo, hi) = (self.lo(), self.hi());
        if !self.is_finite() || lo >= hi {
            return None;
        }
        let mid = self.midpoint();
        if mid <= lo || mid >= hi {
            return None;
        }
        Some((from_bounds(lo, mid), from_bounds(mid, hi)))
    }

    pub fn contains(&self, value: f64) -> bool {
        match self.0 {
            Some(iv) => iv.contains(value),
            None => !value.is_nan(),
        }
    }

    pub fn checked_div(self, rhs: Self) -> Result<Self, ProveError> {
        if rhs.lo() <= 0.0 && rhs.hi() >= 0.0 {
            return Err(ProveError::DivisionByZero);
        }
        match (self.0, rhs.0) {
            (Some(a), Some(b)) => a.try_div(b).map(wrap).map_err(|err| match err {
                MathError::DivisionByZero => ProveError::DivisionByZero,
                _ => ProveError::NonFiniteBound,
            }),
            _ => Ok(Self::ENTIRE),
        }
    }

    pub fn pow2(self) -> Self {
        match self.0 {
            Some(iv) => wrap(iv.sqr()),
            None => from_bounds(0.0, f64::INFINITY),
        }
    }

    pub fn sqrt(self) -> Result<Self, ProveError> {
        match self.0 {
            Some(iv) => iv.sqrt().map(wrap).map_err(|err| {
                let _ = err;
                ProveError::NegativeSqrt
            }),
            None => Err(ProveError::NegativeSqrt),
        }
    }

    pub fn min_interval(self, rhs: Self) -> Self {
        from_bounds(self.lo().min(rhs.lo()), self.hi().min(rhs.hi()))
    }

    pub fn max_interval(self, rhs: Self) -> Self {
        from_bounds(self.lo().max(rhs.lo()), self.hi().max(rhs.hi()))
    }
}

impl Add for Interval {
    type Output = Self;

    fn add(self, rhs: Self) -> Self {
        match (self.0, rhs.0) {
            (Some(a), Some(b)) => wrap(a + b),
            _ => Self::ENTIRE,
        }
    }
}

impl Sub for Interval {
    type Output = Self;

    fn sub(self, rhs: Self) -> Self {
        match (self.0, rhs.0) {
            (Some(a), Some(b)) => wrap(a - b),
            _ => Self::ENTIRE,
        }
    }
}

impl Mul for Interval {
    type Output = Self;

    fn mul(self, rhs: Self) -> Self {
        match (self.0, rhs.0) {
            (Some(a), Some(b)) => wrap(a * b),
            _ => Self::ENTIRE,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{round_down, round_up};

    #[test]
    fn rounding_preserves_infinities() -> Result<(), String> {
        if round_down(f64::INFINITY) != f64::INFINITY {
            return Err("round_down(+inf) narrowed".to_owned());
        }
        if round_down(f64::NEG_INFINITY) != f64::NEG_INFINITY {
            return Err("round_down(-inf) changed".to_owned());
        }
        if round_up(f64::INFINITY) != f64::INFINITY {
            return Err("round_up(+inf) changed".to_owned());
        }
        if round_up(f64::NEG_INFINITY) != f64::NEG_INFINITY {
            return Err("round_up(-inf) narrowed".to_owned());
        }
        Ok(())
    }
}
