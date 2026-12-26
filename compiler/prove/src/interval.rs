use std::f64::consts::{FRAC_PI_2, PI, TAU};
use std::fmt;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IntervalError {
    Empty,
    DivisionByZero,
    Domain(&'static str),
    NonFinite,
}

impl fmt::Display for IntervalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => f.write_str("empty interval (lo > hi)"),
            Self::DivisionByZero => f.write_str("division by interval containing zero"),
            Self::Domain(msg) => write!(f, "interval domain error: {msg}"),
            Self::NonFinite => f.write_str("non-finite interval endpoint"),
        }
    }
}

impl std::error::Error for IntervalError {}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Interval {
    pub lo: f64,
    pub hi: f64,
}

#[inline]
fn is_zero(x: f64) -> bool {
    x.abs() <= 0.0
}

#[inline]
fn is_one(x: f64) -> bool {
    x.to_bits() == 1.0_f64.to_bits()
}

#[inline]
fn out_down(x: f64) -> f64 {
    if x.is_finite() {
        let v = if is_zero(x) { 0.0 } else { x };
        v.next_down()
    } else {
        x
    }
}

#[inline]
fn out_up(x: f64) -> f64 {
    if x.is_finite() {
        let v = if is_zero(x) { 0.0 } else { x };
        v.next_up()
    } else {
        x
    }
}

#[inline]
fn clean_zero(x: f64) -> f64 {
    if is_zero(x) { 0.0 } else { x }
}

fn checked(lo: f64, hi: f64) -> Result<Interval, IntervalError> {
    if !lo.is_finite() || !hi.is_finite() {
        return Err(IntervalError::NonFinite);
    }
    if lo > hi {
        return Err(IntervalError::Empty);
    }
    Ok(Interval {
        lo: clean_zero(lo),
        hi: clean_zero(hi),
    })
}

fn min4(a: f64, b: f64, c: f64, d: f64) -> f64 {
    a.min(b).min(c.min(d))
}

fn max4(a: f64, b: f64, c: f64, d: f64) -> f64 {
    a.max(b).max(c.max(d))
}

fn contains_multiple_in_period(lo: f64, hi: f64, phase: f64) -> bool {
    let k = ((lo - phase) / TAU).ceil();
    let hit = k.mul_add(TAU, phase);
    hit >= lo && hit <= hi
}

fn sin_cos_pad(v: f64) -> (f64, f64) {
    let eps = 4.0 * f64::EPSILON;
    ((v - eps).clamp(-1.0, 1.0), (v + eps).clamp(-1.0, 1.0))
}

#[inline]
fn pad_down(v: f64) -> f64 {
    if v.is_finite() {
        let slack = v.abs() * 4.0 * f64::EPSILON;
        (v - slack).next_down()
    } else {
        v
    }
}

#[inline]
fn pad_up(v: f64) -> f64 {
    if v.is_finite() {
        let slack = v.abs() * 4.0 * f64::EPSILON;
        (v + slack).next_up()
    } else {
        v
    }
}

fn exact_f64_to_i32(rounded: f64) -> Option<i32> {
    if !rounded.is_finite() {
        return None;
    }
    let bits = rounded.to_bits();
    let sign = bits >> 63;
    let exp_raw = (bits >> 52) & 0x7ff;
    if exp_raw == 0 {
        return Some(0);
    }
    let exp = i32::try_from(exp_raw).ok()? - 1023;
    if exp < 0 {
        return Some(0);
    }
    if exp > 31 {
        return None;
    }
    let mantissa = (bits & 0x000f_ffff_ffff_ffff) | 0x0010_0000_0000_0000;
    let shift = 52 - exp;
    let mag = mantissa >> shift;
    if (mantissa & ((1_u64 << shift) - 1)) != 0 {
        return None;
    }
    if sign == 0 {
        i32::try_from(mag).ok()
    } else if mag == (1_u64 << 31) {
        Some(i32::MIN)
    } else {
        i32::try_from(mag).ok().map(|v| -v)
    }
}

