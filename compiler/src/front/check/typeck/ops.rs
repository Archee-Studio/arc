use std::collections::{BTreeMap, BTreeSet};

use crate::front::syntax::{BinaryOp, Expr, Pattern, Span, TypeExpr, UnaryOp};
use arc_kernel::units::Dims;

use crate::front::check::error::CheckError;
use crate::front::check::hir::Ty;
use crate::front::check::resolve::SymbolTable;
use crate::front::check::typeck::types::resolve_type_expr_with_params;

pub(crate) fn parse_int_literal(raw: &str) -> Option<i128> {
    let cleaned = raw.replace('_', "");
    let (neg, digits) = match cleaned.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, cleaned.as_str()),
    };
    if let Some(hex) = digits
        .strip_prefix("0x")
        .or_else(|| digits.strip_prefix("0X"))
    {
        if hex.is_empty() || hex.starts_with(['+', '-']) {
            return None;
        }
        let mag = i128::from_str_radix(hex, 16).ok()?;
        return if neg { mag.checked_neg() } else { Some(mag) };
    }
    cleaned.parse::<i128>().ok()
}

pub(crate) fn is_zero_literal(expr: &Expr) -> bool {
    match expr {
        Expr::Int { raw, .. } => parse_int_literal(raw) == Some(0),
        Expr::Float { raw, .. } => raw.replace('_', "").parse::<f64>().ok() == Some(0.0),
        Expr::Paren { inner, .. } => is_zero_literal(inner),
        Expr::Unary {
            op: UnaryOp::Neg,
            expr: inner,
            ..
        } => is_zero_literal(inner),
        _ => false,
    }
}

fn allows_linear_zero(dims: Dims, expr: Option<&Expr>) -> bool {
    dims != Dims::TEMPERATURE && expr.is_some_and(is_zero_literal)
}

pub(crate) fn check_binding_type(
    annot: Option<&TypeExpr>,
    value_ty: Ty,
    value_expr: &Expr,
    table: &SymbolTable,
    tparams: &BTreeSet<String>,
    span: Span,
) -> Result<Ty, CheckError> {
    let Some(t) = annot else {
        return Ok(value_ty);
    };
    let expected = resolve_type_expr_with_params(t, table, tparams)?;
    check_dim_pair_exprs("=", &expected, &value_ty, None, Some(value_expr), span)?;
    if matches!((&expected, &value_ty), (Ty::Qty(ed), Ty::AffineQty(vd)) if ed == vd) {
        return Ok(value_ty);
    }
    Ok(expected)
}

pub(crate) fn check_bool_cond(ty: &Ty, ctx: &'static str, span: Span) -> Result<(), CheckError> {
    match ty {
        Ty::Bool | Ty::Unknown => Ok(()),
        other => Err(CheckError::TypeMismatch {
            expected: format!("bool ({ctx})"),
            found: other.display_name(),
            span,
        }),
    }
}

pub(crate) fn check_domain_compat(
    target_ty: &Ty,
    domain_ty: &Ty,
    span: Span,
) -> Result<(), CheckError> {
    if let Ty::Range(inner) | Ty::List(inner) = domain_ty {
        return check_dim_pair("in", target_ty, inner, span);
    }
    Ok(())
}

pub(crate) fn check_fit_value(ty: &Ty, span: Span) -> Result<(), CheckError> {
    match ty {
        Ty::Qty(d) | Ty::AffineQty(d) if *d != Dims::LENGTH => Err(CheckError::DimensionMismatch {
            op: "@",
            lhs: *d,
            rhs: Dims::LENGTH,
            span,
        }),
        Ty::Bool | Ty::Str | Ty::Unit => Err(CheckError::TypeMismatch {
            expected: "qty[m]".to_owned(),
            found: ty.display_name(),
            span,
        }),
        _ => Ok(()),
    }
}

