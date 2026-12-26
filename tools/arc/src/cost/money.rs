use std::fmt::{self, Write as _};
use std::iter::Sum;

use serde::{Serialize, Serializer};

const EXACT_INT_LIMIT: u64 = 1u64 << 53;
const TWO_POW_32: f64 = 4_294_967_296.0;
const EXP_BIAS: u64 = 1023;
const MANT_MASK: u64 = (1u64 << 52) - 1;
const IMPLICIT_BIT: u64 = 1u64 << 52;

fn rounded_f64_to_i64(rounded: f64) -> i64 {
    if !rounded.is_finite() {
        return i64::MAX;
    }
    let bits = rounded.to_bits();
    let neg = (bits >> 63) != 0;
    let exp_bits = (bits >> 52) & 0x7FF;
    if exp_bits < EXP_BIAS {
        return 0;
    }
    let exp = exp_bits.saturating_sub(EXP_BIAS);
    let mant = (bits & MANT_MASK) | IMPLICIT_BIT;
    if exp >= 63 {
        if neg && exp == 63 && mant == IMPLICIT_BIT {
            return i64::MIN;
        }
        return i64::MAX;
    }
    let mag = if exp <= 52 {
        mant >> 52u64.saturating_sub(exp)
    } else {
        mant << exp.saturating_sub(52)
    };
    if neg {
        i64::try_from(mag).map_or(i64::MAX, |value| -value)
    } else {
        i64::try_from(mag).unwrap_or(i64::MAX)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Money(i64);

impl Money {
    pub(super) fn of(value: f64) -> Self {
        Self(rounded_f64_to_i64((value * 100.0).round_ties_even()))
    }

    pub(super) fn times(self, count: u32) -> Self {
        Self(self.0.saturating_mul(i64::from(count)))
    }

    pub(super) fn share(self, percent: f64) -> Self {
        Self::of(self.number() * percent / 100.0)
    }

    pub(super) fn gap(self, other: Self) -> Self {
        Self(self.0.saturating_sub(other.0).saturating_abs())
    }

    fn number(self) -> f64 {
        let mag = self.0.unsigned_abs();
        if mag <= EXACT_INT_LIMIT {
            let lo = u32::try_from(mag & 0xFFFF_FFFF).unwrap_or(0);
            let hi = u32::try_from(mag >> 32).unwrap_or(0);
            let num = f64::from(hi).mul_add(TWO_POW_32, f64::from(lo));
            let val = num / 100.0;
            if self.0 < 0 { -val } else { val }
        } else {
            let mut buf = String::with_capacity(24);
            let sign = if self.0 < 0 { "-" } else { "" };
            if write!(buf, "{sign}{}.{:02}", mag / 100, mag % 100).is_ok() {
                buf.parse().unwrap_or_default()
            } else {
                0.0
            }
        }
    }
}

impl Sum for Money {
    fn sum<I: Iterator<Item = Self>>(all: I) -> Self {
        Self(all.fold(0, |sum, one| sum.saturating_add(one.0)))
    }
}

impl fmt::Display for Money {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sign = if self.0 < 0 { "-" } else { "" };
        let cents = self.0.unsigned_abs();
        write!(out, "{sign}{}.{:02}", cents / 100, cents % 100)
    }
}

impl Serialize for Money {
    fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        to.serialize_f64(self.number())
    }
}
