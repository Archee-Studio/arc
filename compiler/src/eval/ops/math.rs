use core::f64::consts::{E, PI, TAU};

use arc_kernel::units::{Dims, Quantity, UnitError};

use crate::eval::band::Band;
use crate::eval::error::EvalError;
use crate::eval::ops::{compare_order, value_to_scalar};
use crate::eval::ops::lit::i64_to_f64;
use crate::eval::rational::{
    rational_abs, rational_ceil, rational_floor, rational_round, rational_to_f64,
};
use crate::eval::value::Value;

pub(crate) fn builtin_const(name: &str) -> Option<Value> {
    match name {
        "pi" | "PI" | "Pi" => Quantity::dimensionless(PI).ok().map(Value::Qty),
        "tau" | "TAU" | "Tau" => Quantity::dimensionless(TAU).ok().map(Value::Qty),
        "e" | "E" => Quantity::dimensionless(E).ok().map(Value::Qty),
        _ => None,
    }
}

fn require_one<'a>(name: &str, args: &'a [Value]) -> Result<&'a Value, EvalError> {
    let [arg] = args else {
        return Err(EvalError::ArityMismatch {
            target: name.to_owned(),
            expected: 1,
            actual: args.len(),
        });
    };
    Ok(arg)
}

fn require_two<'a>(name: &str, args: &'a [Value]) -> Result<(&'a Value, &'a Value), EvalError> {
    let [a, b] = args else {
        return Err(EvalError::ArityMismatch {
            target: name.to_owned(),
            expected: 2,
            actual: args.len(),
        });
    };
    Ok((a, b))
}

fn angle_or_dimless_rad(value: &Value) -> Result<f64, EvalError> {
    match value {
        Value::Int(n) => i64_to_f64(*n),
        Value::Rational { num, den } => rational_to_f64(*num, *den),
        Value::Qty(q) => {
            if q.is_affine {
                return Err(EvalError::Unit(UnitError::AffineMulDiv { dims: q.dims }));
            }
            if q.dims != Dims::ANGLE && !q.dims.is_dimensionless() {
                return Err(EvalError::Unit(UnitError::DimensionMismatch {
                    expected: Dims::ANGLE,
                    actual: q.dims,
                }));
            }
            Ok(q.base)
        }
        other => Err(EvalError::TypeMismatch {
            expected: "angle or scalar",
            actual: other.kind_name(),
        }),
    }
}

fn pair_matching_base(lhs: &Value, rhs: &Value) -> Result<(f64, f64, Dims), EvalError> {
    let (a_base, a_dims, a_affine) = match lhs {
        Value::Int(n) => (i64_to_f64(*n)?, Dims::DIMENSIONLESS, false),
        Value::Rational { num, den } => (rational_to_f64(*num, *den)?, Dims::DIMENSIONLESS, false),
        Value::Qty(q) => (q.base, q.dims, q.is_affine),
        other => {
            return Err(EvalError::TypeMismatch {
                expected: "number or quantity",
                actual: other.kind_name(),
            });
        }
    };
    let (b_base, b_dims, b_affine) = match rhs {
        Value::Int(n) => (i64_to_f64(*n)?, Dims::DIMENSIONLESS, false),
        Value::Rational { num, den } => (rational_to_f64(*num, *den)?, Dims::DIMENSIONLESS, false),
        Value::Qty(q) => (q.base, q.dims, q.is_affine),
        other => {
            return Err(EvalError::TypeMismatch {
                expected: "number or quantity",
                actual: other.kind_name(),
            });
        }
    };
    if a_affine {
        return Err(EvalError::Unit(UnitError::AffineMulDiv { dims: a_dims }));
    }
    if b_affine {
        return Err(EvalError::Unit(UnitError::AffineMulDiv { dims: b_dims }));
    }
    if a_dims == b_dims {
        return Ok((a_base, b_base, a_dims));
    }
    if a_dims.is_dimensionless() && a_base == 0.0 && b_dims != Dims::TEMPERATURE {
        return Ok((0.0, b_base, b_dims));
    }
    if b_dims.is_dimensionless() && b_base == 0.0 && a_dims != Dims::TEMPERATURE {
        return Ok((a_base, 0.0, a_dims));
    }
    Err(EvalError::Unit(UnitError::DimensionMismatch {
        expected: a_dims,
        actual: b_dims,
    }))
}