pub(crate) fn check_tol_value(
    vty: &Ty,
    dty: &Ty,
    is_percent: bool,
    span: Span,
) -> Result<(), CheckError> {
    if matches!(vty, Ty::Bool | Ty::Str | Ty::Unit) {
        return Err(CheckError::TypeMismatch {
            expected: "numeric or quantity".to_owned(),
            found: vty.display_name(),
            span,
        });
    }
    if is_percent {
        match dty {
            Ty::Qty(dd) | Ty::AffineQty(dd) if *dd != Dims::DIMENSIONLESS => {
                Err(CheckError::DimensionMismatch {
                    op: "+-",
                    lhs: Dims::DIMENSIONLESS,
                    rhs: *dd,
                    span,
                })
            }
            Ty::Bool | Ty::Str | Ty::Unit => Err(CheckError::TypeMismatch {
                expected: "percent scalar".to_owned(),
                found: dty.display_name(),
                span,
            }),
            _ => Ok(()),
        }
    } else {
        check_dim_pair("+-", vty, dty, span)
    }
}

pub(crate) fn check_asym_tol_value(
    base: &Ty,
    upper: &Ty,
    lower: &Ty,
    span: Span,
) -> Result<(), CheckError> {
    for t in [base, upper, lower] {
        if matches!(t, Ty::Bool | Ty::Str | Ty::Unit) {
            return Err(CheckError::TypeMismatch {
                expected: "numeric or quantity".to_owned(),
                found: t.display_name(),
                span,
            });
        }
    }
    let check_bound = |b: &Ty| match (base, b) {
        (Ty::Qty(bd) | Ty::AffineQty(bd), Ty::Qty(dd) | Ty::AffineQty(dd))
            if dd != bd && *dd != Dims::DIMENSIONLESS =>
        {
            Err(CheckError::DimensionMismatch {
                op: "+-",
                lhs: *bd,
                rhs: *dd,
                span,
            })
        }
        _ => Ok(()),
    };
    check_bound(upper)?;
    check_bound(lower)?;
    if let Some(bd) = base.dims()
        && bd != Dims::DIMENSIONLESS
        && upper.is_numeric_scalar()
        && lower.is_numeric_scalar()
    {
        return Err(CheckError::DimensionMismatch {
            op: "+-",
            lhs: bd,
            rhs: Dims::DIMENSIONLESS,
            span,
        });
    }
    Ok(())
}

pub(crate) fn check_cast_ty(
    expr_ty: &Ty,
    target_ty: &Ty,
    span: Span,
) -> Result<Ty, CheckError> {
    let (target_dims, target_affine) = match target_ty {
        Ty::Qty(d) => (*d, false),
        Ty::AffineQty(d) => (*d, true),
        other => {
            return Err(CheckError::TypeMismatch {
                expected: "unit type".to_owned(),
                found: other.display_name(),
                span,
            });
        }
    };
    match expr_ty {
        Ty::Qty(ed) | Ty::AffineQty(ed) if *ed != target_dims => Err(CheckError::DimensionMismatch {
            op: "as",
            lhs: *ed,
            rhs: target_dims,
            span,
        }),
        Ty::Qty(_) if target_affine => Err(CheckError::TypeMismatch {
            expected: "affine temperature".to_owned(),
            found: expr_ty.display_name(),
            span,
        }),
        Ty::Qty(_) | Ty::AffineQty(_) | Ty::Unknown => Ok(target_ty.clone()),
        other if other.is_numeric_scalar() && target_dims == Dims::DIMENSIONLESS => {
            Ok(target_ty.clone())
        }
        other if other.is_numeric_scalar() => Err(CheckError::DimensionMismatch {
            op: "as",
            lhs: Dims::DIMENSIONLESS,
            rhs: target_dims,
            span,
        }),
        other => Err(CheckError::TypeMismatch {
            expected: target_ty.display_name(),
            found: other.display_name(),
            span,
        }),
    }
}

