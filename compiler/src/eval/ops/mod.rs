pub(crate) mod lit;
pub(crate) mod math;
pub(crate) mod pow;

use crate::syntax::{BinaryOp, UnaryOp};
use arc_kernel::units::{Dims, Quantity, UnitError};

use crate::eval::band::{Band, fitted_band};
use crate::eval::error::EvalError;
use crate::eval::ops::lit::i64_to_f64;
use crate::eval::ops::pow::eval_pow;
use crate::eval::rational::{
    cmp_rational_pair, make_rational, rational_add, rational_div, rational_mul, rational_neg,
    rational_sub, rational_to_f64,
};
use crate::eval::value::Value;

fn is_linear_zero_compat(n: i64, q: Quantity) -> bool {
    n == 0 && !q.is_affine && q.dims != Dims::TEMPERATURE
}

fn zero_like(q: Quantity) -> Result<Quantity, EvalError> {
    Ok(Quantity::new(0.0, q.dims, false)?)
}

pub(crate) fn eval_unary(op: UnaryOp, value: Value) -> Result<Value, EvalError> {
    let value = value.bare();
    match (op, value) {
        (UnaryOp::Neg, Value::Int(n)) => n
            .checked_neg()
            .map(Value::Int)
            .ok_or(EvalError::InvalidOperator { op: "-" }),
        (UnaryOp::Neg, Value::Rational { num, den }) => rational_neg(num, den),
        (UnaryOp::Neg, Value::Qty(q)) => Ok(Value::Qty(q.scale(-1.0)?)),
        (UnaryOp::Neg, Value::Interval(band)) => {
            Ok(Value::Interval(Band::new(-*band, band.nominal().scale(-1.0)?)?))
        },
        (UnaryOp::Not, Value::Bool(b)) => Ok(Value::Bool(!b)),
        (UnaryOp::Neg, _) => Err(EvalError::InvalidOperator { op: "-" }),
        (UnaryOp::Not, _) => Err(EvalError::InvalidOperator { op: "!" }),
    }
}

pub(crate) fn value_to_scalar(value: &Value) -> Result<f64, EvalError> {
    match value {
        Value::Int(n) => i64_to_f64(*n),
        Value::Rational { num, den } => rational_to_f64(*num, *den),
        Value::Qty(q) if q.dims.is_dimensionless() && !q.is_affine => Ok(q.base),
        Value::Qty(q) => Err(EvalError::Unit(UnitError::DimensionMismatch {
            expected: Dims::DIMENSIONLESS,
            actual: q.dims,
        })),
        other => Err(EvalError::TypeMismatch {
            expected: "number",
            actual: other.kind_name(),
        }),
    }
}

pub(crate) fn value_to_numeric_qty(value: &Value) -> Result<Quantity, EvalError> {
    match value {
        Value::Qty(q) | Value::Fitted { size: q, .. } => Ok(*q),
        Value::Int(n) => Ok(Quantity::dimensionless(i64_to_f64(*n)?)?),
        Value::Rational { num, den } => Ok(Quantity::dimensionless(rational_to_f64(*num, *den)?)?),
        other => Err(EvalError::TypeMismatch {
            expected: "quantity",
            actual: other.kind_name(),
        }),
    }
}

pub(crate) fn banded(value: &Value) -> Result<Band, EvalError> {
    match value {
        Value::Interval(band) => Ok(*band),
        other => Band::point(value_to_numeric_qty(other)?),
    }
}

fn pair(lhs: &Value, rhs: &Value) -> Result<Option<(Band, Band)>, EvalError> {
    let is_band = |value: &Value| matches!(value, Value::Interval(_));
    if !is_band(lhs) && !is_band(rhs) {
        return Ok(None);
    }
    let zero = |value: &Value, other: Band| match value {
        Value::Int(0) => Band::point(zero_like(other.nominal())?),
        _ => banded(value),
    };
    Ok(Some(match (lhs, rhs) {
        (Value::Interval(a), b) => (*a, zero(b, *a)?),
        (a, b) => {
            let b = banded(b)?;
            (zero(a, b)?, b)
        }
    }))
}