fn eval_trig(name: &str, args: &[Value]) -> Result<Value, EvalError> {
    let rad = angle_or_dimless_rad(require_one(name, args)?)?;
    let val = match name {
        "sin" => rad.sin(),
        "cos" => rad.cos(),
        _ => rad.tan(),
    };
    Ok(Value::Qty(Quantity::dimensionless(val)?))
}

fn eval_inv_trig(name: &str, args: &[Value]) -> Result<Value, EvalError> {
    let x = value_to_scalar(require_one(name, args)?)?;
    let rad = match name {
        "asin" => {
            if !(-1.0..=1.0).contains(&x) {
                return Err(EvalError::InvalidOperator { op: "asin" });
            }
            x.asin()
        }
        "acos" => {
            if !(-1.0..=1.0).contains(&x) {
                return Err(EvalError::InvalidOperator { op: "acos" });
            }
            x.acos()
        }
        _ => x.atan(),
    };
    Ok(Value::Qty(Quantity::new(rad, Dims::ANGLE, false)?))
}

fn eval_dimless_unary(name: &str, args: &[Value]) -> Result<Value, EvalError> {
    let x = value_to_scalar(require_one(name, args)?)?;
    let val = match name {
        "sinh" => x.sinh(),
        "cosh" => x.cosh(),
        "tanh" => x.tanh(),
        "ln" => {
            if x <= 0.0 || x.is_nan() {
                return Err(EvalError::InvalidOperator { op: "ln" });
            }
            x.ln()
        }
        "log10" => {
            if x <= 0.0 || x.is_nan() {
                return Err(EvalError::InvalidOperator { op: "log10" });
            }
            x.log10()
        }
        _ => x.exp(),
    };
    if !val.is_finite() {
        return Err(EvalError::Unit(UnitError::NonFiniteValue));
    }
    Ok(Value::Qty(Quantity::dimensionless(val)?))
}

fn eval_root(name: &str, root: i16, args: &[Value]) -> Result<Value, EvalError> {
    let arg = require_one(name, args)?;
    match arg {
        Value::Qty(q) => {
            if q.is_affine {
                return Err(EvalError::Unit(UnitError::AffineMulDiv { dims: q.dims }));
            }
            let dims = q.dims.try_nth_root(root)?;
            let out = if root == 2 {
                q.base.sqrt()
            } else {
                q.base.cbrt()
            };
            Ok(Value::Qty(Quantity::new(out, dims, false)?))
        }
        Value::Int(n) => {
            let v = i64_to_f64(*n)?;
            let out = if root == 2 { v.sqrt() } else { v.cbrt() };
            Ok(Value::Qty(Quantity::dimensionless(out)?))
        }
        Value::Rational { num, den } => {
            let v = rational_to_f64(*num, *den)?;
            let out = if root == 2 { v.sqrt() } else { v.cbrt() };
            Ok(Value::Qty(Quantity::dimensionless(out)?))
        }
        Value::Interval(band) if root == 2 => {
            let nominal = eval_root(name, root, &[Value::Qty(band.nominal())])?.as_qty()?;
            Ok(Value::Interval(Band::new(band.sqrt()?, nominal)?))
        }
        other => Err(EvalError::TypeMismatch {
            expected: if root == 2 {
                "quantity or interval"
            } else {
                "quantity"
            },
            actual: other.kind_name(),
        }),
    }
}

fn eval_rounding(name: &str, args: &[Value]) -> Result<Value, EvalError> {
    let arg = require_one(name, args)?;
    match arg {
        Value::Int(n) => Ok(Value::Int(*n)),
        Value::Rational { num, den } => match name {
            "floor" => rational_floor(*num, *den),
            "ceil" => rational_ceil(*num, *den),
            _ => rational_round(*num, *den),
        },
        Value::Qty(q) => {
            if q.is_affine {
                return Err(EvalError::Unit(UnitError::AffineMulDiv { dims: q.dims }));
            }
            let out = match name {
                "floor" => q.base.floor(),
                "ceil" => q.base.ceil(),
                _ => q.base.round(),
            };
            Ok(Value::Qty(Quantity::new(out, q.dims, false)?))
        }
        other => Err(EvalError::TypeMismatch {
            expected: "number",
            actual: other.kind_name(),
        }),
    }
}