pub(crate) fn unify_pair(
    op: &'static str,
    acc: Ty,
    next: Ty,
    span: Span,
) -> Result<Ty, CheckError> {
    check_dim_pair(op, &acc, &next, span)?;
    if acc == Ty::Unknown
        || matches!((&acc, &next), (Ty::Qty(ad), Ty::AffineQty(nd)) if ad == nd)
    {
        Ok(next)
    } else if matches!(acc, Ty::U32) && matches!(next, Ty::F64) {
        Ok(Ty::F64)
    } else {
        Ok(acc)
    }
}

pub(crate) fn bind_pattern(pat: &Pattern, scrut_ty: &Ty, env: &mut BTreeMap<String, Ty>) {
    match pat {
        Pattern::Ident { name, .. } => {
            env.insert(name.clone(), scrut_ty.clone());
        }
        Pattern::Tuple { items, .. } => {
            for (idx, item) in items.iter().enumerate() {
                let elem_ty = match scrut_ty {
                    Ty::Tuple(ts) => ts.get(idx).unwrap_or(&Ty::Unknown),
                    _ => &Ty::Unknown,
                };
                bind_pattern(item, elem_ty, env);
            }
        }
        Pattern::Record { fields, .. } => {
            for f in fields {
                let bind_name = f.rename.as_deref().unwrap_or(&f.name);
                env.insert(bind_name.to_owned(), Ty::Unknown);
            }
        }
        Pattern::Wildcard { .. }
        | Pattern::DotVariant { .. }
        | Pattern::Bool { .. }
        | Pattern::Int { .. }
        | Pattern::Float { .. }
        | Pattern::Str { .. }
        | Pattern::Path { .. }
        | Pattern::Range { .. }
        | Pattern::Error { .. } => {}
    }
}

pub(crate) fn check_dim_pair(
    op: &'static str,
    lt: &Ty,
    rt: &Ty,
    span: Span,
) -> Result<(), CheckError> {
    check_dim_pair_exprs(op, lt, rt, None, None, span)
}

pub(crate) fn check_dim_pair_exprs(
    op: &'static str,
    lt: &Ty,
    rt: &Ty,
    lhs_expr: Option<&Expr>,
    rhs_expr: Option<&Expr>,
    span: Span,
) -> Result<(), CheckError> {
    match (lt.dims(), rt.dims()) {
        (Some(ld), Some(rd)) if ld != rd => {
            Err(CheckError::DimensionMismatch { op, lhs: ld, rhs: rd, span })
        }
        (Some(ld), None) if rt.is_numeric_scalar() && ld != Dims::DIMENSIONLESS => {
            if allows_linear_zero(ld, rhs_expr) {
                return Ok(());
            }
            Err(CheckError::DimensionMismatch { op, lhs: ld, rhs: Dims::DIMENSIONLESS, span })
        }
        (None, Some(rd)) if lt.is_numeric_scalar() && rd != Dims::DIMENSIONLESS => {
            if allows_linear_zero(rd, lhs_expr) {
                return Ok(());
            }
            Err(CheckError::DimensionMismatch { op, lhs: Dims::DIMENSIONLESS, rhs: rd, span })
        }
        (Some(_), None) if matches!(rt, Ty::Bool | Ty::Str | Ty::Unit) => {
            Err(CheckError::TypeMismatch { expected: lt.display_name(), found: rt.display_name(), span })
        }
        (None, Some(_)) if matches!(lt, Ty::Bool | Ty::Str | Ty::Unit) => {
            Err(CheckError::TypeMismatch { expected: lt.display_name(), found: rt.display_name(), span })
        }
        _ => Ok(()),
    }
}

pub(crate) fn check_arith_operands(op: &'static str, lt: &Ty, rt: &Ty, span: Span) -> Result<(), CheckError> {
    for side in [lt, rt] {
        if matches!(side, Ty::Bool | Ty::Str | Ty::Unit) {
            return Err(CheckError::TypeMismatch {
                expected: format!("numeric or quantity ({op})"),
                found: side.display_name(),
                span,
            });
        }
    }
    Ok(())
}

