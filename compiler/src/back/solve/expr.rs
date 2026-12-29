use core::ops::{Add, Div, Mul, Neg, Sub};
use std::collections::{BTreeMap, BTreeSet};

use arc_kernel::math::{Dual, MathError};
use arc_kernel::units::Dims;

use crate::back::solve::error::SolveError;

#[derive(Clone, Debug, PartialEq)]
pub enum SolveExpr {
    Const { val: f64, dims: Dims },
    Var(String),
    Neg(Box<SolveExpr>),
    Add(Box<SolveExpr>, Box<SolveExpr>),
    Sub(Box<SolveExpr>, Box<SolveExpr>),
    Mul(Box<SolveExpr>, Box<SolveExpr>),
    Div(Box<SolveExpr>, Box<SolveExpr>),
    PowInt(Box<SolveExpr>, i32),
    Sqrt(Box<SolveExpr>),
    Sin(Box<SolveExpr>),
    Cos(Box<SolveExpr>),
    Exp(Box<SolveExpr>),
    Ln(Box<SolveExpr>),
}

impl SolveExpr {
    #[must_use]
    pub const fn constant(val: f64, dims: Dims) -> Self {
        Self::Const { val, dims }
    }

    #[must_use]
    pub const fn scalar(val: f64) -> Self {
        Self::Const {
            val,
            dims: Dims::DIMENSIONLESS,
        }
    }

    #[must_use]
    pub fn var(name: impl Into<String>) -> Self {
        Self::Var(name.into())
    }

    #[must_use]
    pub fn pow_int(self, exp: i32) -> Self {
        Self::PowInt(Box::new(self), exp)
    }

    #[must_use]
    pub fn sqrt(self) -> Self {
        Self::Sqrt(Box::new(self))
    }

    #[must_use]
    pub fn sin(self) -> Self {
        Self::Sin(Box::new(self))
    }

    #[must_use]
    pub fn cos(self) -> Self {
        Self::Cos(Box::new(self))
    }

    #[must_use]
    pub fn exp(self) -> Self {
        Self::Exp(Box::new(self))
    }

    #[must_use]
    pub fn ln(self) -> Self {
        Self::Ln(Box::new(self))
    }
}

impl Neg for SolveExpr {
    type Output = Self;

    fn neg(self) -> Self {
        Self::Neg(Box::new(self))
    }
}

impl Add for SolveExpr {
    type Output = Self;

    fn add(self, rhs: Self) -> Self {
        Self::Add(Box::new(self), Box::new(rhs))
    }
}

impl Sub for SolveExpr {
    type Output = Self;

    fn sub(self, rhs: Self) -> Self {
        Self::Sub(Box::new(self), Box::new(rhs))
    }
}

impl Mul for SolveExpr {
    type Output = Self;

    fn mul(self, rhs: Self) -> Self {
        Self::Mul(Box::new(self), Box::new(rhs))
    }
}

impl Div for SolveExpr {
    type Output = Self;

    fn div(self, rhs: Self) -> Self {
        Self::Div(Box::new(self), Box::new(rhs))
    }
}

#[derive(Clone, Debug)]
pub(crate) enum CompiledExpr {
    Const(f64),
    Var(usize),
    Neg(Box<CompiledExpr>),
    Add(Box<CompiledExpr>, Box<CompiledExpr>),
    Sub(Box<CompiledExpr>, Box<CompiledExpr>),
    Mul(Box<CompiledExpr>, Box<CompiledExpr>),
    Div(Box<CompiledExpr>, Box<CompiledExpr>),
    PowInt(Box<CompiledExpr>, i32),
    Sqrt(Box<CompiledExpr>),
    Sin(Box<CompiledExpr>),
    Cos(Box<CompiledExpr>),
    Exp(Box<CompiledExpr>),
    Ln(Box<CompiledExpr>),
}