fn eval_bands(op: BinaryOp, a: Band, b: Band) -> Result<Value, EvalError> {
    let (x, y) = (a.nominal(), b.nominal());
    let (range, nominal) = match op {
        BinaryOp::Lt => return Ok(Value::Bool(a.order(&b)?.is_some_and(core::cmp::Ordering::is_lt))),
        BinaryOp::Gt => return Ok(Value::Bool(a.order(&b)?.is_some_and(core::cmp::Ordering::is_gt))),
        BinaryOp::Le => return Ok(Value::Bool(a.never_above(&b)?)),
        BinaryOp::Ge => return Ok(Value::Bool(b.never_above(&a)?)),
        BinaryOp::Add => (*a + *b, x.checked_add(y)?),
        BinaryOp::Sub => (*a - *b, x.checked_sub(y)?),
        BinaryOp::Mul => (*a * *b, x.checked_mul(y)?),
        BinaryOp::Div if b.contains(0.0) => return Err(EvalError::DivisionByZero),
        BinaryOp::Div => (a.try_div(*b)?, x.checked_div(y)?),
        _ => return Err(EvalError::InvalidOperator { op: "a size with a tolerance" }),
    };
    Ok(Value::Interval(Band::new(range, nominal)?))
}

pub(crate) fn values_equal(lhs: &Value, rhs: &Value) -> Result<bool, EvalError> {
    match (lhs, rhs) {
        (Value::Bool(a), Value::Bool(b)) => Ok(a == b),
        (Value::Int(a), Value::Int(b)) => Ok(a == b),
        (Value::Rational { num: an, den: ad }, Value::Rational { num: bn, den: bd }) => {
            Ok(cmp_rational_pair(*an, *ad, *bn, *bd).is_eq())
        }
        (Value::Rational { num, den }, Value::Int(b))
        | (Value::Int(b), Value::Rational { num, den }) => {
            Ok(cmp_rational_pair(*num, *den, *b, 1).is_eq())
        }
        (Value::Text(a), Value::Text(b)) => Ok(a == b),
        (Value::Variant(a), Value::Variant(b)) => Ok(a == b),
        (Value::Qty(a), Value::Qty(b)) => {
            if a.dims != b.dims {
                return Err(EvalError::Unit(UnitError::DimensionMismatch {
                    expected: a.dims,
                    actual: b.dims,
                }));
            }
            Ok(a.base == b.base)
        }
        (Value::Int(a), Value::Qty(b)) | (Value::Qty(b), Value::Int(a)) => {
            if b.dims.is_dimensionless() {
                return Ok(i64_to_f64(*a)? == b.base);
            }
            if is_linear_zero_compat(*a, *b) {
                return Ok(b.base == 0.0);
            }
            Err(EvalError::Unit(UnitError::DimensionMismatch {
                expected: Dims::DIMENSIONLESS,
                actual: b.dims,
            }))
        }
        (Value::Rational { num, den }, Value::Qty(b))
        | (Value::Qty(b), Value::Rational { num, den }) => {
            if b.dims.is_dimensionless() {
                return Ok(rational_to_f64(*num, *den)? == b.base);
            }
            Err(EvalError::Unit(UnitError::DimensionMismatch {
                expected: Dims::DIMENSIONLESS,
                actual: b.dims,
            }))
        }
        (Value::Interval(a), Value::Interval(b)) => Ok(a == b),
        (
            Value::Range {
                lo: a_lo,
                hi: a_hi,
                inclusive: a_inc,
                dims: a_dims,
            },
            Value::Range {
                lo: b_lo,
                hi: b_hi,
                inclusive: b_inc,
                dims: b_dims,
            },
        ) => Ok(a_lo == b_lo && a_hi == b_hi && a_inc == b_inc && a_dims == b_dims),
        (Value::PartInstance(a), Value::PartInstance(b)) => Ok(a == b),
        (Value::List(a), Value::List(b)) => {
            if a.len() != b.len() {
                return Ok(false);
            }
            for (x, y) in a.iter().zip(b.iter()) {
                if !values_equal(x, y)? {
                    return Ok(false);
                }
            }
            Ok(true)
        }
        _ => Ok(false),
    }
}

