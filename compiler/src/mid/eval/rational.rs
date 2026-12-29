use core::cmp::Ordering;

use arc_kernel::math::{Interval, MathError, Rational, interval_pow_rational};
use arc_kernel::units::{Quantity, UnitError};

use crate::mid::eval::error::EvalError;
use crate::mid::eval::ops::finite_interval;
use crate::mid::eval::ops::lit::i64_to_f64;
use crate::mid::eval::value::Value;

fn gcd_u128(mut a: u128, mut b: u128) -> u128 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

fn try_math_rat(num: i64, den: u64) -> Option<Rational> {
    let d = i64::try_from(den).ok()?;
    Rational::new(num, d).ok()
}

fn box_rational(r: Rational) -> Value {
    if r.is_integer() {
        Value::Int(r.num())
    } else {
        Value::Rational {
            num: r.num(),
            den: r.den(),
        }
    }
}

fn map_math_err(err: MathError, op: &'static str) -> EvalError {
    match err {
        MathError::DivisionByZero => EvalError::DivisionByZero,
        _ => EvalError::InvalidOperator { op },
    }
}

fn u64_to_f64(value: u64) -> Result<f64, EvalError> {
    if let Ok(small) = u32::try_from(value) {
        return Ok(f64::from(small));
    }
    value.to_string().parse::<f64>().map_err(|parse_err| {
        let _ = parse_err;
        EvalError::InvalidLiteral {
            raw: value.to_string(),
        }
    })
}

pub(crate) fn rational_to_f64(num: i64, den: u64) -> Result<f64, EvalError> {
    if den == 0 {
        return Err(EvalError::DivisionByZero);
    }
    if let Some(r) = try_math_rat(num, den) {
        return Ok(r.to_f64());
    }
    Ok(i64_to_f64(num)? / u64_to_f64(den)?)
}

fn finish_rational(neg: bool, abs_num: u128, abs_den: u128, op: &'static str) -> Result<Value, EvalError> {
    if abs_den == 0 {
        return Err(EvalError::DivisionByZero);
    }
    if abs_num == 0 {
        return Ok(Value::Int(0));
    }
    let g = gcd_u128(abs_num, abs_den);
    let (rn, rd) = (abs_num / g, abs_den / g);
    let pos = i128::try_from(rn).map_err(|conv_err| {
        let _ = conv_err;
        EvalError::InvalidOperator { op }
    })?;
    let signed_i128 = if neg {
        pos.checked_neg().ok_or(EvalError::InvalidOperator { op })?
    } else {
        pos
    };
    let num_i64 = i64::try_from(signed_i128).map_err(|conv_err| {
        let _ = conv_err;
        EvalError::InvalidOperator { op }
    })?;
    if rd == 1 {
        return Ok(Value::Int(num_i64));
    }
    let den_u64 = u64::try_from(rd).map_err(|conv_err| {
        let _ = conv_err;
        EvalError::InvalidOperator { op }
    })?;
    Ok(Value::Rational {
        num: num_i64,
        den: den_u64,
    })
}

pub(crate) fn make_rational(num: i128, den: i128, op: &'static str) -> Result<Value, EvalError> {
    if den == 0 {
        return Err(EvalError::DivisionByZero);
    }
    if let (Ok(n), Ok(d)) = (i64::try_from(num), i64::try_from(den))
        && let Ok(r) = Rational::new(n, d)
    {
        return Ok(box_rational(r));
    }
    finish_rational((num < 0) ^ (den < 0), num.unsigned_abs(), den.unsigned_abs(), op)
}

pub(crate) fn rational_neg(num: i64, den: u64) -> Result<Value, EvalError> {
    if let Some(r) = try_math_rat(num, den) {
        return r
            .checked_neg()
            .map(box_rational)
            .map_err(|err| map_math_err(err, "-"));
    }
    finish_rational(num > 0, u128::from(num.unsigned_abs()), u128::from(den), "-")
}

