use crate::syntax::{Expr, Span};
use arc_kernel::units::Dims;

use crate::check::error::CheckError;
use crate::check::hir::Ty;
use crate::check::typeck::ops::{check_arith_operands, check_dim_pair_exprs};

pub(crate) const NAMES: [&str; 24] = [
    "sin", "cos", "tan", "asin", "acos", "atan", "atan2", "sinh", "cosh", "tanh", "ln", "log10", "exp",
    "sqrt", "cbrt", "abs", "floor", "ceil", "round", "min", "max", "hypot", "clamp", "len",
];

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

#[derive(Clone, Copy)]
enum BuiltinKind {
    Trig,
    InvTrig,
    Atan2,
    Dimless1,
    Root(i16),
    Numeric1,
    MinMax,
    Hypot,
    Clamp,
    Every,
    Len,
}

fn lookup_builtin(name: &str) -> Option<(&'static str, BuiltinKind)> {
    match name {
        "sin" => Some(("sin", BuiltinKind::Trig)),
        "cos" => Some(("cos", BuiltinKind::Trig)),
        "tan" => Some(("tan", BuiltinKind::Trig)),
        "asin" => Some(("asin", BuiltinKind::InvTrig)),
        "acos" => Some(("acos", BuiltinKind::InvTrig)),
        "atan" => Some(("atan", BuiltinKind::InvTrig)),
        "atan2" => Some(("atan2", BuiltinKind::Atan2)),
        "sinh" => Some(("sinh", BuiltinKind::Dimless1)),
        "cosh" => Some(("cosh", BuiltinKind::Dimless1)),
        "tanh" => Some(("tanh", BuiltinKind::Dimless1)),
        "ln" => Some(("ln", BuiltinKind::Dimless1)),
        "log10" => Some(("log10", BuiltinKind::Dimless1)),
        "exp" => Some(("exp", BuiltinKind::Dimless1)),
        "sqrt" => Some(("sqrt", BuiltinKind::Root(2))),
        "cbrt" => Some(("cbrt", BuiltinKind::Root(3))),
        "abs" => Some(("abs", BuiltinKind::Numeric1)),
        "floor" => Some(("floor", BuiltinKind::Numeric1)),
        "ceil" => Some(("ceil", BuiltinKind::Numeric1)),
        "round" => Some(("round", BuiltinKind::Numeric1)),
        "min" => Some(("min", BuiltinKind::MinMax)),
        "max" => Some(("max", BuiltinKind::MinMax)),
        "hypot" => Some(("hypot", BuiltinKind::Hypot)),
        "clamp" => Some(("clamp", BuiltinKind::Clamp)),
        "len" => Some(("len", BuiltinKind::Len)),
        "all" => Some(("all", BuiltinKind::Every)),
        "any" => Some(("any", BuiltinKind::Every)),
        _ => None,
    }
}

pub(crate) fn check_builtin_call(
    name: &str,
    arg_tys: &[Ty],
    arg_exprs: &[Option<&Expr>],
    span: Span,
) -> Result<Option<Ty>, CheckError> {
    let Some((op, kind)) = lookup_builtin(name) else {
        return Ok(None);
    };
    let expr_at = |idx: usize| arg_exprs.get(idx).copied().flatten();
    match kind {
        BuiltinKind::Trig => {
            let [a] = arg_tys else {
                return Err(arity_err(op, 1, arg_tys.len(), span));
            };
            check_angle_or_dimless(op, a, span)?;
            Ok(Some(Ty::Qty(Dims::DIMENSIONLESS)))
        }
        BuiltinKind::InvTrig => {
            let [a] = arg_tys else {
                return Err(arity_err(op, 1, arg_tys.len(), span));
            };
            check_dimless(op, a, span)?;
            Ok(Some(Ty::Qty(Dims::ANGLE)))
        }
        BuiltinKind::Atan2 => {
            let [y, x] = arg_tys else {
                return Err(arity_err(op, 2, arg_tys.len(), span));
            };
            check_numeric(op, y, span)?;
            check_numeric(op, x, span)?;
            check_dim_pair_exprs(op, y, x, expr_at(0), expr_at(1), span)?;
            Ok(Some(Ty::Qty(Dims::ANGLE)))
        }
        BuiltinKind::Dimless1 => {
            let [a] = arg_tys else {
                return Err(arity_err(op, 1, arg_tys.len(), span));
            };
            check_dimless(op, a, span)?;
            Ok(Some(Ty::Qty(Dims::DIMENSIONLESS)))
        }
        BuiltinKind::Root(root) => {
            let [a] = arg_tys else {
                return Err(arity_err(op, 1, arg_tys.len(), span));
            };
            Ok(Some(check_root(op, root, a, span)?))
        }
        BuiltinKind::Numeric1 => {
            let [a] = arg_tys else {
                return Err(arity_err(op, 1, arg_tys.len(), span));
            };
            check_numeric(op, a, span)?;
            Ok(Some(a.clone()))
        }
        BuiltinKind::MinMax => {
            let [a, b] = arg_tys else {
                return Err(arity_err(op, 2, arg_tys.len(), span));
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
        BuiltinKind::Hypot => {
            let [a, b] = arg_tys else {
                return Err(arity_err(op, 2, arg_tys.len(), span));
            };
            let unified = unify_numeric_exprs(op, a, b, expr_at(0), expr_at(1), span)?;
            match unified {
                Ty::Qty(d) => Ok(Some(Ty::Qty(d))),
                Ty::AffineQty(_) => Err(CheckError::TypeMismatch {
                    expected: format!("linear quantity or numeric ({op})"),
                    found: unified.display_name(),
                    span,
                }),
                Ty::Unknown => Ok(Some(Ty::Unknown)),
                _ => Ok(Some(Ty::Qty(Dims::DIMENSIONLESS))),
            }
        }
        BuiltinKind::Len => match arg_tys {
            [Ty::List(_) | Ty::Unknown | Ty::Str] => Ok(Some(Ty::U32)),
            [other] => Err(CheckError::TypeMismatch {
                expected: "a list (len)".to_owned(),
                found: other.display_name(),
                span,
            }),
            _ => Err(arity_err(op, 1, arg_tys.len(), span)),
        },
        BuiltinKind::Every => match arg_tys {
            [Ty::List(item)] if matches!(item.as_ref(), Ty::Bool | Ty::Unknown) => {
                Ok(Some(Ty::Bool))
            }
            [Ty::Unknown] => Ok(Some(Ty::Bool)),
            [other] => Err(CheckError::TypeMismatch {
                expected: format!("a list of Bool ({op})"),
                found: other.display_name(),
                span,
            }),
            _ => Err(arity_err(op, 1, arg_tys.len(), span)),
        },
        BuiltinKind::Clamp => {
            let [v, lo, hi] = arg_tys else {
                return Err(arity_err(op, 3, arg_tys.len(), span));
            };
            let acc = unify_numeric_exprs(op, v, lo, expr_at(0), expr_at(1), span)?;
            let acc = unify_numeric_exprs(op, &acc, hi, expr_at(0), expr_at(2), span)?;
            let _ = unify_numeric_exprs(op, lo, hi, expr_at(1), expr_at(2), span)?;
            Ok(Some(acc))
        }
    }
}