pub(crate) fn compile_expr(
    expr: &SolveExpr,
    eq_name: &str,
    var_index: &BTreeMap<String, usize>,
    var_dims: &[Dims],
    used_vars: &mut BTreeSet<usize>,
) -> Result<(CompiledExpr, Dims), SolveError> {
    match expr {
        SolveExpr::Const { val, dims } => {
            if !val.is_finite() {
                return Err(SolveError::NonFiniteConstant {
                    name: eq_name.to_owned(),
                });
            }
            Ok((CompiledExpr::Const(*val), *dims))
        }
        SolveExpr::Var(name) => {
            let idx = *var_index
                .get(name)
                .ok_or_else(|| SolveError::UnknownVariable { name: name.clone() })?;
            let dims = *var_dims
                .get(idx)
                .ok_or_else(|| SolveError::UnknownVariable { name: name.clone() })?;
            let _inserted = used_vars.insert(idx);
            Ok((CompiledExpr::Var(idx), dims))
        }
        SolveExpr::Neg(inner) => {
            let (c, d) = compile_expr(inner, eq_name, var_index, var_dims, used_vars)?;
            Ok((CompiledExpr::Neg(Box::new(c)), d))
        }
        SolveExpr::Add(lhs, rhs) => {
            let (cl, dl) = compile_expr(lhs, eq_name, var_index, var_dims, used_vars)?;
            let (cr, dr) = compile_expr(rhs, eq_name, var_index, var_dims, used_vars)?;
            if dl != dr {
                return Err(SolveError::DimensionMismatch {
                    context: format!("addition in '{eq_name}'"),
                    expected: dl,
                    actual: dr,
                });
            }
            Ok((CompiledExpr::Add(Box::new(cl), Box::new(cr)), dl))
        }
        SolveExpr::Sub(lhs, rhs) => {
            let (cl, dl) = compile_expr(lhs, eq_name, var_index, var_dims, used_vars)?;
            let (cr, dr) = compile_expr(rhs, eq_name, var_index, var_dims, used_vars)?;
            if dl != dr {
                return Err(SolveError::DimensionMismatch {
                    context: format!("subtraction in '{eq_name}'"),
                    expected: dl,
                    actual: dr,
                });
            }
            Ok((CompiledExpr::Sub(Box::new(cl), Box::new(cr)), dl))
        }
        SolveExpr::Mul(lhs, rhs) => {
            let (cl, dl) = compile_expr(lhs, eq_name, var_index, var_dims, used_vars)?;
            let (cr, dr) = compile_expr(rhs, eq_name, var_index, var_dims, used_vars)?;
            Ok((
                CompiledExpr::Mul(Box::new(cl), Box::new(cr)),
                dl.try_mul(dr)?,
            ))
        }
        SolveExpr::Div(lhs, rhs) => {
            let (cl, dl) = compile_expr(lhs, eq_name, var_index, var_dims, used_vars)?;
            let (cr, dr) = compile_expr(rhs, eq_name, var_index, var_dims, used_vars)?;
            Ok((
                CompiledExpr::Div(Box::new(cl), Box::new(cr)),
                dl.try_div(dr)?,
            ))
        }
        SolveExpr::PowInt(inner, exp) => {
            let (c, d) = compile_expr(inner, eq_name, var_index, var_dims, used_vars)?;
            let exp_i16 = i16::try_from(*exp).map_err(|err| SolveError::InvalidExponent {
                context: format!("pow_int in '{eq_name}': {err}"),
                exp: *exp,
            })?;
            Ok((CompiledExpr::PowInt(Box::new(c), *exp), d.try_pow_int(exp_i16)?))
        }
        SolveExpr::Sqrt(inner) => {
            let (c, d) = compile_expr(inner, eq_name, var_index, var_dims, used_vars)?;
            Ok((CompiledExpr::Sqrt(Box::new(c)), d.try_nth_root(2)?))
        }
        SolveExpr::Sin(inner) => {
            let (c, d) = compile_expr(inner, eq_name, var_index, var_dims, used_vars)?;
            if d != Dims::DIMENSIONLESS && d != Dims::ANGLE {
                return Err(SolveError::DimensionMismatch {
                    context: format!("sin in '{eq_name}'"),
                    expected: Dims::ANGLE,
                    actual: d,
                });
            }
            Ok((CompiledExpr::Sin(Box::new(c)), Dims::DIMENSIONLESS))
        }
        SolveExpr::Cos(inner) => {
            let (c, d) = compile_expr(inner, eq_name, var_index, var_dims, used_vars)?;
            if d != Dims::DIMENSIONLESS && d != Dims::ANGLE {
                return Err(SolveError::DimensionMismatch {
                    context: format!("cos in '{eq_name}'"),
                    expected: Dims::ANGLE,
                    actual: d,
                });
            }
            Ok((CompiledExpr::Cos(Box::new(c)), Dims::DIMENSIONLESS))
        }
        SolveExpr::Exp(inner) => {
            let (c, d) = compile_expr(inner, eq_name, var_index, var_dims, used_vars)?;
            if !d.is_dimensionless() {
                return Err(SolveError::DimensionMismatch {
                    context: format!("exp in '{eq_name}'"),
                    expected: Dims::DIMENSIONLESS,
                    actual: d,
                });
            }
            Ok((CompiledExpr::Exp(Box::new(c)), Dims::DIMENSIONLESS))
        }
        SolveExpr::Ln(inner) => {
            let (c, d) = compile_expr(inner, eq_name, var_index, var_dims, used_vars)?;
            if !d.is_dimensionless() {
                return Err(SolveError::DimensionMismatch {
                    context: format!("ln in '{eq_name}'"),
                    expected: Dims::DIMENSIONLESS,
                    actual: d,
                });
            }
            Ok((CompiledExpr::Ln(Box::new(c)), Dims::DIMENSIONLESS))
        }
    }
}