pub(crate) fn rational_abs(num: i64, den: u64) -> Result<Value, EvalError> {
    finish_rational(false, u128::from(num.unsigned_abs()), u128::from(den), "abs")
}

pub(crate) fn rational_floor(num: i64, den: u64) -> Result<Value, EvalError> {
    if den == 0 {
        return Err(EvalError::DivisionByZero);
    }
    let q = i128::from(num).div_euclid(i128::from(den));
    let v = i64::try_from(q).map_err(|conv_err| {
        let _ = conv_err;
        EvalError::InvalidOperator { op: "floor" }
    })?;
    Ok(Value::Int(v))
}

pub(crate) fn rational_ceil(num: i64, den: u64) -> Result<Value, EvalError> {
    if den == 0 {
        return Err(EvalError::DivisionByZero);
    }
    let (n, d) = (i128::from(num), i128::from(den));
    let q = n.div_euclid(d);
    let out = if n.rem_euclid(d) == 0 {
        q
    } else {
        q.checked_add(1)
            .ok_or(EvalError::InvalidOperator { op: "ceil" })?
    };
    let v = i64::try_from(out).map_err(|conv_err| {
        let _ = conv_err;
        EvalError::InvalidOperator { op: "ceil" }
    })?;
    Ok(Value::Int(v))
}

pub(crate) fn rational_round(num: i64, den: u64) -> Result<Value, EvalError> {
    if den == 0 {
        return Err(EvalError::DivisionByZero);
    }
    let (abs_n, d) = (u128::from(num.unsigned_abs()), u128::from(den));
    let q = abs_n / d;
    let rounded_mag = if (abs_n % d).saturating_mul(2) >= d {
        q.checked_add(1)
            .ok_or(EvalError::InvalidOperator { op: "round" })?
    } else {
        q
    };
    finish_rational(num < 0, rounded_mag, 1, "round")
}

pub(crate) fn cmp_rational_pair(an: i64, ad: u64, bn: i64, bd: u64) -> Ordering {
    if let (Some(ra), Some(rb)) = (try_math_rat(an, ad), try_math_rat(bn, bd)) {
        return ra.cmp(&rb);
    }
    let sign_ord = an.cmp(&0).cmp(&bn.cmp(&0));
    if sign_ord != Ordering::Equal || an == 0 {
        return sign_ord;
    }
    let lhs = u128::from(an.unsigned_abs()) * u128::from(bd);
    let rhs = u128::from(bn.unsigned_abs()) * u128::from(ad);
    if an > 0 { lhs.cmp(&rhs) } else { rhs.cmp(&lhs) }
}

fn add_sub_fallback(a: (i64, u64), b_num: i128, b_den: u128, op: &'static str) -> Result<Value, EvalError> {
    let g = gcd_u128(u128::from(a.1), b_den);
    let (ad_r, bd_r) = (u128::from(a.1) / g, b_den / g);
    let t1 = i128::from(a.0)
        .checked_mul(i128::try_from(bd_r).map_err(|err| {
            let _ = err;
            EvalError::InvalidOperator { op }
        })?)
        .ok_or(EvalError::InvalidOperator { op })?;
    let t2 = b_num
        .checked_mul(i128::try_from(ad_r).map_err(|err| {
            let _ = err;
            EvalError::InvalidOperator { op }
        })?)
        .ok_or(EvalError::InvalidOperator { op })?;
    let num = t1.checked_add(t2).ok_or(EvalError::InvalidOperator { op })?;
    let den = ad_r
        .checked_mul(b_den)
        .ok_or(EvalError::InvalidOperator { op })?;
    finish_rational(num < 0, num.unsigned_abs(), den, op)
}

pub(crate) fn rational_add(a: (i64, u64), b: (i64, u64)) -> Result<Value, EvalError> {
    if a.1 == 0 || b.1 == 0 {
        return Err(EvalError::DivisionByZero);
    }
    if let (Some(ra), Some(rb)) = (try_math_rat(a.0, a.1), try_math_rat(b.0, b.1)) {
        return ra
            .checked_add(rb)
            .map(box_rational)
            .map_err(|err| map_math_err(err, "+"));
    }
    add_sub_fallback(a, i128::from(b.0), u128::from(b.1), "+")
}