pub(crate) fn eval_builtin_call(name: &str, args: &[Value]) -> Result<Option<Value>, EvalError> {
    let owned_args: Option<Vec<Value>> = if args.iter().any(|v| matches!(v, Value::Fitted { .. })) {
        Some(args.iter().cloned().map(Value::bare).collect())
    } else {
        None
    };
    let args = owned_args.as_deref().unwrap_or(args);
    match name {
        "sin" | "cos" | "tan" => eval_trig(name, args).map(Some),
        "asin" | "acos" | "atan" => eval_inv_trig(name, args).map(Some),
        "atan2" => {
            let (y, x) = require_two("atan2", args)?;
            let (yb, xb, _) = pair_matching_base(y, x)?;
            Ok(Some(Value::Qty(Quantity::new(
                yb.atan2(xb),
                Dims::ANGLE,
                false,
            )?)))
        }
        "sinh" | "cosh" | "tanh" | "ln" | "log10" | "exp" => {
            eval_dimless_unary(name, args).map(Some)
        }
        "sqrt" => eval_root("sqrt", 2, args).map(Some),
        "cbrt" => eval_root("cbrt", 3, args).map(Some),
        "abs" => {
            let arg = require_one("abs", args)?;
            match arg {
                Value::Int(n) => n
                    .checked_abs()
                    .map(|v| Some(Value::Int(v)))
                    .ok_or(EvalError::InvalidOperator { op: "abs" }),
                Value::Rational { num, den } => rational_abs(*num, *den).map(Some),
                Value::Qty(q) => {
                    if q.is_affine {
                        return Err(EvalError::Unit(UnitError::AffineMulDiv { dims: q.dims }));
                    }
                    Ok(Some(Value::Qty(Quantity::new(q.base.abs(), q.dims, false)?)))
                }
                Value::Interval(band) => {
                    let Quantity { base, dims, is_affine } = band.nominal();
                    let nominal = Quantity::new(base.abs(), dims, is_affine)?;
                    Ok(Some(Value::Interval(Band::new(band.abs(), nominal)?)))
                }
                other => Err(EvalError::TypeMismatch {
                    expected: "number",
                    actual: other.kind_name(),
                }),
            }
        }
        "floor" | "ceil" | "round" => eval_rounding(name, args).map(Some),
        "min" | "max" => {
            let (a, b) = require_two(name, args)?;
            let ord = compare_order(a, b)?;
            let pick_a = if name == "min" {
                ord.is_le()
            } else {
                ord.is_ge()
            };
            Ok(Some(if pick_a { a.clone() } else { b.clone() }))
        }
        "hypot" => {
            let (a, b) = require_two("hypot", args)?;
            let (ab, bb, dims) = pair_matching_base(a, b)?;
            Ok(Some(Value::Qty(Quantity::new(ab.hypot(bb), dims, false)?)))
        }
        "clamp" => {
            let [v, lo, hi] = args else {
                return Err(EvalError::ArityMismatch {
                    target: "clamp".to_owned(),
                    expected: 3,
                    actual: args.len(),
                });
            };
            if compare_order(lo, hi)?.is_gt() {
                return Err(EvalError::InvalidOperator { op: "clamp" });
            }
            if compare_order(v, lo)?.is_lt() {
                Ok(Some(lo.clone()))
            } else if compare_order(v, hi)?.is_gt() {
                Ok(Some(hi.clone()))
            } else {
                Ok(Some(v.clone()))
            }
        }
        "all" | "any" => {
            let Value::List(items) = require_one(name, args)? else {
                return Err(EvalError::TypeMismatch {
                    expected: "list of rules",
                    actual: "single value",
                });
            };
            let held: Result<Vec<bool>, EvalError> = items.iter().map(Value::as_bool).collect();
            let held = held?;
            Ok(Some(Value::Bool(if name == "all" {
                held.iter().all(|one| *one)
            } else {
                held.iter().any(|one| *one)
            })))
        }
        "len" => {
            let arg = require_one("len", args)?;
            let count = match arg {
                Value::List(items) => items.len(),
                Value::Text(s) => s.chars().count(),
                other => {
                    return Err(EvalError::TypeMismatch {
                        expected: "list or text",
                        actual: other.kind_name(),
                    });
                }
            };
            let val = i64::try_from(count).map_err(|conv_err| {
                let _ = conv_err;
                EvalError::InvalidLiteral {
                    raw: count.to_string(),
                }
            })?;
            Ok(Some(Value::Int(val)))
        }
        _ => Ok(None),
    }
}