fn contains_tan_pole(lo: f64, hi: f64) -> bool {
    let scale = lo.abs().max(hi.abs()).max(1.0);
    let eps = 8.0 * f64::EPSILON * scale;
    let k = ((lo - eps - FRAC_PI_2) / PI).ceil();
    let hit = k.mul_add(PI, FRAC_PI_2);
    hit >= lo - eps && hit <= hi + eps
}

impl Interval {
    pub fn new(lo: f64, hi: f64) -> Result<Self, IntervalError> {
        checked(lo, hi)
    }

    pub fn point(v: f64) -> Result<Self, IntervalError> {
        if !v.is_finite() {
            return Err(IntervalError::NonFinite);
        }
        let c = clean_zero(v);
        Ok(Self { lo: c, hi: c })
    }

    pub fn from_tol(
        nominal: f64,
        lower_delta: f64,
        upper_delta: f64,
    ) -> Result<Self, IntervalError> {
        if !nominal.is_finite() || !lower_delta.is_finite() || !upper_delta.is_finite() {
            return Err(IntervalError::NonFinite);
        }
        if lower_delta > upper_delta {
            return Err(IntervalError::Empty);
        }
        let lo = out_down(nominal + lower_delta);
        let hi = out_up(nominal + upper_delta);
        checked(lo.min(nominal + lower_delta), hi.max(nominal + upper_delta))
    }

    #[must_use]
    pub fn width(self) -> f64 {
        (self.hi - self.lo).max(0.0)
    }

    #[must_use]
    pub fn mid(self) -> f64 {
        let m = f64::midpoint(self.lo, self.hi);
        if m.is_finite() { m } else { self.lo }
    }

    #[must_use]
    pub fn contains(self, x: f64) -> bool {
        x >= self.lo && x <= self.hi
    }

    #[must_use]
    pub fn contains_zero(self) -> bool {
        self.lo <= 0.0 && self.hi >= 0.0
    }

    #[must_use]
    pub fn is_point(self) -> bool {
        self.lo.total_cmp(&self.hi).is_eq()
    }

    #[must_use]
    pub fn intersect(self, other: Self) -> Option<Self> {
        let lo = self.lo.max(other.lo);
        let hi = self.hi.min(other.hi);
        (lo <= hi).then(|| Self {
            lo: clean_zero(lo),
            hi: clean_zero(hi),
        })
    }

    #[must_use]
    pub fn hull(self, other: Self) -> Self {
        Self {
            lo: clean_zero(self.lo.min(other.lo)),
            hi: clean_zero(self.hi.max(other.hi)),
        }
    }

    #[must_use]
    pub fn split(self) -> (Self, Self) {
        let m = self.mid();
        if m <= self.lo || m >= self.hi {
            return (self, self);
        }
        (Self { lo: self.lo, hi: m }, Self { lo: m, hi: self.hi })
    }

