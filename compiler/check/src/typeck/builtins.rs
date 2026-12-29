use arc_syntax::{Expr, Span};
use arc_units::Dims;

use crate::error::CheckError;
use crate::hir::Ty;
use crate::typeck::ops::{check_arith_operands, check_dim_pair_exprs};

pub(crate) fn is_builtin_const(name: &str) -> bool {
    matches!(name, "pi" | "PI" | "Pi" | "tau" | "TAU" | "Tau" | "e" | "E")
}

fn arity_err(name: &str, expected: usize, actual: usize, span: Span) -> CheckError {
    CheckError::TypeMismatch {
        expected: format!("{name}({expected} arg(s))"),
        found: format!("{actual} arg(s)"),
        span,
    }
}

fn check_angle_or_dimless(op: &'static str, ty: &Ty, span: Span) -> Result<(), CheckError> {
    match ty {
        Ty::Unknown | Ty::U32 | Ty::F64 => Ok(()),
        Ty::Qty(d) if *d == Dims::ANGLE || *d == Dims::DIMENSIONLESS => Ok(()),
        Ty::Qty(d) | Ty::AffineQty(d) => Err(CheckError::DimensionMismatch {
            op,
            lhs: *d,
            rhs: Dims::ANGLE,
            span,
        }),
        other => Err(CheckError::TypeMismatch {
            expected: format!("angle or scalar ({op})"),
            found: other.display_name(),
            span,
        }),
    }
}

fn check_dimless(op: &'static str, ty: &Ty, span: Span) -> Result<(), CheckError> {
    match ty {
        Ty::Unknown | Ty::U32 | Ty::F64 => Ok(()),
        Ty::Qty(d) if *d == Dims::DIMENSIONLESS => Ok(()),
        Ty::Qty(d) | Ty::AffineQty(d) => Err(CheckError::DimensionMismatch {
            op,
            lhs: *d,
            rhs: Dims::DIMENSIONLESS,
            span,
        }),
        other => Err(CheckError::TypeMismatch {
            expected: format!("dimensionless scalar ({op})"),
            found: other.display_name(),
            span,
        }),
    }
}

fn check_numeric(op: &'static str, ty: &Ty, span: Span) -> Result<(), CheckError> {
    if matches!(ty, Ty::AffineQty(_)) {
        return Err(CheckError::TypeMismatch {
            expected: format!("linear quantity or numeric ({op})"),
            found: ty.display_name(),
            span,
        });
    }
    if matches!(ty, Ty::Bool | Ty::Str | Ty::Unit) {
        return Err(CheckError::TypeMismatch {
            expected: format!("numeric or quantity ({op})"),
            found: ty.display_name(),
            span,
        });
    }
    Ok(())
}

fn check_root(op: &'static str, root: i16, ty: &Ty, span: Span) -> Result<Ty, CheckError> {
    match ty {
        Ty::Unknown => Ok(Ty::Unknown),
        Ty::U32 | Ty::F64 => Ok(Ty::Qty(Dims::DIMENSIONLESS)),
        Ty::Qty(d) => d.try_nth_root(root).map(Ty::Qty).map_err(|err| {
            CheckError::UnknownUnit {
                unit: format!("{op}({d})"),
                detail: err.to_string(),
                span,
            }
        }),
        other => Err(CheckError::TypeMismatch {
            expected: format!("numeric or quantity ({op})"),
            found: other.display_name(),
            span,
        }),
    }
}

fn unify_numeric_exprs(
    op: &'static str,
    lt: &Ty,
    rt: &Ty,
    lhs_expr: Option<&Expr>,
    rhs_expr: Option<&Expr>,
    span: Span,
) -> Result<Ty, CheckError> {
    check_arith_operands(op, lt, rt, span)?;
    check_dim_pair_exprs(op, lt, rt, lhs_expr, rhs_expr, span)?;
    match (lt, rt) {
        (Ty::AffineQty(d), _) | (_, Ty::AffineQty(d)) => Ok(Ty::AffineQty(*d)),
        (Ty::Qty(d), _) | (_, Ty::Qty(d)) => Ok(Ty::Qty(*d)),
        (Ty::Unknown, other) | (other, Ty::Unknown) => Ok(other.clone()),
        (Ty::F64, _) | (_, Ty::F64) => Ok(Ty::F64),
        (Ty::U32, Ty::U32) => Ok(Ty::U32),
        _ => Ok(lt.clone()),
    }
}

