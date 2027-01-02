use core::cmp::Ordering;
use core::fmt;

use crate::math::error::MathError;
use crate::math::interval::Interval;

const POW2_32: f64 = 4_294_967_296.0;
const MAX_ROOT_STEPS: u32 = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Rational {
    num: i64,
    den: u64,
}

fn gcd(mut a: u128, mut b: u128) -> u128 {
    while b != 0 { (a, b) = (b, a % b); }
    if a == 0 { 1 } else { a }
}

fn is_exact_u64(v: u64) -> bool { v == 0 || 64 - v.leading_zeros() - v.trailing_zeros() <= 53 }

fn u64_to_f64(v: u64) -> f64 {
    let [b0, b1, b2, b3, b4, b5, b6, b7] = v.to_le_bytes();
    f64::from(u32::from_le_bytes([b4, b5, b6, b7])) * POW2_32 + f64::from(u32::from_le_bytes([b0, b1, b2, b3]))
}

fn u64_bounds(v: u64) -> (f64, f64) {
    let a = u64_to_f64(v);
    if is_exact_u64(v) { (a, a) } else { (a.next_down().max(0.0), a.next_up()) }
}

fn finite_iv(iv: Interval) -> Result<Interval, MathError> {
    if iv.lo().is_finite() && iv.hi().is_finite() { Ok(iv) } else { Err(MathError::NonFinite) }
}

fn err_dom(op: &'static str) -> MathError { MathError::DomainError { op } }

fn make_rat(num: i128, den: u128, op: &'static str) -> Result<Rational, MathError> {
    if den == 0 { return Err(MathError::DivisionByZero); }
    if num == 0 { return Ok(Rational::ZERO); }
    let (an, g) = (num.unsigned_abs(), gcd(num.unsigned_abs(), den));
    let r_den = u64::try_from(den / g).ok().ok_or_else(|| err_dom(op))?;
    let mag = i128::try_from(an / g).ok().ok_or_else(|| err_dom(op))?;
    let r_num = i64::try_from(if num < 0 { -mag } else { mag }).ok().ok_or_else(|| err_dom(op))?;
    Ok(Rational { num: r_num, den: r_den })
}

fn s128(mag: u128, neg: bool, op: &'static str) -> Result<i128, MathError> {
    let v = i128::try_from(mag).ok().ok_or_else(|| err_dom(op))?;
    Ok(if neg { -v } else { v })
}

impl Rational {
    pub const ZERO: Self = Self { num: 0, den: 1 };
    pub const ONE: Self = Self { num: 1, den: 1 };

    pub fn new(num: i64, den: i64) -> Result<Self, MathError> {
        if den == 0 { return Err(MathError::DivisionByZero); }
        if num == 0 { return Ok(Self::ZERO); }
        let (n, d) = if den < 0 { (-i128::from(num), -i128::from(den)) } else { (i128::from(num), i128::from(den)) };
        make_rat(n, d.unsigned_abs(), "Rational::new")
    }

    #[must_use]
    pub const fn from_int(n: i64) -> Self { Self { num: n, den: 1 } }
    #[must_use]
    pub const fn num(self) -> i64 { self.num }
    #[must_use]
    pub const fn den(self) -> u64 { self.den }
    #[must_use]
    pub const fn is_zero(self) -> bool { self.num == 0 }
    #[must_use]
    pub const fn is_integer(self) -> bool { self.den == 1 }

    #[must_use]
    pub fn to_f64(self) -> f64 {
        if self.num == 0 { return 0.0; }
        let mag = u64_to_f64(self.num.unsigned_abs());
        let q = if self.den == 1 { mag } else { mag / u64_to_f64(self.den) };
        if self.num < 0 { -q } else { q }
    }

    #[must_use]
    pub fn to_interval(self) -> Interval {
        if self.num == 0 { return Interval::ZERO; }
        let mag = self.num.unsigned_abs();
        let (pl, ph) = if self.den.is_power_of_two() && is_exact_u64(mag) {
            let v = u64_to_f64(mag) / u64_to_f64(self.den);
            (v, v)
        } else {
            let ((nl, nh), (dl, dh)) = (u64_bounds(mag), u64_bounds(self.den));
            ((nl / dh).next_down().max(0.0), (nh / dl).next_up())
        };
        let (lo, hi) = if self.num < 0 { (-ph, -pl) } else { (pl, ph) };
        match Interval::new(lo, hi) { Ok(iv) => iv, Err(_) => Interval::ZERO }
    }

    pub fn checked_neg(self) -> Result<Self, MathError> {
        let num = self.num.checked_neg().ok_or_else(|| err_dom("Rational::checked_neg"))?;
        Ok(Self { num, den: self.den })
    }

    pub fn checked_add(self, rhs: Self) -> Result<Self, MathError> {
        if self.num == 0 { return Ok(rhs); }
        if rhs.num == 0 { return Ok(self); }
        let op = "Rational::checked_add";
        let g = gcd(u128::from(self.den), u128::from(rhs.den));
        let (ld, rd) = (u128::from(self.den) / g, u128::from(rhs.den) / g);
        let t1 = i128::from(self.num).checked_mul(s128(rd, false, op)?).ok_or_else(|| err_dom(op))?;
        let t2 = i128::from(rhs.num).checked_mul(s128(ld, false, op)?).ok_or_else(|| err_dom(op))?;
        make_rat(t1.checked_add(t2).ok_or_else(|| err_dom(op))?, ld * u128::from(rhs.den), op)
    }

    pub fn checked_sub(self, rhs: Self) -> Result<Self, MathError> {
        self.checked_add(rhs.checked_neg()?)
    }

    fn pow_mul_or_div(self, rhs: Self, div: bool) -> Result<Self, MathError> {
        let op = if div { "Rational::checked_div" } else { "Rational::checked_mul" };
        if div && rhs.num == 0 { return Err(MathError::DivisionByZero); }
        if self.num == 0 || rhs.num == 0 { return Ok(Self::ZERO); }
        let (an, ad) = (u128::from(self.num.unsigned_abs()), u128::from(self.den));
        let (bn, bd) = if div { (u128::from(rhs.den), u128::from(rhs.num.unsigned_abs())) } else { (u128::from(rhs.num.unsigned_abs()), u128::from(rhs.den)) };
        let (g1, g2) = (gcd(an, bd), gcd(bn, ad));
        let num = s128((an / g1) * (bn / g2), (self.num < 0) ^ (rhs.num < 0), op)?;
        make_rat(num, (ad / g2) * (bd / g1), op)
    }

    pub fn checked_mul(self, rhs: Self) -> Result<Self, MathError> { self.pow_mul_or_div(rhs, false) }
    pub fn checked_div(self, rhs: Self) -> Result<Self, MathError> { self.pow_mul_or_div(rhs, true) }
}

impl Ord for Rational {
    fn cmp(&self, other: &Self) -> Ordering {
        (i128::from(self.num) * i128::from(other.den))
            .cmp(&(i128::from(other.num) * i128::from(self.den)))
    }
}

impl PartialOrd for Rational {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> { Some(self.cmp(other)) }
}

impl fmt::Display for Rational {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.den == 1 { write!(f, "{}", self.num) } else { write!(f, "{}/{}", self.num, self.den) }
    }
}

