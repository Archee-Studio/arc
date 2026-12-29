use core::cmp::Ordering;

use arc_math::Interval;
use arc_units::{Quantity, UnitError};

use crate::error::EvalError;
use crate::ops::finite_interval;
use crate::ops::lit::i64_to_f64;
use crate::value::Value;

pub(crate) fn gcd_u128(mut a: u128, mut b: u128) -> u128 {
    while b != 0 {
        let r = a % b;
        a = b;
        b = r;
    }
    a
}

pub(crate) fn u64_to_f64(value: u64) -> Result<f64, EvalError> {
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
    let rn = abs_num / g;
    let rd = abs_den / g;
    let signed_i128 = if neg {
        let pos = i128::try_from(rn).map_err(|conv_err| {
            let _ = conv_err;
            EvalError::InvalidOperator { op }
        })?;
        pos.checked_neg().ok_or(EvalError::InvalidOperator { op })?
    } else {
        i128::try_from(rn).map_err(|conv_err| {
            let _ = conv_err;
            EvalError::InvalidOperator { op }
        })?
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
    let neg = (num < 0) ^ (den < 0);
    finish_rational(neg, num.unsigned_abs(), den.unsigned_abs(), op)
}

pub(crate) fn rational_neg(num: i64, den: u64) -> Result<Value, EvalError> {
    let neg = num > 0;
    let abs_num = u128::from(num.unsigned_abs());
    let abs_den = u128::from(den);
    finish_rational(neg, abs_num, abs_den, "-")
}

pub(crate) fn rational_abs(num: i64, den: u64) -> Result<Value, EvalError> {
    let abs_num = u128::from(num.unsigned_abs());
    let abs_den = u128::from(den);
    finish_rational(false, abs_num, abs_den, "abs")
}

pub(crate) fn rational_floor(num: i64, den: u64) -> Result<Value, EvalError> {
    if den == 0 {
        return Err(EvalError::DivisionByZero);
    }
    let n = i128::from(num);
    let d = i128::from(den);
    let q = n.div_euclid(d);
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
    let n = i128::from(num);
    let d = i128::from(den);
    let q = n.div_euclid(d);
    let r = n.rem_euclid(d);
    let out = if r == 0 {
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
    let abs_n = u128::from(num.unsigned_abs());
    let d = u128::from(den);
    let q = abs_n / d;
    let r = abs_n % d;
    let rounded_mag = if r.saturating_mul(2) >= d {
        q.checked_add(1)
            .ok_or(EvalError::InvalidOperator { op: "round" })?
    } else {
        q
    };
    finish_rational(num < 0, rounded_mag, 1, "round")
}

pub(crate) fn cmp_rational_pair(an: i64, ad: u64, bn: i64, bd: u64) -> Ordering {
    let a_sign = an.cmp(&0);
    let b_sign = bn.cmp(&0);
    let sign_ord = a_sign.cmp(&b_sign);
    if sign_ord != Ordering::Equal {
        return sign_ord;
    }
    if an == 0 {
        return Ordering::Equal;
    }
    let lhs = u128::from(an.unsigned_abs()) * u128::from(bd);
    let rhs = u128::from(bn.unsigned_abs()) * u128::from(ad);
    if an > 0 {
        lhs.cmp(&rhs)
    } else {
        rhs.cmp(&lhs)
    }
}

pub(crate) fn rational_add(a: (i64, u64), b: (i64, u64)) -> Result<Value, EvalError> {
    let (an, ad) = a;
    let (bn, bd) = b;
    if ad == 0 || bd == 0 {
        return Err(EvalError::DivisionByZero);
    }
    let g = gcd_u128(u128::from(ad), u128::from(bd));
    let ad_r = u128::from(ad) / g;
    let bd_r = u128::from(bd) / g;
    let t1 = i128::from(an)
        .checked_mul(i128::try_from(bd_r).map_err(|err| {
            let _ = err;
            EvalError::InvalidOperator { op: "+" }
        })?)
        .ok_or(EvalError::InvalidOperator { op: "+" })?;
    let t2 = i128::from(bn)
        .checked_mul(i128::try_from(ad_r).map_err(|err| {
            let _ = err;
            EvalError::InvalidOperator { op: "+" }
        })?)
        .ok_or(EvalError::InvalidOperator { op: "+" })?;
    let num = t1
        .checked_add(t2)
        .ok_or(EvalError::InvalidOperator { op: "+" })?;
    let den = ad_r
        .checked_mul(u128::from(bd))
        .ok_or(EvalError::InvalidOperator { op: "+" })?;
    finish_rational(num < 0, num.unsigned_abs(), den, "+")
}

pub(crate) fn rational_sub(a: (i64, u64), b: (i64, u64)) -> Result<Value, EvalError> {
    let neg_bn = i128::from(b.0)
        .checked_neg()
        .ok_or(EvalError::InvalidOperator { op: "-" })?;
    if b.1 == 0 || a.1 == 0 {
        return Err(EvalError::DivisionByZero);
    }
    let g = gcd_u128(u128::from(a.1), u128::from(b.1));
    let ad_r = u128::from(a.1) / g;
    let bd_r = u128::from(b.1) / g;
    let t1 = i128::from(a.0)
        .checked_mul(i128::try_from(bd_r).map_err(|err| {
            let _ = err;
            EvalError::InvalidOperator { op: "-" }
        })?)
        .ok_or(EvalError::InvalidOperator { op: "-" })?;
    let t2 = neg_bn
        .checked_mul(i128::try_from(ad_r).map_err(|err| {
            let _ = err;
            EvalError::InvalidOperator { op: "-" }
        })?)
        .ok_or(EvalError::InvalidOperator { op: "-" })?;
    let num = t1
        .checked_add(t2)
        .ok_or(EvalError::InvalidOperator { op: "-" })?;
    let den = ad_r
        .checked_mul(u128::from(b.1))
        .ok_or(EvalError::InvalidOperator { op: "-" })?;
    finish_rational(num < 0, num.unsigned_abs(), den, "-")
}

pub(crate) fn rational_mul(a: (i64, u64), b: (i64, u64)) -> Result<Value, EvalError> {
    if a.1 == 0 || b.1 == 0 {
        return Err(EvalError::DivisionByZero);
    }
    let neg = (a.0 < 0) ^ (b.0 < 0);
    let a_num = u128::from(a.0.unsigned_abs());
    let b_num = u128::from(b.0.unsigned_abs());
    let a_den = u128::from(a.1);
    let b_den = u128::from(b.1);
    let g1 = gcd_u128(a_num, b_den);
    let g2 = gcd_u128(b_num, a_den);
    let num = (a_num / g1)
        .checked_mul(b_num / g2)
        .ok_or(EvalError::InvalidOperator { op: "*" })?;
    let den = (a_den / g2)
        .checked_mul(b_den / g1)
        .ok_or(EvalError::InvalidOperator { op: "*" })?;
    finish_rational(neg, num, den, "*")
}

pub(crate) fn rational_div(a: (i64, u64), b: (i64, u64)) -> Result<Value, EvalError> {
    if b.0 == 0 || a.1 == 0 || b.1 == 0 {
        return Err(EvalError::DivisionByZero);
    }
    let neg = (a.0 < 0) ^ (b.0 < 0);
    let a_num = u128::from(a.0.unsigned_abs());
    let b_num = u128::from(b.0.unsigned_abs());
    let a_den = u128::from(a.1);
    let b_den = u128::from(b.1);
    let g1 = gcd_u128(a_num, b_num);
    let g2 = gcd_u128(b_den, a_den);
    let num = (a_num / g1)
        .checked_mul(b_den / g2)
        .ok_or(EvalError::InvalidOperator { op: "/" })?;
    let den = (a_den / g2)
        .checked_mul(b_num / g1)
        .ok_or(EvalError::InvalidOperator { op: "/" })?;
    finish_rational(neg, num, den, "/")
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
        if num.unsigned_abs() % 2 == 0 {
            mag
        } else {
            -mag
        }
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
    if num == 0 {
        return Ok(Value::Interval(finite_interval(Interval::point(1.0)?)?));
    }
    if den == 1 {
        let exp = i32::try_from(num).map_err(|conv_err| {
            let _ = conv_err;
            EvalError::InvalidOperator { op: "^" }
        })?;
        if exp < 0 && iv.contains(0.0) {
            return Err(EvalError::DivisionByZero);
        }
        return Ok(Value::Interval(finite_interval(iv.pow_int(exp)?)?));
    }
    if num < 0 && iv.contains(0.0) {
        return Err(EvalError::DivisionByZero);
    }
    if num == 1 && den == 2 {
        return Ok(Value::Interval(finite_interval(iv.sqrt()?)?));
    }
    if num == -1 && den == 2 {
        if iv.lo() <= 0.0 {
            return Err(EvalError::Unit(UnitError::NonFiniteValue));
        }
        let s = finite_interval(iv.sqrt()?)?;
        return Ok(Value::Interval(finite_interval(
            Interval::point(1.0)?.try_div(s)?,
        )?));
    }
    if iv.lo() < 0.0 && den % 2 == 0 {
        return Err(EvalError::Unit(UnitError::NonFiniteValue));
    }
    let exp = rational_to_f64(num, den)?;
    let a = signed_rat_pow(iv.lo(), num, exp);
    let b = signed_rat_pow(iv.hi(), num, exp);
    if iv.lo() == iv.hi() {
        return Ok(Value::Interval(finite_interval(Interval::point(a)?)?));
    }
    let (raw_lo, raw_hi) = if iv.lo() < 0.0 && iv.hi() > 0.0 && num > 0 && num.unsigned_abs() % 2 == 0
    {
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