pub(crate) fn extract_int_exp(expr: &Expr) -> Option<i16> {
    match expr {
        Expr::Int { raw, .. } => parse_int_literal(raw).and_then(|v| i16::try_from(v).ok()),
        Expr::Paren { inner, .. } => extract_int_exp(inner),
        Expr::Unary {
            op: UnaryOp::Neg,
            expr: inner,
            ..
        } => extract_int_exp(inner).and_then(i16::checked_neg),
        _ => None,
    }
}

pub(crate) fn extract_rational_exp(expr: &Expr) -> Option<(i16, i16)> {
    match expr {
        Expr::Paren { inner, .. } => extract_rational_exp(inner),
        Expr::Unary {
            op: UnaryOp::Neg,
            expr: inner,
            ..
        } => extract_rational_exp(inner).and_then(|(n, d)| n.checked_neg().map(|nn| (nn, d))),
        Expr::Binary {
            op: BinaryOp::Div,
            lhs,
            rhs,
            ..
        } => {
            let num = extract_int_exp(lhs)?;
            let den = extract_int_exp(rhs)?;
            if den == 0 {
                return None;
            }
            Some((num, den))
        }
        _ => None,
    }
}

fn reject_affine_operand(
    op: &'static str,
    lt: &Ty,
    rt: &Ty,
    span: Span,
) -> Result<(), CheckError> {
    let bad = if matches!(lt, Ty::AffineQty(_)) {
        Some(lt)
    } else if matches!(rt, Ty::AffineQty(_)) {
        Some(rt)
    } else {
        None
    };
    if let Some(ty) = bad {
        return Err(CheckError::TypeMismatch {
            expected: format!("linear quantity or numeric ({op})"),
            found: ty.display_name(),
            span,
        });
    }
    Ok(())
}

fn check_mul_div(op: &'static str, is_div: bool, lt: &Ty, rt: &Ty, span: Span) -> Result<Ty, CheckError> {
    check_arith_operands(op, lt, rt, span)?;
    reject_affine_operand(op, lt, rt, span)?;
    let unit_err = |unit: String, e: arc_kernel::units::UnitError| CheckError::UnknownUnit {
        unit,
        detail: e.to_string(),
        span,
    };
    match (lt, rt) {
        (Ty::Unknown, _) | (_, Ty::Unknown) => Ok(Ty::Unknown),
        (Ty::Qty(ld), Ty::Qty(rd)) => {
            let res = if is_div { ld.try_div(*rd) } else { ld.try_mul(*rd) };
            res.map(Ty::Qty).map_err(|e| unit_err(format!("{ld} {op} {rd}"), e))
        }
        (Ty::Qty(ld), o) if o.is_numeric_scalar() => Ok(Ty::Qty(*ld)),
        (o, Ty::Qty(rd)) if o.is_numeric_scalar() && is_div => Dims::DIMENSIONLESS
            .try_div(*rd)
            .map(Ty::Qty)
            .map_err(|e| unit_err(format!("1 / {rd}"), e)),
        (o, Ty::Qty(rd)) if o.is_numeric_scalar() => Ok(Ty::Qty(*rd)),
        (Ty::F64, _) | (_, Ty::F64) => Ok(Ty::F64),
        (Ty::U32, Ty::U32) => Ok(Ty::U32),
        _ => Ok(Ty::Unknown),
    }
}

