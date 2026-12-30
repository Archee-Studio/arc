use std::collections::{BTreeMap, BTreeSet};

use crate::syntax::{
    Expr, FnDecl, Span, StringSegment, TraitDecl, TraitField, TypeExpr, UnaryOp, parse_expr_str,
    parse_interpolated_segments,
};

use crate::check::error::CheckError;
use crate::check::hir::Ty;
use crate::check::typeck::Checker;
use crate::check::typeck::builtins::is_builtin_const;
use crate::check::near::{listed, meant};
use crate::check::typeck::inputs::{Given, taught};
use crate::check::typeck::join::{check_descriptor_field, is_builtin_struct_target};
use crate::check::typeck::ops::{
    bind_pattern, check_asym_tol_value, check_binary_op, check_bool_cond,
    check_fit_value, check_tol_value, unify_pair,
};
use crate::check::typeck::types::resolve_type_expr_with_params;
use crate::check::typeck::units::unit_expr_to_ty_with_table;

impl Checker<'_> {
    fn fn_value(&self, decl: &FnDecl) -> Result<Ty, CheckError> {
        let generic: BTreeSet<String> = decl.type_params.iter().map(|one| one.name.clone()).collect();
        let read = |ty: &TypeExpr| resolve_type_expr_with_params(ty, self.table, &generic);
        let params: Result<Vec<Ty>, CheckError> =
            decl.params.iter().map(|param| read(&param.ty)).collect();
        let ret = decl.ret_ty.as_ref().map_or(Ok(Ty::Unknown), read)?;
        Ok(Ty::Fn {
            params: params?,
            ret: Box::new(ret),
        })
    }

    fn check_trait_field(
        &self,
        root: &str,
        decl: &TraitDecl,
        name: &str,
        span: Span,
    ) -> Result<Ty, CheckError> {
        for field in &decl.fields {
            match field {
                TraitField::Field { name: known, ty, .. } if known == name => {
                    return self.resolve_type(ty);
                }
                TraitField::Method { name: known, .. } if known == name => return Ok(Ty::Unknown),
                _ => {}
            }
        }
        let known: Vec<&str> = decl
            .fields
            .iter()
            .filter_map(|field| match field {
                TraitField::Field { name, .. } | TraitField::Method { name, .. } => Some(name.as_str()),
                TraitField::AssocType { .. } => None,
            })
            .collect();
        Err(CheckError::UnresolvedSymbol {
            kind: "trait field",
            name: format!("{root}.{name}"),
            hint: format!("{}; it has {}", meant(name, known.iter().copied()), listed(known)),
            span,
        })
    }

    pub(crate) fn check_expr(
        &mut self,
        file: &str,
        label: &str,
        expr: &Expr,
        env: &BTreeMap<String, Ty>,
    ) -> Result<Ty, CheckError> {
        match self.infer(file, label, expr, env) {
            Err(fault) if self.program.is_some() => {
                self.found.push(fault);
                Ok(Ty::Unknown)
            }
            other => other,
        }
    }

    fn check_text(
        &mut self,
        file: &str,
        label: &str,
        content: &str,
        env: &BTreeMap<String, Ty>,
        span: Span,
    ) -> Result<(), CheckError> {
        if self.program.is_none() || !content.contains('$') {
            return Ok(());
        }
        let before = self.found.len();
        for piece in parse_interpolated_segments(content) {
            match piece {
                StringSegment::Literal(_) => {}
                StringSegment::Var(name) => {
                    let _ = self.check_expr(file, label, &Expr::Ident { name, span }, env)?;
                }
                StringSegment::Expr(source) => {
                    let (read, wrong) = parse_expr_str(&source);
                    if let Some(err) = wrong.first() {
                        let message = format!("`{source}` in a text: {}", err.message);
                        self.found.push(taught(message, span));
                    } else {
                        let _ = self.check_expr(file, label, &read, env)?;
                    }
                }
            }
        }
        for fault in self.found.iter_mut().skip(before) {
            *fault = taught(fault.to_string(), span);
        }
        Ok(())
    }

    fn infer(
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
            Expr::RawStr { .. } => Ok(Ty::Str),
            Expr::Str { value, span } => {
                self.check_text(file, label, value, env, *span)?;
                Ok(Ty::Str)
            }
            Expr::DotVariant { .. } | Expr::Error { .. } => Ok(Ty::Unknown),
            Expr::SelfRef { .. } => Ok(env.get("self").cloned().unwrap_or(Ty::Unknown)),
            Expr::Quantity { unit, span, .. } => {
                unit_expr_to_ty_with_table(unit, self.table, *span)
            }
            Expr::Ident { name, span } => {
                if let Some(ty) = env.get(name) {
                    Ok(ty.clone())
                } else if is_builtin_const(name) {
                    Ok(Ty::Qty(arc_kernel::units::Dims::DIMENSIONLESS))
                } else if let Some(known) = self.table.fns.get(name) {
                    self.fn_value(&known.decl)
                } else if self.program.is_some() && !self.is_known(name, env) {
                    Err(self.no_such("name", name, env, *span))
                } else {
                    Ok(Ty::Unknown)
                }
            }
            Expr::Paren { inner, .. } => self.check_expr(file, label, inner, env),
            Expr::Anchor { target, .. } => self.check_expr(file, label, target, env),
            Expr::Fit { value, fit, span } => {
                self.check_fit_class(fit)?;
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
                self.picks(&lt, rhs)?;
                self.picks(&rt, lhs)?;
                check_binary_op(*op, lt, rt, lhs, rhs, *span)
            }
            Expr::Pipe { lhs, rhs, span } => {
                let lhs_ty = self.check_expr(file, label, lhs, env)?;
                self.check_pipe(file, label, lhs_ty, rhs, env, *span)
            }
            Expr::Field { target, name, span } => {
                if let Expr::Ident { name: root, .. } = target.as_ref()
                    && !env.contains_key(root)
                    && let Some(offer) = self.table.traits.get(root)
                {
                    return self.check_trait_field(root, &offer.decl, name, *span);
                }
                if let Expr::Ident { name: root, .. } = target.as_ref()
                    && !env.contains_key(root)
                    && let Some(program) = self.program
                {
                    if let Some(home) = program.find_trait(0, root)
                        && let Some(offer) = program.modules.get(home.module).and_then(|one| one.traits.get(&home.name))
                    {
                        return self.check_trait_field(root, offer, name, *span);
                    }
                    if program.find_enum(0, root).is_some() {
                        let fault = self.variant(root, name, *span);
                        return fault.map_or_else(|| Ok(Ty::Enum(root.clone())), Err);
                    }
                }
                let of = self.check_expr(file, label, target, env)?;
                if self.program.is_some() {
                    return self.field(&of, name, *span);
                }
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
                    self.check_place(file, label, h, env)?;
                }
                self.check_options(file, label, options, env)?;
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
                if let (Some(_), [name]) = (self.program, target.segments.as_slice()) {
                    if let Some(takes) = self.takes(name) {
                        let mut given = Vec::with_capacity(fields.len());
                        for one in fields {
                            let bare = Expr::Ident { name: one.name.clone(), span: one.span };
                            let value = one.value.as_ref().unwrap_or(&bare);
                            given.push(Given {
                                name: Some(&one.name),
                                ty: self.check_expr(file, label, value, env)?,
                                expr: one.value.as_ref(),
                                span: one.span,
                            });
                        }
                        self.bind(&takes, &given, spread.is_none(), target.span)?;
                        if let Some(rest) = spread {
                            let _ = self.check_expr(file, label, rest, env)?;
                        }
                        return Ok(takes.gives);
                    }
                    if !is_builtin_struct_target(target) && !self.is_known(name, env) {
                        let fault = self.no_such("part", name, env, target.span);
                        self.found.push(fault);
                    }
                }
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
            Expr::Provide { layers, body, .. } => {
                self.check_layer_names(layers)?;
                self.check_expr(file, label, body, env)
            }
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
                scrutinee, arms, span,
            } => {
                let scrut_ty = self.check_expr(file, label, scrutinee, env)?;
                self.arms(&scrut_ty, arms, *span)?;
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
}