pub(crate) fn rational_sub(a: (i64, u64), b: (i64, u64)) -> Result<Value, EvalError> {
    if a.1 == 0 || b.1 == 0 {
        return Err(EvalError::DivisionByZero);
    }
    if let (Some(ra), Some(rb)) = (try_math_rat(a.0, a.1), try_math_rat(b.0, b.1)) {
        return ra
            .checked_sub(rb)
            .map(box_rational)
            .map_err(|err| map_math_err(err, "-"));
    }
    let neg_bn = i128::from(b.0)
        .checked_neg()
        .ok_or(EvalError::InvalidOperator { op: "-" })?;
    add_sub_fallback(a, neg_bn, u128::from(b.1), "-")
}

fn mul_div_fallback(a: (i64, u64), b: (i64, u64), div: bool, op: &'static str) -> Result<Value, EvalError> {
    let neg = (a.0 < 0) ^ (b.0 < 0);
    let (an, ad) = (u128::from(a.0.unsigned_abs()), u128::from(a.1));
    let (bn, bd) = if div {
        (u128::from(b.1), u128::from(b.0.unsigned_abs()))
    } else {
        (u128::from(b.0.unsigned_abs()), u128::from(b.1))
    };
    let (g1, g2) = (gcd_u128(an, bd), gcd_u128(bn, ad));
    let num = (an / g1)
        .checked_mul(bn / g2)
        .ok_or(EvalError::InvalidOperator { op })?;
    let den = (ad / g2)
        .checked_mul(bd / g1)
        .ok_or(EvalError::InvalidOperator { op })?;
    finish_rational(neg, num, den, op)
}

pub(crate) fn rational_mul(a: (i64, u64), b: (i64, u64)) -> Result<Value, EvalError> {
    if a.1 == 0 || b.1 == 0 {
        return Err(EvalError::DivisionByZero);
    }
    if let (Some(ra), Some(rb)) = (try_math_rat(a.0, a.1), try_math_rat(b.0, b.1)) {
        return ra
            .checked_mul(rb)
            .map(box_rational)
            .map_err(|err| map_math_err(err, "*"));
    }
    mul_div_fallback(a, b, false, "*")
}

pub(crate) fn rational_div(a: (i64, u64), b: (i64, u64)) -> Result<Value, EvalError> {
    if b.0 == 0 || a.1 == 0 || b.1 == 0 {
        return Err(EvalError::DivisionByZero);
    }
    if let (Some(ra), Some(rb)) = (try_math_rat(a.0, a.1), try_math_rat(b.0, b.1)) {
        return ra
            .checked_div(rb)
            .map(box_rational)
            .map_err(|err| map_math_err(err, "/"));
    }
    mul_div_fallback(a, b, true, "/")
}

pub(crate) fn rational_pow_int(num: i64, den: u64, exp: i64) -> Result<Value, EvalError> {
    if den == 0 {
        return Err(EvalError::DivisionByZero);
    }
    if exp == 0 {
        return Ok(Value::Int(1));
    }
    if num == 0 {
        if exp < 0 {
            return Err(EvalError::DivisionByZero);
        }
        return Ok(Value::Int(0));
    }
    let abs_exp = u32::try_from(exp.unsigned_abs()).ok();
    let (base_n, base_d) = if exp < 0 {
        (u128::from(den), u128::from(num.unsigned_abs()))
    } else {
        (u128::from(num.unsigned_abs()), u128::from(den))
    };
    let neg = num < 0 && exp.unsigned_abs() % 2 == 1;
    if let Some(e) = abs_exp
        && let (Some(pn), Some(pd)) = (base_n.checked_pow(e), base_d.checked_pow(e))
        && let Ok(val) = finish_rational(neg, pn, pd, "^")
    {
        return Ok(val);
    }
    Ok(Value::Qty(Quantity::dimensionless(
        rational_to_f64(num, den)?.powf(i64_to_f64(exp)?),
    )?))
}