pub(crate) fn compare_order(lhs: &Value, rhs: &Value) -> Result<core::cmp::Ordering, EvalError> {
    match (lhs, rhs) {
        (Value::Int(a), Value::Int(b)) => Ok(a.cmp(b)),
        (Value::Rational { num: an, den: ad }, Value::Rational { num: bn, den: bd }) => {
            Ok(cmp_rational_pair(*an, *ad, *bn, *bd))
        }
        (Value::Rational { num, den }, Value::Int(b)) => Ok(cmp_rational_pair(*num, *den, *b, 1)),
        (Value::Int(a), Value::Rational { num, den }) => Ok(cmp_rational_pair(*a, 1, *num, *den)),
        (Value::Text(a), Value::Text(b)) => Ok(a.cmp(b)),
        (Value::Qty(a), Value::Qty(b)) => {
            if a.dims != b.dims {
                return Err(EvalError::Unit(UnitError::DimensionMismatch {
                    expected: a.dims,
                    actual: b.dims,
                }));
            }
            a.base
                .partial_cmp(&b.base)
                .ok_or(EvalError::InvalidOperator { op: "cmp" })
        }
        (Value::Int(a), Value::Qty(b)) => {
            if !b.dims.is_dimensionless() && !is_linear_zero_compat(*a, *b) {
                return Err(EvalError::Unit(UnitError::DimensionMismatch {
                    expected: Dims::DIMENSIONLESS,
                    actual: b.dims,
                }));
            }
            i64_to_f64(*a)?
                .partial_cmp(&b.base)
                .ok_or(EvalError::InvalidOperator { op: "cmp" })
        }
        (Value::Qty(a), Value::Int(b)) => {
            if !a.dims.is_dimensionless() && !is_linear_zero_compat(*b, *a) {
                return Err(EvalError::Unit(UnitError::DimensionMismatch {
                    expected: Dims::DIMENSIONLESS,
                    actual: a.dims,
                }));
            }
            a.base
                .partial_cmp(&i64_to_f64(*b)?)
                .ok_or(EvalError::InvalidOperator { op: "cmp" })
        }
        (Value::Rational { num, den }, Value::Qty(b)) => {
            if !b.dims.is_dimensionless() {
                return Err(EvalError::Unit(UnitError::DimensionMismatch {
                    expected: Dims::DIMENSIONLESS,
                    actual: b.dims,
                }));
            }
            rational_to_f64(*num, *den)?
                .partial_cmp(&b.base)
                .ok_or(EvalError::InvalidOperator { op: "cmp" })
        }
        (Value::Qty(a), Value::Rational { num, den }) => {
            if !a.dims.is_dimensionless() {
                return Err(EvalError::Unit(UnitError::DimensionMismatch {
                    expected: Dims::DIMENSIONLESS,
                    actual: a.dims,
                }));
            }
            a.base
                .partial_cmp(&rational_to_f64(*num, *den)?)
                .ok_or(EvalError::InvalidOperator { op: "cmp" })
        }
        _ => Err(EvalError::InvalidOperator { op: "cmp" }),
    }
}

fn promote_single_fit(value: Value) -> Value {
    if let Value::Fitted { size, ref hole, ref shaft } = value
        && let Some(band) = fitted_band(size, hole, shaft)
    {
        return Value::Interval(band);
    }
    value.bare()
}

