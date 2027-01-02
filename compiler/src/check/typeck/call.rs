use std::collections::BTreeMap;

use crate::syntax::{Expr, Span, Stmt};

use crate::check::error::CheckError;
use crate::check::hir::Ty;
use crate::check::typeck::Checker;
use crate::check::typeck::builtins::check_builtin_call;
use crate::check::typeck::inputs::Given;
use crate::check::typeck::join::check_descriptor_field;
use crate::check::typeck::ops::{
    bind_pattern, check_bool_cond, check_dim_pair,
};

fn givens<'e>(args: &'e [Expr], names: &'e [Option<String>], tys: Vec<Ty>) -> Vec<Given<'e>> {
    args.iter()
        .zip(tys)
        .enumerate()
        .map(|(at, (expr, ty))| Given {
            name: names.get(at).and_then(Option::as_deref),
            ty,
            expr: Some(expr),
            span: expr.span(),
        })
        .collect()
}

impl Checker<'_> {
    pub(crate) fn check_call(
        &mut self,
        file: &str,
        label: &str,
        callee: &Expr,
        call_args: (&[Expr], &[Option<String>]),
        env: &BTreeMap<String, Ty>,
        span: Span,
    ) -> Result<Ty, CheckError> {
        let (args, arg_names) = call_args;
        let declared = match callee {
            Expr::Ident { name, .. } if !env.contains_key(name) => self.takes(name),
            _ => None,
        };
        let named = matches!(callee, Expr::Ident { name, .. } if !env.contains_key(name));
        let callee_ty = if named && (declared.is_some() || self.program.is_some()) {
            Ty::Unknown
        } else {
            self.check_expr(file, label, callee, env)?
        };
        let mut arg_tys = Vec::with_capacity(args.len());
        for a in args {
            arg_tys.push(self.check_expr(file, label, a, env)?);
        }
        if let Ty::Fn { params, ret } = callee_ty {
            if params.len() != arg_tys.len() {
                return Err(CheckError::TypeMismatch {
                    expected: format!("{} argument(s)", params.len()),
                    found: format!("{} argument(s)", arg_tys.len()),
                    span,
                });
            }
            for (pt, at) in params.iter().zip(arg_tys.iter()) {
                check_dim_pair("call", pt, at, span)?;
            }
            return Ok(*ret);
        }
        if let Some(takes) = declared {
            let given = givens(args, arg_names, arg_tys);
            self.bind(&takes, &given, true, span)?;
            return Ok(takes.gives);
        }
        if let Expr::Ident { name, .. } = callee {
            let expr_refs: Vec<Option<&Expr>> = args.iter().map(Some).collect();
            if let Some(ret) = check_builtin_call(name, &arg_tys, &expr_refs, span)? {
                return Ok(ret);
            }
            if named && self.program.is_some() && self.unknown_call(name, env) {
                return Err(self.no_such("function or part", name, env, span));
            }
            for (idx, aty) in arg_tys.iter().enumerate() {
                if let Some(Some(aname)) = arg_names.get(idx) {
                    let aspan = args.get(idx).map_or(span, Expr::span);
                    check_descriptor_field(name, aname, aty, aspan)?;
                }
            }
        }
        Ok(Ty::Unknown)
    }

    pub(crate) fn check_pipe(
        &mut self,
        file: &str,
        label: &str,
        lhs_ty: Ty,
        rhs: &Expr,
        env: &BTreeMap<String, Ty>,
        span: Span,
    ) -> Result<Ty, CheckError> {
        match rhs {
            Expr::Call {
                callee,
                args,
                arg_names,
                ..
            } => {
                if let Expr::Ident { name, .. } = callee.as_ref() {
                    if matches!(name.as_str(), "filter" | "any" | "all")
                        && let Ty::List(ref elem) = lhs_ty
                    {
                        for a in args {
                            self.check_list_lambda(file, label, a, elem, env)?;
                        }
                        return if name == "filter" {
                            Ok(lhs_ty)
                        } else {
                            Ok(Ty::Bool)
                        };
                    }
                    if let Some(takes) = self.takes(name) {
                        let mut tys = Vec::with_capacity(args.len());
                        for a in args {
                            tys.push(self.check_expr(file, label, a, env)?);
                        }
                        let mut given = vec![Given { name: None, ty: lhs_ty, expr: None, span }];
                        given.extend(givens(args, arg_names, tys));
                        self.bind(&takes, &given, true, span)?;
                        return Ok(takes.gives);
                    }
                    let mut all_tys = Vec::with_capacity(args.len().saturating_add(1));
                    let mut all_exprs = Vec::with_capacity(args.len().saturating_add(1));
                    all_tys.push(lhs_ty.clone());
                    all_exprs.push(None);
                    for a in args {
                        all_tys.push(self.check_expr(file, label, a, env)?);
                        all_exprs.push(Some(a));
                    }
                    if let Some(ret) = check_builtin_call(name, &all_tys, &all_exprs, span)? {
                        return Ok(ret);
                    }
                }
                self.check_expr(file, label, rhs, env)
            }
            Expr::Ident { name, .. } => {
                if let Some(takes) = self.takes(name) {
                    let given = [Given { name: None, ty: lhs_ty, expr: None, span }];
                    self.bind(&takes, &given, true, span)?;
                    return Ok(takes.gives);
                }
                if let Some(ret) = check_builtin_call(name, &[lhs_ty], &[None], span)? {
                    return Ok(ret);
                }
                self.check_expr(file, label, rhs, env)
            }
            _ => self.check_expr(file, label, rhs, env),
        }
    }

    fn check_list_lambda(
        &mut self,
        file: &str,
        label: &str,
        arg: &Expr,
        elem: &Ty,
        env: &BTreeMap<String, Ty>,
    ) -> Result<(), CheckError> {
        if let Expr::Lambda {
            params, body, span, ..
        } = arg
        {
            let mut local = env.clone();
            for (idx, p) in params.iter().enumerate() {
                let pty = match &p.ty {
                    Some(t) => self.resolve_type(t)?,
                    None if idx == 0 => elem.clone(),
                    None => Ty::Unknown,
                };
                local.insert(p.name.clone(), pty);
            }
            let rty = self.check_expr(file, label, body, &local)?;
            check_bool_cond(&rty, "filter", *span)?;
        } else {
            let _ = self.check_expr(file, label, arg, env)?;
        }
        Ok(())
    }

    fn unknown_call(&self, name: &str, env: &BTreeMap<String, Ty>) -> bool {
        const FLAT: [&str; 7] = ["motion", "pose", "material", "finish", "cut", "loft", "shell"];
        !(FLAT.contains(&name) || self.is_known(name, env))
    }

    pub(crate) fn check_stmt(
        &mut self,
        file: &str,
        label: &str,
        stmt: &Stmt,
        env: &mut BTreeMap<String, Ty>,
    ) -> Result<(), CheckError> {
        let result = self.read_stmt(file, label, stmt, env);
        if let (Err(_), Stmt::Let { name, pattern, .. }) = (&result, stmt) {
            env.insert(name.clone(), Ty::Unknown);
            pattern.iter().for_each(|one| bind_pattern(one, &Ty::Unknown, env));
        }
        self.keep(result)
    }

    fn read_stmt(
        &mut self,
        file: &str,
        label: &str,
        stmt: &Stmt,
        env: &mut BTreeMap<String, Ty>,
    ) -> Result<(), CheckError> {
        match stmt {
            Stmt::Let {
                name,
                pattern,
                ty,
                value,
                origin,
                span,
            } => {
                if let Some(o) = origin {
                    self.record_origin(file, name, o, env)?;
                }
                let vty = self.check_expr(file, name, value, env)?;
                let bound_ty = self.check_binding(ty.as_ref(), vty, value, *span)?;
                if let Some(pat) = pattern {
                    bind_pattern(pat, &bound_ty, env);
                }
                if !name.is_empty() {
                    env.insert(name.clone(), bound_ty);
                }
                Ok(())
            }
            Stmt::Expr { expr, .. } => {
                let _ = self.check_expr(file, label, expr, env)?;
                Ok(())
            }
            Stmt::Require {
                expr, origin, span, ..
            } => {
                if let Some(o) = origin {
                    self.record_origin(file, label, o, env)?;
                }
                let ity = self.check_expr(file, label, expr, env)?;
                check_bool_cond(&ity, "require", *span)
            }
        }
    }
}
