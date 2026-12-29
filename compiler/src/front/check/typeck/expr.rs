use std::collections::BTreeMap;

use crate::front::syntax::{Expr, QuantifierKind, UnaryOp};

use crate::front::check::error::CheckError;
use crate::front::check::hir::Ty;
use crate::front::check::typeck::Checker;
use crate::front::check::typeck::builtins::is_builtin_const;
use crate::front::check::typeck::join::{check_descriptor_field, check_join_options};
use crate::front::check::typeck::ops::{
    bind_pattern, check_asym_tol_value, check_binary_op, check_bool_cond, check_cast_ty,
    check_fit_value, check_tol_value, unify_pair,
};
use crate::front::check::typeck::types::resolve_type_expr;
use crate::front::check::typeck::units::unit_expr_to_ty_with_table;

impl Checker<'_> {
    pub(crate) fn check_expr(
        &mut self,
        file: &str,
        label: &str,
        expr: &Expr,
        env: &BTreeMap<String, Ty>,
    ) -> Result<Ty, CheckError> {
        match expr {
            Expr::Int { .. } => Ok(Ty::U32),
            Expr::Float { .. } => Ok(Ty::F64),
            Expr::Bool { .. } => Ok(Ty::Bool),
            Expr::Str { .. } | Expr::RawStr { .. } => Ok(Ty::Str),
            Expr::DotVariant { .. } | Expr::Error { .. } => Ok(Ty::Unknown),
            Expr::SelfRef { .. } => Ok(env.get("self").cloned().unwrap_or(Ty::Unknown)),
            Expr::Quantity { unit, span, .. } => {
                unit_expr_to_ty_with_table(unit, self.table, *span)
            }
            Expr::Ident { name, .. } => {
                if let Some(ty) = env.get(name) {
                    Ok(ty.clone())
                } else if is_builtin_const(name) {
                    Ok(Ty::Qty(arc_kernel::units::Dims::DIMENSIONLESS))
                } else if let Some(inv_ref) = self.table.lookup_invariant(name) {
                    let mut params = Vec::with_capacity(inv_ref.decl.params.len());
                    for p in &inv_ref.decl.params {
                        params.push(resolve_type_expr(&p.ty, self.table)?);
                    }
                    Ok(Ty::Fn {
                        params,
                        ret: Box::new(Ty::Bool),
                    })
                } else {
                    Ok(Ty::Unknown)
                }
            }
            Expr::Paren { inner, .. } => self.check_expr(file, label, inner, env),
            Expr::Anchor { target, .. } => self.check_expr(file, label, target, env),
            Expr::Cast {
                expr: inner,
                target_unit,
                span,
            } => {
                let ety = self.check_expr(file, label, inner, env)?;
                let target_ty = unit_expr_to_ty_with_table(target_unit, self.table, *span)?;
                check_cast_ty(&ety, &target_ty, *span)
            }
            Expr::Fit { value, span, .. } => {
                let vty = self.check_expr(file, label, value, env)?;
                check_fit_value(&vty, *span)?;
                Ok(vty)
            }
            Expr::Origin {
                expr: inner,
                origin,
                ..
            } => {
                self.record_origin(file, label, origin, env)?;
                self.check_expr(file, label, inner, env)
            }
            Expr::Tolerance { value, tol, span } => {
                let vty = self.check_expr(file, label, value, env)?;
                let dty = self.check_expr(file, label, &tol.delta, env)?;
                check_tol_value(&vty, &dty, tol.is_percent, *span)?;
                Ok(vty)
            }
            Expr::AsymTolerance {
                base,
                upper,
                lower,
                span,
            } => {
                let bty = self.check_expr(file, label, base, env)?;
                let uty = self.check_expr(file, label, upper, env)?;
                let lty = self.check_expr(file, label, lower, env)?;
                check_asym_tol_value(&bty, &uty, &lty, *span)?;
                Ok(bty)
            }
            Expr::Range {
                start, end, span, ..
            } => {
                let st = self.check_expr(file, label, start, env)?;
                let et = self.check_expr(file, label, end, env)?;
                let elem = unify_pair("..", st, et, *span)?;
                Ok(Ty::Range(Box::new(elem)))
            }
            Expr::Unary {
                op,
                expr: inner,
                span,
            } => {
                let ty = self.check_expr(file, label, inner, env)?;
                match op {
                    UnaryOp::Neg => {
                        if matches!(ty, Ty::Bool | Ty::Str | Ty::Unit) {
                            return Err(CheckError::TypeMismatch {
                                expected: "numeric or quantity (-)".to_owned(),
                                found: ty.display_name(),
                                span: *span,
                            });
                        }
                        if matches!(ty, Ty::AffineQty(_))
                            && !matches!(inner.as_ref(), Expr::Quantity { .. })
                        {
                            return Err(CheckError::TypeMismatch {
                                expected: "linear quantity or numeric (-)".to_owned(),
                                found: ty.display_name(),
                                span: *span,
                            });
                        }
                        Ok(ty)
                    }
                    UnaryOp::Not => {
                        check_bool_cond(&ty, "!", *span)?;
                        Ok(Ty::Bool)
                    }
                }
            }
            Expr::Binary { op, lhs, rhs, span } => {
                let lt = self.check_expr(file, label, lhs, env)?;
                let rt = self.check_expr(file, label, rhs, env)?;
                check_binary_op(*op, lt, rt, lhs, rhs, *span)
            }
            Expr::Pipe { lhs, rhs, span } => {
                let lhs_ty = self.check_expr(file, label, lhs, env)?;
                self.check_pipe(file, label, lhs_ty, rhs, env, *span)
            }
            Expr::Field { target, .. } => {
                let _ = self.check_expr(file, label, target, env)?;
                Ok(Ty::Unknown)
            }
            Expr::Index { target, index, .. } => {
                let t_ty = self.check_expr(file, label, target, env)?;
                let _ = self.check_expr(file, label, index, env)?;
                match t_ty {
                    Ty::List(inner) => Ok(*inner),
                    _ => Ok(Ty::Unknown),
                }
            }
            Expr::Call {
                callee,
                args,
                arg_names,
                span,
            } => self.check_call(file, label, callee, (args, arg_names), env, *span),
            Expr::Placed {
                value,
                hosts,
                options,
                ..
            } => {
                let vty = self.check_expr(file, label, value, env)?;
                for h in hosts {
                    let _ = self.check_expr(file, label, h, env)?;
                }
                let mut opt_tys = Vec::with_capacity(options.len());
                for opt in options {
                    opt_tys.push(self.check_expr(file, label, &opt.value, env)?);
                }
                check_join_options(options, &opt_tys)?;
                Ok(vty)
            }
            Expr::FactoredUnit { expr, unit, span } => {
                let unit_ty = unit_expr_to_ty_with_table(unit, self.table, *span)?;
                self.check_factored_unit(file, label, expr, &unit_ty, env, *span)
            }
            Expr::StructLit {
                target,
                fields,
                spread,
                ..
            } => {
                let op_name = target.segments.last().map(String::as_str).unwrap_or("");
                for f in fields {
                    if let Some(ref v) = f.value {
                        let fty = self.check_expr(file, label, v, env)?;
                        check_descriptor_field(op_name, &f.name, &fty, v.span())?;
                    } else if let Some(fty) = env.get(&f.name) {
                        check_descriptor_field(op_name, &f.name, fty, f.span)?;
                    }
                }
                if let Some(s) = spread {
                    let _ = self.check_expr(file, label, s, env)?;
                }
                if let Some(name) = target.segments.last()
                    && self.table.parts.contains_key(name)
                {
                    return Ok(Ty::Part(name.clone()));
                }
                Ok(Ty::Unknown)
            }
            Expr::List { items, span } => {
                let mut elem = Ty::Unknown;
                for it in items {
                    let it_ty = self.check_expr(file, label, it, env)?;
                    elem = unify_pair("list", elem, it_ty, *span)?;
                }
                Ok(Ty::List(Box::new(elem)))
            }
            Expr::Tuple { items, .. } => {
                let mut out = Vec::with_capacity(items.len());
                for it in items {
                    out.push(self.check_expr(file, label, it, env)?);
                }
                Ok(Ty::Tuple(out))
            }
            Expr::Block { stmts, tail, .. } => {
                let mut local = env.clone();
                for s in stmts {
                    self.check_stmt(file, label, s, &mut local)?;
                }
                match tail {
                    Some(t) => self.check_expr(file, label, t, &local),
                    None => Ok(Ty::Unit),
                }
            }
            Expr::Provide { body, .. } => self.check_expr(file, label, body, env),
            Expr::If {
                cond,
                then_branch,
                else_branch,
                span,
            } => {
                let cty = self.check_expr(file, label, cond, env)?;
                check_bool_cond(&cty, "if", *span)?;
                let tt = self.check_expr(file, label, then_branch, env)?;
                if let Some(eb) = else_branch {
                    let et = self.check_expr(file, label, eb, env)?;
                    unify_pair("if/else", tt, et, *span)
                } else {
                    Ok(tt)
                }
            }
            Expr::Match {
                scrutinee, arms, ..
            } => {
                let scrut_ty = self.check_expr(file, label, scrutinee, env)?;
                let mut out = Ty::Unknown;
                for arm in arms {
                    let mut local = env.clone();
                    bind_pattern(&arm.pattern, &scrut_ty, &mut local);
                    if let Some(ref g) = arm.guard {
                        let gty = self.check_expr(file, label, g, &local)?;
                        check_bool_cond(&gty, "if", arm.span)?;
                    }
                    let arm_ty = self.check_expr(file, label, &arm.body, &local)?;
                    out = unify_pair("match", out, arm_ty, arm.span)?;
                }
                Ok(out)
            }
            Expr::For {
                var,
                pattern,
                iter,
                filter,
                body,
                span,
            } => {
                let iter_ty = self.check_expr(file, label, iter, env)?;
                let elem_ty = match iter_ty {
                    Ty::Range(inner) | Ty::List(inner) => *inner,
                    _ => Ty::Unknown,
                };
                let mut local = env.clone();
                if let Some(pat) = pattern {
                    bind_pattern(pat, &elem_ty, &mut local);
                } else {
                    local.insert(var.clone(), elem_ty);
                }
                if let Some(f) = filter {
                    let fty = self.check_expr(file, label, f, &local)?;
                    check_bool_cond(&fty, "where", *span)?;
                }
                let body_ty = self.check_expr(file, label, body, &local)?;
                Ok(Ty::List(Box::new(body_ty)))
            }
            Expr::Quantifier {
                kind,
                var,
                iter,
                filter,
                body,
                span,
            } => {
                let iter_ty = self.check_expr(file, label, iter, env)?;
                let elem_ty = match iter_ty {
                    Ty::Range(inner) | Ty::List(inner) => *inner,
                    _ => Ty::Unknown,
                };
                let mut local = env.clone();
                local.insert(var.clone(), elem_ty);
                if let Some(f) = filter {
                    let fty = self.check_expr(file, label, f, &local)?;
                    check_bool_cond(&fty, "where", *span)?;
                }
                let body_ty = self.check_expr(file, label, body, &local)?;
                let ctx = match kind {
                    QuantifierKind::Forall => "forall",
                    QuantifierKind::Exists => "exists",
                };
                check_bool_cond(&body_ty, ctx, *span)?;
                Ok(Ty::Bool)
            }
            Expr::Lambda { params, body, .. } => {
                let mut local = env.clone();
                let mut ptys = Vec::with_capacity(params.len());
                for p in params {
                    let pty = match &p.ty {
                        Some(t) => self.resolve_type(t)?,
                        None => Ty::Unknown,
                    };
                    ptys.push(pty.clone());
                    local.insert(p.name.clone(), pty);
                }
                let ret = self.check_expr(file, label, body, &local)?;
                Ok(Ty::Fn {
                    params: ptys,
                    ret: Box::new(ret),
                })
            }
        }
    }

    fn check_factored_unit(
        &mut self,
        file: &str,
        label: &str,
        expr: &Expr,
        unit_ty: &Ty,
        env: &BTreeMap<String, Ty>,
        span: crate::front::syntax::Span,
    ) -> Result<Ty, CheckError> {
        let unit_dims = unit_ty.dims().unwrap_or(arc_kernel::units::Dims::DIMENSIONLESS);
        match expr {
            Expr::Paren { inner, .. } => {
                self.check_factored_unit(file, label, inner, unit_ty, env, span)
            }
            Expr::Range { start, end, .. } => {
                self.check_factored_bound(file, label, start, unit_dims, env, span)?;
                self.check_factored_bound(file, label, end, unit_dims, env, span)?;
                Ok(Ty::Range(Box::new(unit_ty.clone())))
            }
            Expr::List { items, .. } => {
                let mut elem = unit_ty.clone();
                let mut saw_item = false;
                for it in items {
                    let it_ty = self.check_factored_unit(file, label, it, unit_ty, env, span)?;
                    if !saw_item {
                        elem = it_ty;
                        saw_item = true;
                    } else {
                        elem = unify_pair("list", elem, it_ty, span)?;
                    }
                }
                Ok(Ty::List(Box::new(elem)))
            }
            _ => {
                let ty = self.check_expr(file, label, expr, env)?;
                match ty {
                    Ty::Unknown => Ok(unit_ty.clone()),
                    other if other.is_numeric_scalar() => Ok(unit_ty.clone()),
                    Ty::Qty(d) if d == arc_kernel::units::Dims::DIMENSIONLESS => Ok(unit_ty.clone()),
                    Ty::Qty(d) | Ty::AffineQty(d) => Err(CheckError::DimensionMismatch {
                        op: "unit",
                        lhs: d,
                        rhs: unit_dims,
                        span,
                    }),
                    other => Err(CheckError::TypeMismatch {
                        expected: "numeric scalar".to_owned(),
                        found: other.display_name(),
                        span,
                    }),
                }
            }
        }
    }

    fn check_factored_bound(
        &mut self,
        file: &str,
        label: &str,
        expr: &Expr,
        unit_dims: arc_kernel::units::Dims,
        env: &BTreeMap<String, Ty>,
        span: crate::front::syntax::Span,
    ) -> Result<(), CheckError> {
        let ty = self.check_expr(file, label, expr, env)?;
        match ty {
            Ty::Unknown => Ok(()),
            other if other.is_numeric_scalar() => Ok(()),
            Ty::Qty(d) | Ty::AffineQty(d)
                if d == unit_dims || d == arc_kernel::units::Dims::DIMENSIONLESS =>
            {
                Ok(())
            }
            Ty::Qty(d) | Ty::AffineQty(d) => Err(CheckError::DimensionMismatch {
                op: "..",
                lhs: d,
                rhs: unit_dims,
                span,
            }),
            other => Err(CheckError::TypeMismatch {
                expected: format!("numeric scalar or qty[{unit_dims}]"),
                found: other.display_name(),
                span,
            }),
        }
    }
}