pub(crate) fn eval_binary(op: BinaryOp, lhs: Value, rhs: Value) -> Result<Value, EvalError> {
    let (lhs, rhs) = if matches!(
        op,
        BinaryOp::Lt | BinaryOp::Le | BinaryOp::Gt | BinaryOp::Ge | BinaryOp::In
    ) {
        (promote_single_fit(lhs), promote_single_fit(rhs))
    } else {
        (lhs.bare(), rhs.bare())
    };
    if !matches!(op, BinaryOp::Eq | BinaryOp::Ne | BinaryOp::In | BinaryOp::Pow)
        && let Some((a, b)) = pair(&lhs, &rhs)?
    {
        return eval_bands(op, a, b);
    }
    match op {
        BinaryOp::Eq => Ok(Value::Bool(values_equal(&lhs, &rhs)?)),
        BinaryOp::Ne => Ok(Value::Bool(!values_equal(&lhs, &rhs)?)),
        BinaryOp::Lt => Ok(Value::Bool(compare_order(&lhs, &rhs)?.is_lt())),
        BinaryOp::Le => Ok(Value::Bool(compare_order(&lhs, &rhs)?.is_le())),
        BinaryOp::Gt => Ok(Value::Bool(compare_order(&lhs, &rhs)?.is_gt())),
        BinaryOp::Ge => Ok(Value::Bool(compare_order(&lhs, &rhs)?.is_ge())),
        BinaryOp::In => eval_in(lhs, rhs),
        BinaryOp::Add => eval_add(lhs, rhs),
        BinaryOp::Sub => eval_sub(lhs, rhs),
        BinaryOp::Mul => eval_mul(lhs, rhs),
        BinaryOp::Div => eval_div(lhs, rhs),
        BinaryOp::Pow => eval_pow(lhs, rhs),
        BinaryOp::And | BinaryOp::Or => Err(EvalError::InvalidOperator { op: "logic" }),
    }
}

fn eval_in(lhs: Value, rhs: Value) -> Result<Value, EvalError> {
    if let (Value::Interval(band), Value::Range { .. }) = (&lhs, &rhs) {
        let low = eval_in(Value::Qty(band.min()?), rhs.clone())?.as_bool()?;
        return Ok(Value::Bool(low && eval_in(Value::Qty(band.max()?), rhs)?.as_bool()?));
    }
    match rhs {
        Value::Interval(band) => {
            let one = banded(&lhs)?;
            let _ = band.order(&one)?;
            Ok(Value::Bool(one.min()?.base >= band.min()?.base && one.max()?.base <= band.max()?.base))
        }
        Value::Range {
            lo,
            hi,
            inclusive,
            dims,
        } => {
            let (val, lhs_dims) = match lhs {
                Value::Int(n) => (i64_to_f64(n)?, Dims::DIMENSIONLESS),
                Value::Rational { num, den } => {
                    (rational_to_f64(num, den)?, Dims::DIMENSIONLESS)
                }
                Value::Qty(q) => (q.base, q.dims),
                other => {
                    return Err(EvalError::TypeMismatch {
                        expected: "number or quantity",
                        actual: other.kind_name(),
                    });
                }
            };
            let expected_dims = dims.unwrap_or(Dims::DIMENSIONLESS);
            if lhs_dims != expected_dims {
                return Err(EvalError::Unit(UnitError::DimensionMismatch {
                    expected: expected_dims,
                    actual: lhs_dims,
                }));
            }
            let inside = !val.is_nan() && val >= lo && if inclusive { val <= hi } else { val < hi };
            Ok(Value::Bool(inside))
        }
        Value::List(items) => {
            for item in &items {
                if values_equal(&lhs, item)? {
                    return Ok(Value::Bool(true));
                }
            }
            Ok(Value::Bool(false))
        }
        _ => Err(EvalError::InvalidOperator { op: "in" }),
    }
}

fn eval_add(lhs: Value, rhs: Value) -> Result<Value, EvalError> {
    match (lhs, rhs) {
        (Value::Int(a), Value::Int(b)) => a
            .checked_add(b)
            .map(Value::Int)
            .ok_or(EvalError::InvalidOperator { op: "+" }),
        (Value::Rational { num: an, den: ad }, Value::Rational { num: bn, den: bd }) => {
            rational_add((an, ad), (bn, bd))
        }
        (Value::Rational { num, den }, Value::Int(b)) => rational_add((num, den), (b, 1)),
        (Value::Int(a), Value::Rational { num, den }) => rational_add((a, 1), (num, den)),
        (Value::Text(a), Value::Text(b)) => Ok(Value::Text(format!("{a}{b}"))),
        (Value::Qty(q), Value::Int(n)) | (Value::Int(n), Value::Qty(q))
            if is_linear_zero_compat(n, q) =>
        {
            Ok(Value::Qty(q.checked_add(zero_like(q)?)?))
        }
        (a, b) => {
            let qa = value_to_numeric_qty(&a)?;
            let qb = value_to_numeric_qty(&b)?;
            Ok(Value::Qty(qa.checked_add(qb)?))
        }
    }
}

