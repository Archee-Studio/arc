use core::ops::{Add, Mul, Neg, Sub};

use crate::math::error::MathError;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Interval {
    lo: f64,
    hi: f64,
}

fn next_down_keep_inf(x: f64) -> f64 {
    if x.is_finite() { x.next_down() } else { x }
}

fn next_up_keep_inf(x: f64) -> f64 {
    if x.is_finite() { x.next_up() } else { x }
}

fn add_lo(a: f64, b: f64) -> f64 {
    let s = a + b;
    if s.is_nan() { f64::NEG_INFINITY } else { next_down_keep_inf(s) }
}

fn add_hi(a: f64, b: f64) -> f64 {
    let s = a + b;
    if s.is_nan() { f64::INFINITY } else { next_up_keep_inf(s) }
}

fn mul_end(a: f64, b: f64) -> f64 {
    if a == 0.0 || b == 0.0 { 0.0 } else { a * b }
}

fn min4(a: f64, b: f64, c: f64, d: f64) -> f64 {
    a.min(b).min(c.min(d))
}

fn max4(a: f64, b: f64, c: f64, d: f64) -> f64 {
    a.max(b).max(c.max(d))
}

impl Interval {
    pub const ZERO: Self = Self { lo: 0.0, hi: 0.0 };

    pub fn new(lo: f64, hi: f64) -> Result<Self, MathError> {
        if lo.is_nan() || hi.is_nan() || lo > hi {
            return Err(MathError::InvalidInterval { lo, hi });
        }
        Ok(Self { lo, hi })
    }

    pub fn point(v: f64) -> Result<Self, MathError> {
        Self::new(v, v)
    }

    #[must_use]
    pub const fn lo(self) -> f64 {
        self.lo
    }

    #[must_use]
    pub const fn hi(self) -> f64 {
        self.hi
    }

    #[must_use]
    pub fn width(self) -> f64 {
        self.hi - self.lo
    }

    #[must_use]
    pub fn midpoint(self) -> f64 {
        let span = self.hi - self.lo;
        if span.is_finite() {
            self.lo + 0.5 * span
        } else if self.lo.is_infinite() && self.hi.is_infinite() {
            0.0
        } else if self.lo.is_infinite() {
            self.lo
        } else if self.hi.is_infinite() {
            self.hi
        } else {
            0.5 * self.lo + 0.5 * self.hi
        }
    }

    #[must_use]
    pub fn radius(self) -> f64 {
        if self.lo.is_infinite() || self.hi.is_infinite() {
            return f64::INFINITY;
        }
        let mid = self.midpoint();
        let r_lo = mid - self.lo;
        let r_hi = self.hi - mid;
        next_up_keep_inf(r_lo.max(r_hi))
    }

    #[must_use]
    pub fn contains(self, x: f64) -> bool {
        !x.is_nan() && x >= self.lo && x <= self.hi
    }

    #[must_use]
    pub fn contains_interval(self, other: Self) -> bool {
        self.lo <= other.lo && other.hi <= self.hi
    }

    #[must_use]
    pub fn overlaps(self, other: Self) -> bool {
        self.lo <= other.hi && other.lo <= self.hi
    }

    #[must_use]
    pub fn hull(self, other: Self) -> Self {
        Self {
            lo: self.lo.min(other.lo),
            hi: self.hi.max(other.hi),
        }
    }

    pub fn intersect(self, other: Self) -> Result<Self, MathError> {
        let lo = self.lo.max(other.lo);
        let hi = self.hi.min(other.hi);
        if lo > hi {
            return Err(MathError::EmptyInterval);
        }
        Ok(Self { lo, hi })
    }

    #[must_use]
    pub fn abs(self) -> Self {
        if self.lo >= 0.0 {
            self
        } else if self.hi <= 0.0 {
            -self
        } else {
            Self {
                lo: 0.0,
                hi: (-self.lo).max(self.hi),
            }
        }
    }

    pub fn try_div(self, rhs: Self) -> Result<Self, MathError> {
        if rhs.contains(0.0) {
            return Err(MathError::DivisionByZero);
        }
        let q0 = self.lo / rhs.lo;
        let q1 = self.lo / rhs.hi;
        let q2 = self.hi / rhs.lo;
        let q3 = self.hi / rhs.hi;
        if q0.is_nan() || q1.is_nan() || q2.is_nan() || q3.is_nan() {
            return Ok(Self {
                lo: f64::NEG_INFINITY,
                hi: f64::INFINITY,
            });
        }
        Ok(Self {
            lo: next_down_keep_inf(min4(q0, q1, q2, q3)),
            hi: next_up_keep_inf(max4(q0, q1, q2, q3)),
        })
    }

    #[must_use]
    pub fn sqr(self) -> Self {
        let l2 = self.lo * self.lo;
        let h2 = self.hi * self.hi;
        if self.contains(0.0) {
            Self {
                lo: 0.0,
                hi: next_up_keep_inf(l2.max(h2)),
            }
        } else {
            Self {
                lo: next_down_keep_inf(l2.min(h2)).max(0.0),
                hi: next_up_keep_inf(l2.max(h2)),
            }
        }
    }

    pub fn pow_int(self, exp: i32) -> Result<Self, MathError> {
        if exp == 0 {
            return Ok(Self { lo: 1.0, hi: 1.0 });
        }
        if exp < 0 {
            let pos = self.pow_u32(exp.unsigned_abs());
            return Self { lo: 1.0, hi: 1.0 }.try_div(pos);
        }
        Ok(self.pow_u32(exp.unsigned_abs()))
    }

