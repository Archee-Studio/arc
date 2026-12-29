use crate::front::syntax::{BinaryOp, Expr, Span, UnaryOp, UnitExp, UnitExpr, UnitOp};
use arc_kernel::units::{Dims, parse_unit};

use crate::front::check::error::CheckError;
use crate::front::check::hir::Ty;
use crate::front::check::resolve::SymbolTable;
use crate::front::check::typeck::ops::{extract_int_exp, extract_rational_exp};

fn render_unit_expr(unit: &UnitExpr) -> String {
    let mut rendered = String::new();
    for factor in &unit.factors {
        match factor.op {
            Some(UnitOp::Mul) => rendered.push('*'),
            Some(UnitOp::Div) => rendered.push('/'),
            None => {}
        }
        rendered.push_str(&factor.symbol);
        if let Some(ref exp) = factor.exp {
            match exp {
                UnitExp::Int(n) => {
                    rendered.push('^');
                    rendered.push_str(&n.to_string());
                }
                UnitExp::Frac(n, d) => {
                    rendered.push_str("^(");
                    rendered.push_str(&n.to_string());
                    rendered.push('/');
                    rendered.push_str(&d.to_string());
                    rendered.push(')');
                }
            }
        }
    }
    rendered
}

pub fn unit_expr_to_dims(unit: &UnitExpr, span: Span) -> Result<Dims, CheckError> {
    let rendered = render_unit_expr(unit);
    parse_unit(&rendered)
        .map(|u| u.dims)
        .map_err(|err| CheckError::UnknownUnit {
            unit: rendered,
            detail: err.to_string(),
            span,
        })
}

fn unit_expr_to_dims_affine(unit: &UnitExpr, span: Span) -> Result<(Dims, bool), CheckError> {
    let rendered = render_unit_expr(unit);
    parse_unit(&rendered)
        .map(|u| (u.dims, u.is_affine()))
        .map_err(|err| CheckError::UnknownUnit {
            unit: rendered,
            detail: err.to_string(),
            span,
        })
}

pub(crate) fn unit_expr_to_ty_with_table(
    unit: &UnitExpr,
    table: &SymbolTable,
    span: Span,
) -> Result<Ty, CheckError> {
    unit_expr_to_dims_affine_depth(unit, table, span, 0).map(|(dims, is_affine)| {
        if is_affine {
            Ty::AffineQty(dims)
        } else {
            Ty::Qty(dims)
        }
    })
}

fn unit_expr_to_dims_affine_depth(
    unit: &UnitExpr,
    table: &SymbolTable,
    span: Span,
    depth: usize,
) -> Result<(Dims, bool), CheckError> {
    if !unit
        .factors
        .iter()
        .any(|f| table.units.contains_key(&f.symbol))
    {
        return unit_expr_to_dims_affine(unit, span);
    }
    if depth >= 16 {
        return Err(CheckError::UnknownUnit {
            unit: unit
                .factors
                .iter()
                .map(|f| f.symbol.as_str())
                .collect::<Vec<_>>()
                .join("*"),
            detail: "cyclic unit alias definition".to_owned(),
            span,
        });
    }
    let single_bare = unit.factors.len() == 1
        && unit
            .factors
            .first()
            .is_some_and(|f| f.op.is_none() && f.exp.is_none());
    let mut acc = Dims::DIMENSIONLESS;
    let mut acc_affine = false;
    for factor in &unit.factors {
        let (base_dims, base_affine) = if let Some(alias) = table.units.get(&factor.symbol) {
            eval_unit_decl_dims_affine(&alias.decl.value, table, depth.saturating_add(1))?
        } else {
            parse_unit(&factor.symbol)
                .map(|u| (u.dims, u.is_affine()))
                .map_err(|err| CheckError::UnknownUnit {
                    unit: factor.symbol.clone(),
                    detail: err.to_string(),
                    span: factor.span,
                })?
        };
        if base_affine && !single_bare {
            return Err(CheckError::UnknownUnit {
                unit: factor.symbol.clone(),
                detail: "cannot multiply, divide, or exponentiate affine unit".to_owned(),
                span: factor.span,
            });
        }
        let powered = match factor.exp {
            None => base_dims,
            Some(UnitExp::Int(n)) => {
                let exp = i16::try_from(n).map_err(|err| CheckError::UnknownUnit {
                    unit: factor.symbol.clone(),
                    detail: err.to_string(),
                    span: factor.span,
                })?;
                base_dims
                    .try_pow_int(exp)
                    .map_err(|err| CheckError::UnknownUnit {
                        unit: factor.symbol.clone(),
                        detail: err.to_string(),
                        span: factor.span,
                    })?
            }
            Some(UnitExp::Frac(n, d)) => {
                let num = i16::try_from(n).map_err(|err| CheckError::UnknownUnit {
                    unit: factor.symbol.clone(),
                    detail: err.to_string(),
                    span: factor.span,
                })?;
                let den = i16::try_from(d).map_err(|err| CheckError::UnknownUnit {
                    unit: factor.symbol.clone(),
                    detail: err.to_string(),
                    span: factor.span,
                })?;
                base_dims
                    .checked_pow_rational(num, den)
                    .map_err(|err| CheckError::UnknownUnit {
                        unit: factor.symbol.clone(),
                        detail: err.to_string(),
                        span: factor.span,
                    })?
            }
        };
        acc = match factor.op {
            Some(UnitOp::Div) => acc.try_div(powered),
            Some(UnitOp::Mul) | None => acc.try_mul(powered),
        }
        .map_err(|err| CheckError::UnknownUnit {
            unit: factor.symbol.clone(),
            detail: err.to_string(),
            span: factor.span,
        })?;
        if base_affine && single_bare {
            acc_affine = true;
        }
    }
    Ok((acc, acc_affine))
}