impl CompiledExpr {
    pub(crate) fn eval_dual(&self, vals: &[Dual]) -> Result<Dual, MathError> {
        let out = match self {
            Self::Const(v) => Dual::constant(*v),
            Self::Var(idx) => *vals.get(*idx).ok_or(MathError::GraphIndexOutOfBounds {
                index: *idx,
                limit: vals.len(),
            })?,
            Self::Neg(a) => -a.eval_dual(vals)?,
            Self::Add(a, b) => a.eval_dual(vals)? + b.eval_dual(vals)?,
            Self::Sub(a, b) => a.eval_dual(vals)? - b.eval_dual(vals)?,
            Self::Mul(a, b) => a.eval_dual(vals)? * b.eval_dual(vals)?,
            Self::Div(a, b) => a.eval_dual(vals)?.try_div(b.eval_dual(vals)?)?,
            Self::PowInt(a, exp) => a.eval_dual(vals)?.pow_int(*exp)?,
            Self::Sqrt(a) => a.eval_dual(vals)?.sqrt()?,
            Self::Sin(a) => a.eval_dual(vals)?.sin(),
            Self::Cos(a) => a.eval_dual(vals)?.cos(),
            Self::Exp(a) => a.eval_dual(vals)?.exp(),
            Self::Ln(a) => a.eval_dual(vals)?.ln()?,
        };
        if !out.val.is_finite() || !out.der.is_finite() {
            return Err(MathError::NonFinite);
        }
        Ok(out)
    }

    pub(crate) fn eval_f64(&self, vals: &[f64]) -> Result<f64, MathError> {
        let out = match self {
            Self::Const(v) => *v,
            Self::Var(idx) => *vals.get(*idx).ok_or(MathError::GraphIndexOutOfBounds {
                index: *idx,
                limit: vals.len(),
            })?,
            Self::Neg(a) => -a.eval_f64(vals)?,
            Self::Add(a, b) => a.eval_f64(vals)? + b.eval_f64(vals)?,
            Self::Sub(a, b) => a.eval_f64(vals)? - b.eval_f64(vals)?,
            Self::Mul(a, b) => a.eval_f64(vals)? * b.eval_f64(vals)?,
            Self::Div(a, b) => {
                let d = b.eval_f64(vals)?;
                if d == 0.0 {
                    return Err(MathError::DivisionByZero);
                }
                a.eval_f64(vals)? / d
            }
            Self::PowInt(a, exp) => {
                let base = a.eval_f64(vals)?;
                if *exp < 0 && base == 0.0 {
                    return Err(MathError::DivisionByZero);
                }
                base.powi(*exp)
            }
            Self::Sqrt(a) => {
                let v = a.eval_f64(vals)?;
                if v < 0.0 {
                    return Err(MathError::DomainError { op: "sqrt" });
                }
                v.sqrt()
            }
            Self::Sin(a) => a.eval_f64(vals)?.sin(),
            Self::Cos(a) => a.eval_f64(vals)?.cos(),
            Self::Exp(a) => a.eval_f64(vals)?.exp(),
            Self::Ln(a) => {
                let v = a.eval_f64(vals)?;
                if v <= 0.0 {
                    return Err(MathError::DomainError { op: "ln" });
                }
                v.ln()
            }
        };
        if !out.is_finite() {
            return Err(MathError::NonFinite);
        }
        Ok(out)
    }
}