pub(crate) fn eval_pow_qty_rational(q: Quantity, num: i64, den: u64) -> Result<Value, EvalError> {
    if q.is_affine {
        return Err(EvalError::Unit(UnitError::AffineMulDiv { dims: q.dims }));
    }
    if den == 0 {
        return Err(EvalError::DivisionByZero);
    }
    if q.base == 0.0 && num < 0 {
        return Err(EvalError::DivisionByZero);
    }
    if q.dims.is_dimensionless() {
        let exp = rational_to_f64(num, den)?;
        let out = if q.base < 0.0 && den % 2 == 1 {
            let mag = q.base.abs().powf(exp);
            if num.unsigned_abs() % 2 == 0 { mag } else { -mag }
        } else {
            q.base.powf(exp)
        };
        return Ok(Value::Qty(Quantity::dimensionless(out)?));
    }
    let n = i16::try_from(num).map_err(|conv_err| {
        let _ = conv_err;
        EvalError::InvalidOperator { op: "^" }
    })?;
    let d = i16::try_from(den).map_err(|conv_err| {
        let _ = conv_err;
        EvalError::InvalidOperator { op: "^" }
    })?;
    if q.base < 0.0 && d % 2 != 0 {
        let dims = q.dims.checked_pow_rational(n, d)?;
        let exp = f64::from(n) / f64::from(d);
        let mag = q.base.abs().powf(exp);
        let signed = if n % 2 == 0 { mag } else { -mag };
        return Ok(Value::Qty(Quantity::new(signed, dims, false)?));
    }
    Ok(Value::Qty(q.checked_pow_rational(n, d)?))
}

fn signed_rat_pow(x: f64, num: i64, exp: f64) -> f64 {
    if x < 0.0 {
        let mag = x.abs().powf(exp);
        if num.unsigned_abs() % 2 == 0 { mag } else { -mag }
    } else {
        x.powf(exp)
    }
}

pub(crate) fn eval_pow_interval_rational(
    iv: Interval,
    num: i64,
    den: u64,
) -> Result<Value, EvalError> {
    if den == 0 {
        return Err(EvalError::DivisionByZero);
    }
    if let Some(r) = try_math_rat(num, den) {
        let out = interval_pow_rational(iv, r).map_err(|err| match err {
            MathError::DivisionByZero => EvalError::DivisionByZero,
            _ => EvalError::Unit(UnitError::NonFiniteValue),
        })?;
        return Ok(Value::Interval(finite_interval(out)?));
    }
    if num == 0 {
        return Ok(Value::Interval(finite_interval(Interval::point(1.0)?)?));
    }
    if num < 0 && iv.contains(0.0) {
        return Err(EvalError::DivisionByZero);
    }
    if iv.lo() < 0.0 && den % 2 == 0 {
        return Err(EvalError::Unit(UnitError::NonFiniteValue));
    }
    let exp = rational_to_f64(num, den)?;
    let (a, b) = (signed_rat_pow(iv.lo(), num, exp), signed_rat_pow(iv.hi(), num, exp));
    if iv.lo() == iv.hi() {
        return Ok(Value::Interval(finite_interval(Interval::point(a)?)?));
    }
    let (raw_lo, raw_hi) = if iv.lo() < 0.0 && iv.hi() > 0.0 && num > 0 && num.unsigned_abs() % 2 == 0 {
        (0.0, a.max(b))
    } else if iv.lo() < 0.0 && iv.hi() > 0.0 && num < 0 {
        return Err(EvalError::DivisionByZero);
    } else {
        (a.min(b), a.max(b))
    };
    if !raw_lo.is_finite() || !raw_hi.is_finite() {
        return Err(EvalError::Unit(UnitError::NonFiniteValue));
    }
    Ok(Value::Interval(finite_interval(Interval::new(
        raw_lo.next_down(),
        raw_hi.next_up(),
    )?)?))
}