pub(crate) fn eval_unit_decl_dims(
    expr: &Expr,
    table: &SymbolTable,
    depth: usize,
) -> Result<Dims, CheckError> {
    eval_unit_decl_dims_affine(expr, table, depth).map(|(dims, _)| dims)
}

fn eval_unit_decl_dims_affine(
    expr: &Expr,
    table: &SymbolTable,
    depth: usize,
) -> Result<(Dims, bool), CheckError> {
    if depth >= 16 {
        return Err(CheckError::UnknownUnit {
            unit: String::new(),
            detail: "cyclic unit alias definition".to_owned(),
            span: expr.span(),
        });
    }
    match expr {
        Expr::Quantity { unit, span, .. } => {
            unit_expr_to_dims_affine_depth(unit, table, *span, depth.saturating_add(1))
        }
        Expr::Ident { name, span } => {
            if let Some(alias) = table.units.get(name) {
                return eval_unit_decl_dims_affine(
                    &alias.decl.value,
                    table,
                    depth.saturating_add(1),
                );
            }
            parse_unit(name)
                .map(|u| (u.dims, u.is_affine()))
                .map_err(|err| CheckError::UnknownUnit {
                    unit: name.clone(),
                    detail: err.to_string(),
                    span: *span,
                })
        }
        Expr::Int { .. } | Expr::Float { .. } => Ok((Dims::DIMENSIONLESS, false)),
        Expr::Paren { inner, .. } | Expr::Origin { expr: inner, .. } => {
            eval_unit_decl_dims_affine(inner, table, depth)
        }
        Expr::Unary {
            op: UnaryOp::Neg,
            expr: inner,
            ..
        } => eval_unit_decl_dims_affine(inner, table, depth),
        Expr::Binary { op, lhs, rhs, span } => {
            let (ld, la) = eval_unit_decl_dims_affine(lhs, table, depth)?;
            let (rd, ra) = eval_unit_decl_dims_affine(rhs, table, depth)?;
            match op {
                BinaryOp::Mul => {
                    if la || ra {
                        return Err(CheckError::UnknownUnit {
                            unit: format!("{ld} * {rd}"),
                            detail: "cannot multiply affine unit".to_owned(),
                            span: *span,
                        });
                    }
                    ld.try_mul(rd)
                        .map(|d| (d, false))
                        .map_err(|err| CheckError::UnknownUnit {
                            unit: format!("{ld} * {rd}"),
                            detail: err.to_string(),
                            span: *span,
                        })
                }
                BinaryOp::Div => {
                    if la || ra {
                        return Err(CheckError::UnknownUnit {
                            unit: format!("{ld} / {rd}"),
                            detail: "cannot divide affine unit".to_owned(),
                            span: *span,
                        });
                    }
                    ld.try_div(rd)
                        .map(|d| (d, false))
                        .map_err(|err| CheckError::UnknownUnit {
                            unit: format!("{ld} / {rd}"),
                            detail: err.to_string(),
                            span: *span,
                        })
                }
                BinaryOp::Add | BinaryOp::Sub if ld == rd => {
                    if *op == BinaryOp::Add && la && ra {
                        return Err(CheckError::UnknownUnit {
                            unit: format!("{ld} + {rd}"),
                            detail: "cannot add two affine units".to_owned(),
                            span: *span,
                        });
                    }
                    if *op == BinaryOp::Sub && !la && ra {
                        return Err(CheckError::UnknownUnit {
                            unit: format!("{ld} - {rd}"),
                            detail: "cannot subtract affine unit from linear unit".to_owned(),
                            span: *span,
                        });
                    }
                    let affine = matches!(
                        (*op, la, ra),
                        (BinaryOp::Add, true, false)
                            | (BinaryOp::Add, false, true)
                            | (BinaryOp::Sub, true, false)
                    );
                    Ok((ld, affine))
                }
                BinaryOp::Add | BinaryOp::Sub => Err(CheckError::DimensionMismatch {
                    op: if *op == BinaryOp::Add { "+" } else { "-" },
                    lhs: ld,
                    rhs: rd,
                    span: *span,
                }),
                BinaryOp::Pow => {
                    if la || ra {
                        return Err(CheckError::UnknownUnit {
                            unit: format!("{ld}^"),
                            detail: "cannot exponentiate affine unit".to_owned(),
                            span: *span,
                        });
                    }
                    if let Some(exp) = extract_int_exp(rhs) {
                        return ld
                            .try_pow_int(exp)
                            .map(|d| (d, false))
                            .map_err(|err| CheckError::UnknownUnit {
                                unit: format!("{ld}^{exp}"),
                                detail: err.to_string(),
                                span: *span,
                            });
                    }
                    if let Some((num, den)) = extract_rational_exp(rhs) {
                        if ld == Dims::DIMENSIONLESS {
                            return Ok((Dims::DIMENSIONLESS, false));
                        }
                        return ld
                            .checked_pow_rational(num, den)
                            .map(|d| (d, false))
                            .map_err(|err| CheckError::UnknownUnit {
                                unit: format!("{ld}^({num}/{den})"),
                                detail: err.to_string(),
                                span: *span,
                            });
                    }
                    Ok((ld, false))
                }
                _ => Ok((ld, la)),
            }
        }
        _ => Err(CheckError::UnknownUnit {
            unit: String::new(),
            detail: "unsupported unit alias expression".to_owned(),
            span: expr.span(),
        }),
    }
}
