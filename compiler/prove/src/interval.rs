use std::ops::{Add, Mul, Sub};

use crate::error::ProveError;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Interval {
    lo: f64,
    hi: f64,
}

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

fn min4(a: f64, b: f64, c: f64, d: f64) -> f64 {
    a.min(b).min(c.min(d))
}

fn max4(a: f64, b: f64, c: f64, d: f64) -> f64 {
    a.max(b).max(c.max(d))
}

fn safe_mul_bound(a: f64, b: f64, upper: bool) -> Option<f64> {
    if (a == 0.0 && b.is_infinite()) || (b == 0.0 && a.is_infinite()) {
        return None;
    }
    let prod = a * b;
    if prod.is_nan() {
        return None;
    }
    if upper {
        Some(round_up(prod))
    } else {
        Some(round_down(prod))
    }
}

fn safe_div_bound(a: f64, b: f64, upper: bool) -> Option<f64> {
    if b == 0.0 || (a.is_infinite() && b.is_infinite()) {
        return None;
    }
    let q = a / b;
    if q.is_nan() {
        return None;
    }
    if upper {
        Some(round_up(q))
    } else {
        Some(round_down(q))
    }
}

impl Interval {
    pub const ENTIRE: Self = Self {
        lo: f64::NEG_INFINITY,
        hi: f64::INFINITY,
    };

    pub fn new(lo: f64, hi: f64) -> Result<Self, ProveError> {
        if lo.is_nan() || hi.is_nan() || lo > hi {
            return Err(ProveError::InvalidInterval { lo, hi });
        }
        Ok(Self { lo, hi })
    }

    pub fn point(value: f64) -> Result<Self, ProveError> {
        if value.is_nan() {
            return Err(ProveError::NonFiniteBound);
        }
        Ok(Self {
            lo: value,
            hi: value,
        })
    }

    pub const fn lo(&self) -> f64 {
        self.lo
    }

    pub const fn hi(&self) -> f64 {
        self.hi
    }

    pub fn is_finite(&self) -> bool {
        self.lo.is_finite() && self.hi.is_finite()
    }

    pub fn width(&self) -> f64 {
        self.hi - self.lo
    }

    pub fn midpoint(&self) -> f64 {
        if self.lo.is_finite() && self.hi.is_finite() {
            let half_lo = self.lo * 0.5;
            let half_hi = self.hi * 0.5;
            let mid = half_lo + half_hi;
            if mid < self.lo {
                self.lo
            } else if mid > self.hi {
                self.hi
            } else {
                mid
            }
        } else if self.lo.is_finite() {
            self.lo
        } else if self.hi.is_finite() {
            self.hi
        } else {
            0.0
        }
    }

    pub fn split(&self) -> Option<(Self, Self)> {
        if !self.is_finite() || self.lo >= self.hi {
            return None;
        }
        let mid = self.midpoint();
        if mid <= self.lo || mid >= self.hi {
            return None;
        }
        Some((
            Self {
                lo: self.lo,
                hi: mid,
            },
            Self {
                lo: mid,
                hi: self.hi,
            },
        ))
    }

    pub fn contains(&self, value: f64) -> bool {
        value >= self.lo && value <= self.hi
    }

    pub fn checked_div(self, rhs: Self) -> Result<Self, ProveError> {
        if rhs.lo <= 0.0 && rhs.hi >= 0.0 {
            return Err(ProveError::DivisionByZero);
        }
        let (Some(l1), Some(l2), Some(l3), Some(l4)) = (
            safe_div_bound(self.lo, rhs.lo, false),
            safe_div_bound(self.lo, rhs.hi, false),
            safe_div_bound(self.hi, rhs.lo, false),
            safe_div_bound(self.hi, rhs.hi, false),
        ) else {
            return Ok(Self::ENTIRE);
        };
        let (Some(u1), Some(u2), Some(u3), Some(u4)) = (
            safe_div_bound(self.lo, rhs.lo, true),
            safe_div_bound(self.lo, rhs.hi, true),
            safe_div_bound(self.hi, rhs.lo, true),
            safe_div_bound(self.hi, rhs.hi, true),
        ) else {
            return Ok(Self::ENTIRE);
        };
        Ok(Self {
            lo: min4(l1, l2, l3, l4),
            hi: max4(u1, u2, u3, u4),
        })
    }

    pub fn pow2(self) -> Self {
        if self.lo >= 0.0 {
            let lo = round_down(self.lo * self.lo).max(0.0);
            let hi = round_up(self.hi * self.hi);
            Self { lo, hi }
        } else if self.hi <= 0.0 {
            let lo = round_down(self.hi * self.hi).max(0.0);
            let hi = round_up(self.lo * self.lo);
            Self { lo, hi }
        } else {
            let max_abs = self.lo.abs().max(self.hi.abs());
            Self {
                lo: 0.0,
                hi: round_up(max_abs * max_abs),
            }
        }
    }

    pub fn sqrt(self) -> Result<Self, ProveError> {
        if self.lo < 0.0 {
            return Err(ProveError::NegativeSqrt);
        }
        let lo = round_down(self.lo.sqrt()).max(0.0);
        let hi = round_up(self.hi.sqrt());
        Ok(Self { lo, hi })
    }

    pub fn min_interval(self, rhs: Self) -> Self {
        Self {
            lo: self.lo.min(rhs.lo),
            hi: self.hi.min(rhs.hi),
        }
    }

    pub fn max_interval(self, rhs: Self) -> Self {
        Self {
            lo: self.lo.max(rhs.lo),
            hi: self.hi.max(rhs.hi),
        }
    }
}

impl Add for Interval {
    type Output = Self;

    fn add(self, rhs: Self) -> Self {
        let lo_raw = self.lo + rhs.lo;
        let hi_raw = self.hi + rhs.hi;
        if lo_raw.is_nan() || hi_raw.is_nan() {
            return Self::ENTIRE;
        }
        Self {
            lo: round_down(lo_raw),
            hi: round_up(hi_raw),
        }
    }
}

impl Sub for Interval {
    type Output = Self;

    fn sub(self, rhs: Self) -> Self {
        let lo_raw = self.lo - rhs.hi;
        let hi_raw = self.hi - rhs.lo;
        if lo_raw.is_nan() || hi_raw.is_nan() {
            return Self::ENTIRE;
        }
        Self {
            lo: round_down(lo_raw),
            hi: round_up(hi_raw),
        }
    }
}

impl Mul for Interval {
    type Output = Self;

    fn mul(self, rhs: Self) -> Self {
        let (Some(l1), Some(l2), Some(l3), Some(l4)) = (
            safe_mul_bound(self.lo, rhs.lo, false),
            safe_mul_bound(self.lo, rhs.hi, false),
            safe_mul_bound(self.hi, rhs.lo, false),
            safe_mul_bound(self.hi, rhs.hi, false),
        ) else {
            return Self::ENTIRE;
        };
        let (Some(u1), Some(u2), Some(u3), Some(u4)) = (
            safe_mul_bound(self.lo, rhs.lo, true),
            safe_mul_bound(self.lo, rhs.hi, true),
            safe_mul_bound(self.hi, rhs.lo, true),
            safe_mul_bound(self.hi, rhs.hi, true),
        ) else {
            return Self::ENTIRE;
        };
        Self {
            lo: min4(l1, l2, l3, l4),
            hi: max4(u1, u2, u3, u4),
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