fn eval_sub(lhs: Value, rhs: Value) -> Result<Value, EvalError> {
    match (lhs, rhs) {
        (Value::Int(a), Value::Int(b)) => a
            .checked_sub(b)
            .map(Value::Int)
            .ok_or(EvalError::InvalidOperator { op: "-" }),
        (Value::Rational { num: an, den: ad }, Value::Rational { num: bn, den: bd }) => {
            rational_sub((an, ad), (bn, bd))
        }
        (Value::Rational { num, den }, Value::Int(b)) => rational_sub((num, den), (b, 1)),
        (Value::Int(a), Value::Rational { num, den }) => rational_sub((a, 1), (num, den)),
        (Value::Qty(q), Value::Int(n)) if is_linear_zero_compat(n, q) => {
            Ok(Value::Qty(q.checked_sub(zero_like(q)?)?))
        }
        (Value::Int(n), Value::Qty(q)) if is_linear_zero_compat(n, q) => {
            Ok(Value::Qty(zero_like(q)?.checked_sub(q)?))
        }
        (a, b) => {
            let qa = value_to_numeric_qty(&a)?;
            let qb = value_to_numeric_qty(&b)?;
            Ok(Value::Qty(qa.checked_sub(qb)?))
        }
    }
}

fn eval_mul(lhs: Value, rhs: Value) -> Result<Value, EvalError> {
    match (lhs, rhs) {
        (Value::Int(a), Value::Int(b)) => a
            .checked_mul(b)
            .map(Value::Int)
            .ok_or(EvalError::InvalidOperator { op: "*" }),
        (Value::Rational { num: an, den: ad }, Value::Rational { num: bn, den: bd }) => {
            rational_mul((an, ad), (bn, bd))
        }
        (Value::Rational { num, den }, Value::Int(b)) => rational_mul((num, den), (b, 1)),
        (Value::Int(a), Value::Rational { num, den }) => rational_mul((a, 1), (num, den)),
        (Value::Qty(q), Value::Int(n)) | (Value::Int(n), Value::Qty(q)) => {
            Ok(Value::Qty(q.scale(i64_to_f64(n)?)?))
        }
        (a, b) => {
            let qa = value_to_numeric_qty(&a)?;
            let qb = value_to_numeric_qty(&b)?;
            Ok(Value::Qty(qa.checked_mul(qb)?))
        }
    }
}

fn eval_div(lhs: Value, rhs: Value) -> Result<Value, EvalError> {
    match (lhs, rhs) {
        (Value::Int(a), Value::Int(b)) => make_rational(i128::from(a), i128::from(b), "/"),
        (Value::Rational { num: an, den: ad }, Value::Rational { num: bn, den: bd }) => {
            rational_div((an, ad), (bn, bd))
        }
        (Value::Rational { num, den }, Value::Int(b)) => rational_div((num, den), (b, 1)),
        (Value::Int(a), Value::Rational { num, den }) => rational_div((a, 1), (num, den)),
        (Value::Qty(q), Value::Int(n)) => {
            if q.is_affine {
                return Err(EvalError::Unit(UnitError::AffineMulDiv { dims: q.dims }));
            }
            if n == 0 {
                return Err(EvalError::DivisionByZero);
            }
            Ok(Value::Qty(
                q.checked_div(Quantity::dimensionless(i64_to_f64(n)?)?)?,
            ))
        }
        (a, b) => {
            let qa = value_to_numeric_qty(&a)?;
            let qb = value_to_numeric_qty(&b)?;
            if qa.is_affine || qb.is_affine {
                return Ok(Value::Qty(qa.checked_div(qb)?));
            }
            if qb.base == 0.0 {
                return Err(EvalError::DivisionByZero);
            }
            Ok(Value::Qty(qa.checked_div(qb)?))
        }
    }
}