    fn pow_u32(self, exp: u32) -> Self {
        if exp == 1 {
            return self;
        }
        if exp.is_multiple_of(2) {
            let half = self.sqr();
            let mut res = Self { lo: 1.0, hi: 1.0 };
            let mut base = half;
            let mut e = exp / 2;
            while e > 0 {
                if e & 1 == 1 {
                    res = res * base;
                }
                e >>= 1;
                if e > 0 {
                    base = base.sqr();
                }
            }
            if res.lo < 0.0 {
                res.lo = 0.0;
            }
            return res;
        }
        let lo = Self { lo: self.lo, hi: self.lo }.pow_u32_raw(exp).lo;
        let hi = Self { lo: self.hi, hi: self.hi }.pow_u32_raw(exp).hi;
        Self { lo, hi }
    }

    fn pow_u32_raw(self, exp: u32) -> Self {
        let mut res = Self { lo: 1.0, hi: 1.0 };
        let mut base = self;
        let mut e = exp;
        while e > 0 {
            if e & 1 == 1 {
                res = res * base;
            }
            e >>= 1;
            if e > 0 {
                base = base * base;
            }
        }
        res
    }

    pub fn sqrt(self) -> Result<Self, MathError> {
        if self.lo < 0.0 {
            return Err(MathError::DomainError { op: "sqrt" });
        }
        let lo = if self.lo == 0.0 {
            0.0
        } else {
            next_down_keep_inf(self.lo.sqrt()).max(0.0)
        };
        let hi = if self.hi == 0.0 {
            0.0
        } else {
            next_up_keep_inf(self.hi.sqrt())
        };
        Ok(Self { lo, hi })
    }
}

impl Neg for Interval {
    type Output = Self;

    fn neg(self) -> Self {
        Self {
            lo: -self.hi,
            hi: -self.lo,
        }
    }
}

impl Add for Interval {
    type Output = Self;

    fn add(self, rhs: Self) -> Self {
        Self {
            lo: add_lo(self.lo, rhs.lo),
            hi: add_hi(self.hi, rhs.hi),
        }
    }
}

impl Sub for Interval {
    type Output = Self;

    fn sub(self, rhs: Self) -> Self {
        Self {
            lo: add_lo(self.lo, -rhs.hi),
            hi: add_hi(self.hi, -rhs.lo),
        }
    }
}

impl Mul for Interval {
    type Output = Self;

    fn mul(self, rhs: Self) -> Self {
        if (self.lo == 0.0 && self.hi == 0.0) || (rhs.lo == 0.0 && rhs.hi == 0.0) {
            return Self::ZERO;
        }
        let p0 = mul_end(self.lo, rhs.lo);
        let p1 = mul_end(self.lo, rhs.hi);
        let p2 = mul_end(self.hi, rhs.lo);
        let p3 = mul_end(self.hi, rhs.hi);
        Self {
            lo: next_down_keep_inf(min4(p0, p1, p2, p3)),
            hi: next_up_keep_inf(max4(p0, p1, p2, p3)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Interval;

    fn check(cond: bool, msg: &'static str) -> Result<(), String> {
        if cond { Ok(()) } else { Err(msg.to_owned()) }
    }

    #[test]
    fn infinite_endpoints_preserved_and_no_nan() -> Result<(), String> {
        let pos_inf = Interval::new(1.0, f64::INFINITY).map_err(|e| e.to_string())?;
        let neg_inf = Interval::new(f64::NEG_INFINITY, -1.0).map_err(|e| e.to_string())?;
        let all = Interval::new(f64::NEG_INFINITY, f64::INFINITY).map_err(|e| e.to_string())?;
        let zero = Interval::ZERO;

        let s = pos_inf + neg_inf;
        check(s.lo() == f64::NEG_INFINITY && s.hi() == f64::INFINITY, "inf add")?;

        let d = pos_inf - pos_inf;
        check(d.lo() == f64::NEG_INFINITY && d.hi() == f64::INFINITY, "inf sub")?;

        let p_zero = zero * all;
        check(!p_zero.lo().is_nan() && !p_zero.hi().is_nan(), "zero times all no nan")?;
        check(p_zero.lo() == 0.0 && p_zero.hi() == 0.0, "zero times all is zero")?;

        let half = Interval::new(0.0, 2.0).map_err(|e| e.to_string())?;
        let p_half = half * pos_inf;
        check(!p_half.lo().is_nan() && !p_half.hi().is_nan(), "zero bound mul inf no nan")?;
        check(p_half.hi() == f64::INFINITY && p_half.contains(0.0), "pos inf preserved")?;

        let p_neg = half * neg_inf;
        check(p_neg.lo() == f64::NEG_INFINITY && !p_neg.hi().is_nan(), "neg inf preserved")?;

        let q = pos_inf.try_div(pos_inf).map_err(|e| e.to_string())?;
        check(q.lo() == f64::NEG_INFINITY && q.hi() == f64::INFINITY, "inf div inf")?;

        let sq = pos_inf.sqr();
        check(sq.hi() == f64::INFINITY, "sqr keeps pos inf")?;

        let rt = pos_inf.sqrt().map_err(|e| e.to_string())?;
        check(rt.hi() == f64::INFINITY, "sqrt keeps pos inf")?;
        check(pos_inf.radius() == f64::INFINITY && all.midpoint() == 0.0, "mid rad")
    }
}