fn op_static_name(name: &str) -> &'static str {
    match name {
        "sin" => "sin",
        "cos" => "cos",
        "tan" => "tan",
        "asin" => "asin",
        "acos" => "acos",
        "atan" => "atan",
        "atan2" => "atan2",
        "sinh" => "sinh",
        "cosh" => "cosh",
        "tanh" => "tanh",
        "ln" => "ln",
        "log10" => "log10",
        "exp" => "exp",
        "sqrt" => "sqrt",
        "cbrt" => "cbrt",
        "abs" => "abs",
        "floor" => "floor",
        "ceil" => "ceil",
        "round" => "round",
        "min" => "min",
        "max" => "max",
        "hypot" => "hypot",
        "clamp" => "clamp",
        _ => "call",
    }
}

pub(crate) fn check_builtin_call(
    name: &str,
    arg_tys: &[Ty],
    arg_exprs: &[Option<&Expr>],
    span: Span,
) -> Result<Option<Ty>, CheckError> {
    let op = op_static_name(name);
    let expr_at = |idx: usize| arg_exprs.get(idx).copied().flatten();
    match name {
        "sin" | "cos" | "tan" => {
            let [a] = arg_tys else {
                return Err(arity_err(name, 1, arg_tys.len(), span));
            };
            check_angle_or_dimless(op, a, span)?;
            Ok(Some(Ty::Qty(Dims::DIMENSIONLESS)))
        }
        "asin" | "acos" | "atan" => {
            let [a] = arg_tys else {
                return Err(arity_err(name, 1, arg_tys.len(), span));
            };
            check_dimless(op, a, span)?;
            Ok(Some(Ty::Qty(Dims::ANGLE)))
        }
        "atan2" => {
            let [y, x] = arg_tys else {
                return Err(arity_err(name, 2, arg_tys.len(), span));
            };
            check_numeric(op, y, span)?;
            check_numeric(op, x, span)?;
            check_dim_pair_exprs(op, y, x, expr_at(0), expr_at(1), span)?;
            Ok(Some(Ty::Qty(Dims::ANGLE)))
        }
        "sinh" | "cosh" | "tanh" | "ln" | "log10" | "exp" => {
            let [a] = arg_tys else {
                return Err(arity_err(name, 1, arg_tys.len(), span));
            };
            check_dimless(op, a, span)?;
            Ok(Some(Ty::Qty(Dims::DIMENSIONLESS)))
        }
        "sqrt" => {
            let [a] = arg_tys else {
                return Err(arity_err(name, 1, arg_tys.len(), span));
            };
            Ok(Some(check_root(op, 2, a, span)?))
        }
        "cbrt" => {
            let [a] = arg_tys else {
                return Err(arity_err(name, 1, arg_tys.len(), span));
            };
            Ok(Some(check_root(op, 3, a, span)?))
        }
        "abs" | "floor" | "ceil" | "round" => {
            let [a] = arg_tys else {
                return Err(arity_err(name, 1, arg_tys.len(), span));
            };
            check_numeric(op, a, span)?;
            Ok(Some(a.clone()))
        }
        "min" | "max" => {
            let [a, b] = arg_tys else {
                return Err(arity_err(name, 2, arg_tys.len(), span));
            };
            Ok(Some(unify_numeric_exprs(
                op,
                a,
                b,
                expr_at(0),
                expr_at(1),
                span,
            )?))
        }
        "hypot" => {
            let [a, b] = arg_tys else {
                return Err(arity_err(name, 2, arg_tys.len(), span));
            };
            let unified = unify_numeric_exprs(op, a, b, expr_at(0), expr_at(1), span)?;
            match unified {
                Ty::Qty(d) => Ok(Some(Ty::Qty(d))),
                Ty::AffineQty(_) => Err(CheckError::TypeMismatch {
                    expected: "linear quantity or numeric (hypot)".to_owned(),
                    found: unified.display_name(),
                    span,
                }),
                Ty::Unknown => Ok(Some(Ty::Unknown)),
                _ => Ok(Some(Ty::Qty(Dims::DIMENSIONLESS))),
            }
        }
        "clamp" => {
            let [v, lo, hi] = arg_tys else {
                return Err(arity_err(name, 3, arg_tys.len(), span));
            };
            let acc = unify_numeric_exprs(op, v, lo, expr_at(0), expr_at(1), span)?;
            let acc = unify_numeric_exprs(op, &acc, hi, expr_at(0), expr_at(2), span)?;
            let _ = unify_numeric_exprs(op, lo, hi, expr_at(1), expr_at(2), span)?;
            Ok(Some(acc))
        }
        _ => Ok(None),
    }
}