fn pow_u64_f64(mut base: f64, mut exp: u64) -> f64 {
    let mut res = 1.0;
    while exp > 0 {
        if exp & 1 == 1 { res *= base; }
        exp >>= 1;
        if exp > 0 { base *= base; }
    }
    res
}

fn pos_f64_pow(base: f64, exp: Rational) -> Result<f64, MathError> {
    let (p, q) = (exp.num().unsigned_abs(), exp.den());
    let mag = match q {
        _ if base == 1.0 => 1.0,
        1 => pow_u64_f64(base, p),
        2 => pow_u64_f64(base.sqrt(), p),
        3 => pow_u64_f64(base.cbrt(), p),
        _ => base.powf(u64_to_f64(p) / u64_to_f64(q)),
    };
    let res = if exp.num() < 0 { 1.0 / mag } else { mag };
    if res.is_finite() { Ok(res) } else { Err(MathError::NonFinite) }
}

pub fn f64_pow_rational(base: f64, exp: Rational) -> Result<f64, MathError> {
    if !base.is_finite() { return Err(MathError::NonFinite); }
    if exp.num() == 0 { return Ok(1.0); }
    if base == 0.0 {
        return if exp.num() < 0 { Err(MathError::DivisionByZero) } else { Ok(0.0) };
    }
    if base < 0.0 {
        if exp.den().is_multiple_of(2) {
            return Err(MathError::DomainError { op: "f64_pow_rational" });
        }
        let mag = pos_f64_pow(-base, exp)?;
        return Ok(if exp.num().unsigned_abs() % 2 == 1 { -mag } else { mag });
    }
    pos_f64_pow(base, exp)
}

fn pow_u64_iv(base: Interval, exp: u64) -> Result<Interval, MathError> {
    if exp == 0 { return Interval::new(1.0, 1.0); }
    if exp == 1 { return Ok(base); }
    let even = exp.is_multiple_of(2);
    let mut res = Interval::new(1.0, 1.0)?;
    let mut b = if even { base.sqr() } else { base };
    let mut e = if even { exp / 2 } else { exp };
    while e > 0 {
        if e & 1 == 1 { res = res * b; }
        e >>= 1;
        if e > 0 { b = if even { b.sqr() } else { b * b }; }
    }
    let lo = if even || base.lo() >= 0.0 { res.lo().max(0.0) } else { res.lo() };
    Interval::new(lo, res.hi())
}

fn decompose_pos_normal(v: f64) -> Option<(u128, i64)> {
    let bits = v.to_bits();
    let eb = (bits >> 52) & 0x7ff;
    if !v.is_finite() || v <= 0.0 || eb == 0 || eb == 0x7ff { return None; }
    let sig = (1_u128 << 52) | u128::from(bits & 0x000f_ffff_ffff_ffff);
    let tz = sig.trailing_zeros();
    Some((sig >> tz, i64::try_from(eb).ok()? - 1075 + i64::from(tz)))
}