    #[expect(
        clippy::should_implement_trait,
        reason = "fallible outward-rounded interval addition returns Result"
    )]
    pub fn add(self, rhs: Self) -> Result<Self, IntervalError> {
        checked(out_down(self.lo + rhs.lo), out_up(self.hi + rhs.hi))
    }

    #[expect(
        clippy::should_implement_trait,
        reason = "fallible outward-rounded interval subtraction returns Result"
    )]
    pub fn sub(self, rhs: Self) -> Result<Self, IntervalError> {
        checked(out_down(self.lo - rhs.hi), out_up(self.hi - rhs.lo))
    }

    #[expect(
        clippy::should_implement_trait,
        reason = "explicit interval negation matches add/sub/mul/div API"
    )]
    #[must_use]
    pub fn neg(self) -> Self {
        Self {
            lo: clean_zero(-self.hi),
            hi: clean_zero(-self.lo),
        }
    }

    #[expect(
        clippy::should_implement_trait,
        reason = "fallible outward-rounded interval multiplication returns Result"
    )]
    pub fn mul(self, rhs: Self) -> Result<Self, IntervalError> {
        if self.lo >= 0.0 && rhs.lo >= 0.0 {
            return checked(out_down(self.lo * rhs.lo), out_up(self.hi * rhs.hi));
        }
        if self.hi <= 0.0 && rhs.hi <= 0.0 {
            return checked(out_down(self.hi * rhs.hi), out_up(self.lo * rhs.lo));
        }
        let p1 = self.lo * rhs.lo;
        let p2 = self.lo * rhs.hi;
        let p3 = self.hi * rhs.lo;
        let p4 = self.hi * rhs.hi;
        checked(out_down(min4(p1, p2, p3, p4)), out_up(max4(p1, p2, p3, p4)))
    }

    pub fn recip(self) -> Result<Self, IntervalError> {
        if self.contains_zero() {
            return Err(IntervalError::DivisionByZero);
        }
        checked(out_down(1.0 / self.hi), out_up(1.0 / self.lo))
    }

    #[expect(
        clippy::should_implement_trait,
        reason = "fallible outward-rounded interval division returns Result"
    )]
    pub fn div(self, rhs: Self) -> Result<Self, IntervalError> {
        if rhs.contains_zero() {
            return Err(IntervalError::DivisionByZero);
        }
        if self.lo >= 0.0 && rhs.lo > 0.0 {
            return checked(out_down(self.lo / rhs.hi), out_up(self.hi / rhs.lo));
        }
        let q1 = self.lo / rhs.lo;
        let q2 = self.lo / rhs.hi;
        let q3 = self.hi / rhs.lo;
        let q4 = self.hi / rhs.hi;
        checked(out_down(min4(q1, q2, q3, q4)), out_up(max4(q1, q2, q3, q4)))
    }

    pub fn abs(self) -> Self {
        if self.lo >= 0.0 {
            self
        } else if self.hi <= 0.0 {
            self.neg()
        } else {
            Self {
                lo: 0.0,
                hi: clean_zero((-self.lo).max(self.hi)),
            }
        }
    }

    pub fn min(self, rhs: Self) -> Self {
        Self {
            lo: clean_zero(self.lo.min(rhs.lo)),
            hi: clean_zero(self.hi.min(rhs.hi)),
        }
    }

    pub fn max(self, rhs: Self) -> Self {
        Self {
            lo: clean_zero(self.lo.max(rhs.lo)),
            hi: clean_zero(self.hi.max(rhs.hi)),
        }
    }

    pub fn sqrt(self) -> Result<Self, IntervalError> {
        if self.lo < 0.0 {
            return Err(IntervalError::Domain("sqrt of negative interval"));
        }
        let lo = if is_zero(self.lo) {
            0.0
        } else {
            out_down(self.lo.sqrt()).max(0.0)
        };
        let hi = if is_zero(self.hi) {
            0.0
        } else {
            out_up(self.hi.sqrt())
        };
        checked(lo, hi)
    }

    pub fn sq(self) -> Result<Self, IntervalError> {
        if self.lo >= 0.0 {
            let lo = if is_zero(self.lo) {
                0.0
            } else {
                out_down(self.lo * self.lo).max(0.0)
            };
            checked(lo, out_up(self.hi * self.hi))
        } else if self.hi <= 0.0 {
            let lo = if is_zero(self.hi) {
                0.0
            } else {
                out_down(self.hi * self.hi).max(0.0)
            };
            checked(lo, out_up(self.lo * self.lo))
        } else {
            let mag = (-self.lo).max(self.hi);
            checked(0.0, out_up(mag * mag))
        }
    }

    pub fn pow_int(self, exp: i32) -> Result<Self, IntervalError> {
        if exp == 0 {
            return Self::point(1.0);
        }
        if exp < 0 {
            let pos = exp.unsigned_abs();
            let base = self.pow_uint(pos)?;
            return base.recip();
        }
        self.pow_uint(exp.unsigned_abs())
    }

    fn pow_uint(self, exp: u32) -> Result<Self, IntervalError> {
        if exp == 1 {
            return Ok(self);
        }
        if exp == 2 {
            return self.sq();
        }
        let mut lo_acc = 1.0_f64;
        let mut hi_acc = 1.0_f64;
        let even = exp.is_multiple_of(2);
        if even && self.contains_zero() {
            let mag = (-self.lo).max(self.hi);
            let mut rem = exp;
            let mut base = mag;
            while rem > 0 {
                if rem & 1 == 1 {
                    hi_acc = out_up(hi_acc * base);
                }
                rem >>= 1;
                if rem > 0 {
                    base = out_up(base * base);
                }
            }
            return checked(0.0, hi_acc);
        }
        let (b_lo, b_hi) = if even && self.hi <= 0.0 {
            (-self.hi, -self.lo)
        } else {
            (self.lo, self.hi)
        };
        if b_lo >= 0.0 {
            let mut rem = exp;
            let mut cur_lo = b_lo;
            let mut cur_hi = b_hi;
            while rem > 0 {
                if rem & 1 == 1 {
                    lo_acc = out_down(lo_acc * cur_lo).max(0.0);
                    hi_acc = out_up(hi_acc * cur_hi);
                }
                rem >>= 1;
                if rem > 0 {
                    cur_lo = out_down(cur_lo * cur_lo).max(0.0);
                    cur_hi = out_up(cur_hi * cur_hi);
                }
            }
            return checked(lo_acc, hi_acc);
        }
        let mut result = Self::point(1.0)?;
        let mut base = self;
        let mut rem = exp;
        while rem > 0 {
            if rem & 1 == 1 {
                result = result.mul(base)?;
            }
            rem >>= 1;
            if rem > 0 {
                base = base.mul(base)?;
            }
        }
        Ok(result)
    }

    pub fn hypot(self, rhs: Self) -> Result<Self, IntervalError> {
        let sum = self.sq()?.add(rhs.sq()?)?;
        sum.sqrt()
    }

    pub fn sin(self) -> Result<Self, IntervalError> {
        if !self.lo.is_finite() || !self.hi.is_finite() {
            return Err(IntervalError::NonFinite);
        }
        let w = self.width();
        if w >= TAU || self.lo.abs().max(self.hi.abs()) > 1e12 {
            return Ok(Self { lo: -1.0, hi: 1.0 });
        }
        let (lo_a, hi_a) = sin_cos_pad(self.lo.sin());
        let (lo_b, hi_b) = sin_cos_pad(self.hi.sin());
        let mut lo = lo_a.min(lo_b);
        let mut hi = hi_a.max(hi_b);
        if contains_multiple_in_period(self.lo, self.hi, FRAC_PI_2) {
            hi = 1.0;
        }
        if contains_multiple_in_period(self.lo, self.hi, 3.0 * FRAC_PI_2) {
            lo = -1.0;
        }
        checked(lo, hi)
    }

    pub fn cos(self) -> Result<Self, IntervalError> {
        if !self.lo.is_finite() || !self.hi.is_finite() {
            return Err(IntervalError::NonFinite);
        }
        let w = self.width();
        if w >= TAU || self.lo.abs().max(self.hi.abs()) > 1e12 {
            return Ok(Self { lo: -1.0, hi: 1.0 });
        }
        let (lo_a, hi_a) = sin_cos_pad(self.lo.cos());
        let (lo_b, hi_b) = sin_cos_pad(self.hi.cos());
        let mut lo = lo_a.min(lo_b);
        let mut hi = hi_a.max(hi_b);
        if contains_multiple_in_period(self.lo, self.hi, 0.0) {
            hi = 1.0;
        }
        if contains_multiple_in_period(self.lo, self.hi, PI) {
            lo = -1.0;
        }
        checked(lo, hi)
    }

    pub fn exp(self) -> Result<Self, IntervalError> {
        if !self.lo.is_finite() || !self.hi.is_finite() {
            return Err(IntervalError::NonFinite);
        }
        let lo = if is_zero(self.lo) {
            1.0
        } else {
            pad_down(self.lo.exp()).max(0.0)
        };
        let hi = if is_zero(self.hi) {
            1.0
        } else {
            pad_up(self.hi.exp())
        };
        checked(lo, hi)
    }

    pub fn ln(self) -> Result<Self, IntervalError> {
        if !self.lo.is_finite() || !self.hi.is_finite() {
            return Err(IntervalError::NonFinite);
        }
        if self.lo <= 0.0 {
            return Err(IntervalError::Domain("ln of non-positive interval"));
        }
        let lo = if is_one(self.lo) {
            0.0
        } else {
            pad_down(self.lo.ln())
        };
        let hi = if is_one(self.hi) {
            0.0
        } else {
            pad_up(self.hi.ln())
        };
        checked(lo, hi)
    }

    pub fn pow_real(self, exp: Self) -> Result<Self, IntervalError> {
        if exp.is_point() {
            let e = exp.lo;
            if is_zero(e) {
                return Self::point(1.0);
            }
            if e.to_bits() == 0.5_f64.to_bits() && self.lo >= 0.0 {
                return self.sqrt();
            }
            if e.to_bits() == (-0.5_f64).to_bits() && self.lo > 0.0 {
                return self.sqrt()?.recip();
            }
            let rounded = e.round();
            if (e - rounded).abs() <= 1e-12
                && let Some(int_exp) = exact_f64_to_i32(rounded)
            {
                return self.pow_int(int_exp);
            }
            if is_zero(self.lo) && e > 0.0 {
                let hi = if is_zero(self.hi) {
                    0.0
                } else {
                    pad_up(self.hi.powf(e))
                };
                return checked(0.0, hi);
            }
            if self.lo > 0.0 {
                let (lo, hi) = if e > 0.0 {
                    (pad_down(self.lo.powf(e)).max(0.0), pad_up(self.hi.powf(e)))
                } else {
                    (pad_down(self.hi.powf(e)).max(0.0), pad_up(self.lo.powf(e)))
                };
                return checked(lo, hi);
            }
        }
        if self.lo <= 0.0 {
            return Err(IntervalError::Domain(
                "real power requires positive base interval",
            ));
        }
        self.ln()?.mul(exp)?.exp()
    }

    pub fn tan(self) -> Result<Self, IntervalError> {
        if !self.lo.is_finite() || !self.hi.is_finite() {
            return Err(IntervalError::NonFinite);
        }
        if self.width() >= PI
            || self.lo.abs().max(self.hi.abs()) > 1e12
            || contains_tan_pole(self.lo, self.hi)
        {
            return Err(IntervalError::Domain("tan pole inside interval"));
        }
        checked(pad_down(self.lo.tan()), pad_up(self.hi.tan()))
    }

    pub fn atan(self) -> Result<Self, IntervalError> {
        if !self.lo.is_finite() || !self.hi.is_finite() {
            return Err(IntervalError::NonFinite);
        }
        let lo = pad_down(self.lo.atan()).max(-FRAC_PI_2);
        let hi = pad_up(self.hi.atan()).min(FRAC_PI_2);
        checked(lo, hi)
    }

    pub fn atan2(self, x: Self) -> Result<Self, IntervalError> {
        if !self.lo.is_finite() || !self.hi.is_finite() || !x.lo.is_finite() || !x.hi.is_finite() {
            return Err(IntervalError::NonFinite);
        }
        if x.lo > 0.0 {
            return self.div(x)?.atan();
        }
        if self.lo > 0.0 {
            let ratio = x.div(self)?.atan()?;
            return Self::point(FRAC_PI_2)?.sub(ratio);
        }
        if self.hi < 0.0 {
            let ratio = x.div(self)?.atan()?;
            return Self::point(-FRAC_PI_2)?.sub(ratio);
        }
        checked(-PI, PI)
    }
}
