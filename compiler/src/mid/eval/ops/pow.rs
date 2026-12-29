use arc_kernel::units::{Quantity, UnitError};

use crate::mid::eval::error::EvalError;
use crate::mid::eval::ops::finite_interval;
use crate::mid::eval::ops::lit::{f64_to_small_rational, i64_to_f64};
use crate::mid::eval::rational::{
    eval_pow_interval_rational, eval_pow_qty_rational, rational_pow_int, rational_to_f64,
};
use crate::mid::eval::value::Value;

fn eval_pow_qty(q: Quantity, exp: Quantity) -> Result<Value, EvalError> {
    if q.is_affine {
        return Err(EvalError::Unit(UnitError::AffineMulDiv { dims: q.dims }));
    }
    if q.base == 0.0 && exp.base < 0.0 {
        return Err(EvalError::DivisionByZero);
    }
    if q.dims.is_dimensionless() {
        return Ok(Value::Qty(Quantity::dimensionless(q.base.powf(exp.base))?));
    }
    let Some((num, den)) = f64_to_small_rational(exp.base) else {
        return Err(EvalError::InvalidOperator { op: "^" });
    };
    if den == 1 {
        Ok(Value::Qty(q.checked_pow_int(num)?))
    } else {
        Ok(Value::Qty(q.checked_pow_rational(num, den)?))
    }
}

pub(crate) fn eval_pow(lhs: Value, rhs: Value) -> Result<Value, EvalError> {
    match (lhs, rhs) {
        (Value::Int(a), Value::Int(b)) => {
            if b < 0 {
                if a == 0 {
                    return Err(EvalError::DivisionByZero);
                }
                return rational_pow_int(a, 1, b);
            }
            let exp = u32::try_from(b).map_err(|conv_err| {
                let _ = conv_err;
                EvalError::InvalidOperator { op: "^" }
            })?;
            a.checked_pow(exp)
                .map(Value::Int)
                .ok_or(EvalError::InvalidOperator { op: "^" })
        }
        (Value::Rational { num, den }, Value::Int(b)) => rational_pow_int(num, den, b),
        (Value::Int(a), Value::Rational { num, den }) => {
            let base = Quantity::dimensionless(i64_to_f64(a)?)?;
            eval_pow_qty_rational(base, num, den)
        }
        (Value::Rational { num: an, den: ad }, Value::Rational { num: bn, den: bd }) => {
            let base = Quantity::dimensionless(rational_to_f64(an, ad)?)?;
            eval_pow_qty_rational(base, bn, bd)
        }
        (Value::Rational { num, den }, Value::Qty(exp))
            if exp.dims.is_dimensionless() && !exp.is_affine =>
        {
            let base = Quantity::dimensionless(rational_to_f64(num, den)?)?;
            eval_pow_qty(base, exp)
        }
        (Value::Int(a), Value::Qty(exp)) if exp.dims.is_dimensionless() && !exp.is_affine => {
            if a == 0 && exp.base < 0.0 {
                return Err(EvalError::DivisionByZero);
            }
            Ok(Value::Qty(Quantity::dimensionless(
                i64_to_f64(a)?.powf(exp.base),
            )?))
        }
        (Value::Qty(q), Value::Int(n)) => {
            if q.is_affine {
                return Err(EvalError::Unit(UnitError::AffineMulDiv { dims: q.dims }));
            }
            if q.base == 0.0 && n < 0 {
                return Err(EvalError::DivisionByZero);
            }
            let exp = i16::try_from(n).map_err(|conv_err| {
                let _ = conv_err;
                EvalError::InvalidOperator { op: "^" }
            })?;
            Ok(Value::Qty(q.checked_pow_int(exp)?))
        }
        (Value::Qty(q), Value::Rational { num, den }) => eval_pow_qty_rational(q, num, den),
        (Value::Interval(iv), Value::Int(n)) => {
            let exp = i32::try_from(n).map_err(|conv_err| {
                let _ = conv_err;
                EvalError::InvalidOperator { op: "^" }
            })?;
            if exp < 0 && iv.contains(0.0) {
                return Err(EvalError::DivisionByZero);
            }
            Ok(Value::Interval(finite_interval(iv.pow_int(exp)?)?))
        }
        (Value::Interval(iv), Value::Rational { num, den }) => {
            eval_pow_interval_rational(iv, num, den)
        }
        (Value::Interval(iv), Value::Qty(exp)) if exp.dims.is_dimensionless() && !exp.is_affine => {
            if (exp.base - 0.5).abs() <= 1e-12 {
                return Ok(Value::Interval(finite_interval(iv.sqrt()?)?));
            }
            if let Some((num, 1)) = f64_to_small_rational(exp.base) {
                let e = i32::from(num);
                if e < 0 && iv.contains(0.0) {
                    return Err(EvalError::DivisionByZero);
                }
                return Ok(Value::Interval(finite_interval(iv.pow_int(e)?)?));
            }
            Err(EvalError::InvalidOperator { op: "^" })
        }
        (Value::Qty(q), Value::Qty(exp)) if exp.dims.is_dimensionless() && !exp.is_affine => {
            eval_pow_qty(q, exp)
        }
        _ => Err(EvalError::InvalidOperator { op: "^" }),
    }
}