fn exact_pow_u128(mut base: u128, mut e: u64) -> Option<u128> {
    let mut res = 1_u128;
    while e > 0 {
        if e & 1 == 1 { res = res.checked_mul(base)?; }
        e >>= 1;
        if e > 0 { base = base.checked_mul(base)?; }
    }
    Some(res)
}

fn is_exact_root(y: f64, q: u64, x: f64) -> bool {
    let (Some((ym, ye)), Some((xm, xe))) = (decompose_pos_normal(y), decompose_pos_normal(x)) else { return false; };
    i128::from(ye).checked_mul(i128::from(q)) == Some(i128::from(xe))
        && exact_pow_u128(ym, q) == Some(xm)
}

fn root_iv(x: f64, q: u64) -> Result<Option<Interval>, MathError> {
    if q == 1 { return Ok(Some(Interval::point(x)?)); }
    if q == 2 { return Ok(Some(Interval::point(x)?.sqrt()?)); }
    let y = if q == 3 { x.cbrt() } else { x.powf(1.0 / u64_to_f64(q)) };
    if !y.is_finite() || y <= 0.0 { return Ok(None); }
    if is_exact_root(y, q, x) { return Ok(Some(Interval::point(y)?)); }
    let (mut lo, mut hi, mut lok, mut hok) = (y.next_down().max(0.0), y.next_up(), false, false);
    for _ in 0..MAX_ROOT_STEPS {
        if !lok {
            if lo == 0.0 || pow_u64_iv(Interval::point(lo)?, q).is_ok_and(|p| p.hi().is_finite() && p.hi() <= x) { lok = true; }
            else { lo = lo.next_down().max(0.0); }
        }
        if !hok {
            if !hi.is_finite() || pow_u64_iv(Interval::point(hi)?, q).is_ok_and(|p| p.lo() >= x) { hok = true; }
            else { hi = hi.next_up(); }
        }
        if lok && hok { break; }
    }
    (lok && hok && hi.is_finite()).then(|| Interval::new(lo, hi)).transpose()
}

fn pos_pt(x: f64, p: u64, q: u64) -> Result<Interval, MathError> {
    if x == 0.0 { return Ok(Interval::ZERO); }
    if x == 1.0 { return Interval::new(1.0, 1.0); }
    if let Some(root) = root_iv(x, q)? { return finite_iv(pow_u64_iv(root, p)?); }
    let ae = make_rat(i128::from(p), u128::from(q), "interval_pow_rational")?;
    let lx = x.ln();
    let pr = Interval::new(lx.next_down().next_down(), lx.next_up().next_up())? * ae.to_interval();
    finite_iv(Interval::new(pr.lo().exp().next_down().next_down().max(0.0), pr.hi().exp().next_up().next_up())?)
}

fn sgn_pt(x: f64, p: u64, q: u64) -> Result<Interval, MathError> {
    if x < 0.0 { Ok(-pos_pt(-x, p, q)?) } else { pos_pt(x, p, q) }
}

fn iv_span(a: f64, b: f64, p: u64, q: u64, odd: bool) -> Result<Interval, MathError> {
    let f = if odd { sgn_pt } else { pos_pt };
    Interval::new(f(a, p, q)?.lo(), f(b, p, q)?.hi())
}

pub fn interval_pow_rational(base: Interval, exp: Rational) -> Result<Interval, MathError> {
    finite_iv(base)?;
    if exp.num() == 0 { return Interval::new(1.0, 1.0); }
    let (p, q, neg) = (exp.num().unsigned_abs(), exp.den(), exp.num() < 0);
    if q == 1 {
        let res = if let Ok(e) = i32::try_from(exp.num()) { base.pow_int(e)? } else {
            if neg && base.contains(0.0) { return Err(MathError::DivisionByZero); }
            let pos = pow_u64_iv(base, p)?;
            if neg { Interval::new(1.0, 1.0)?.try_div(pos)? } else { pos }
        };
        return finite_iv(res);
    }
    if q % 2 == 0 && base.lo() < 0.0 { return Err(err_dom("interval_pow_rational")); }
    if neg && base.contains(0.0) { return Err(MathError::DivisionByZero); }
    let pos = if base.lo() >= 0.0 {
        iv_span(base.lo(), base.hi(), p, q, false)?
    } else if p % 2 == 0 {
        if base.contains(0.0) {
            Interval::new(0.0, pos_pt(-base.lo(), p, q)?.hi().max(pos_pt(base.hi(), p, q)?.hi()))?
        } else {
            iv_span(-base.hi(), -base.lo(), p, q, false)?
        }
    } else {
        iv_span(base.lo(), base.hi(), p, q, true)?
    };
    finite_iv(if neg { Interval::new(1.0, 1.0)?.try_div(pos)? } else { pos })
}