pub(crate) fn check_binary_op(
    op: BinaryOp,
    lt: Ty,
    rt: Ty,
    lhs_expr: &Expr,
    rhs_expr: &Expr,
    span: Span,
) -> Result<Ty, CheckError> {
    match op {
        BinaryOp::Add | BinaryOp::Sub => {
            let sym = if op == BinaryOp::Add { "+" } else { "-" };
            check_arith_operands(sym, &lt, &rt, span)?;
            check_dim_pair_exprs(sym, &lt, &rt, Some(lhs_expr), Some(rhs_expr), span)?;
            match (op, &lt, &rt) {
                (_, Ty::Unknown, _) | (_, _, Ty::Unknown) => Ok(Ty::Unknown),
                (BinaryOp::Add, Ty::AffineQty(_), Ty::AffineQty(_)) => Err(CheckError::TypeMismatch {
                    expected: "linear temperature delta (cannot add two affine temperatures)".to_owned(),
                    found: format!("{} + {}", lt.display_name(), rt.display_name()),
                    span,
                }),
                (BinaryOp::Sub, Ty::AffineQty(_), Ty::AffineQty(rd)) => Ok(Ty::Qty(*rd)),
                (BinaryOp::Add, Ty::AffineQty(ld), Ty::Qty(_))
                | (BinaryOp::Add, Ty::Qty(_), Ty::AffineQty(ld))
                | (BinaryOp::Sub, Ty::AffineQty(ld), Ty::Qty(_)) => Ok(Ty::AffineQty(*ld)),
                (BinaryOp::Sub, Ty::Qty(_), Ty::AffineQty(_)) => Err(CheckError::TypeMismatch {
                    expected: "cannot subtract affine temperature from linear delta".to_owned(),
                    found: format!("{} - {}", lt.display_name(), rt.display_name()),
                    span,
                }),
                (_, Ty::Qty(ld), _) => Ok(Ty::Qty(*ld)),
                (_, _, Ty::Qty(rd)) => Ok(Ty::Qty(*rd)),
                (_, Ty::F64, _) | (_, _, Ty::F64) => Ok(Ty::F64),
                (_, Ty::U32, Ty::U32) => Ok(Ty::U32),
                _ => Ok(Ty::Unknown),
            }
        }
        BinaryOp::Mul => check_mul_div("*", false, &lt, &rt, span),
        BinaryOp::Div => check_mul_div("/", true, &lt, &rt, span),
        BinaryOp::Pow => {
            check_arith_operands("^", &lt, &rt, span)?;
            reject_affine_operand("^", &lt, &rt, span)?;
            match lt.dims() {
                Some(ld) => {
                    if let Some(exp) = extract_int_exp(rhs_expr) {
                        return ld.try_pow_int(exp).map(Ty::Qty).map_err(|e| {
                            CheckError::UnknownUnit {
                                unit: format!("{ld}^{exp}"),
                                detail: e.to_string(),
                                span,
                            }
                        });
                    }
                    if let Some((num, den)) = extract_rational_exp(rhs_expr) {
                        if ld == Dims::DIMENSIONLESS {
                            return Ok(Ty::Qty(Dims::DIMENSIONLESS));
                        }
                        return ld.checked_pow_rational(num, den).map(Ty::Qty).map_err(|e| {
                            CheckError::UnknownUnit {
                                unit: format!("{ld}^({num}/{den})"),
                                detail: e.to_string(),
                                span,
                            }
                        });
                    }
                    if ld == Dims::DIMENSIONLESS {
                        Ok(Ty::Qty(Dims::DIMENSIONLESS))
                    } else {
                        Ok(Ty::Unknown)
                    }
                }
                None => Ok(lt),
            }
        }
        BinaryOp::Eq
        | BinaryOp::Ne
        | BinaryOp::Lt
        | BinaryOp::Le
        | BinaryOp::Gt
        | BinaryOp::Ge => {
            let sym = match op {
                BinaryOp::Eq => "==",
                BinaryOp::Ne => "!=",
                BinaryOp::Lt => "<",
                BinaryOp::Le => "<=",
                BinaryOp::Gt => ">",
                _ => ">=",
            };
            check_dim_pair_exprs(sym, &lt, &rt, Some(lhs_expr), Some(rhs_expr), span)?;
            Ok(Ty::Bool)
        }
        BinaryOp::And | BinaryOp::Or => {
            let sym = if op == BinaryOp::And { "&&" } else { "||" };
            check_bool_cond(&lt, sym, span)?;
            check_bool_cond(&rt, sym, span)?;
            Ok(Ty::Bool)
        }
        BinaryOp::In => {
            check_domain_compat(&lt, &rt, span)?;
            Ok(Ty::Bool)
        }
    }
}
