use std::collections::{BTreeMap, BTreeSet};

use crate::front::syntax::{Expr, Param, Span, Stmt};

use crate::front::check::error::CheckError;
use crate::front::check::hir::Ty;
use crate::front::check::typeck::Checker;
use crate::front::check::typeck::builtins::check_builtin_call;
use crate::front::check::typeck::join::check_descriptor_field;
use crate::front::check::typeck::ops::{
    bind_pattern, check_binding_type, check_bool_cond, check_dim_pair, check_dim_pair_exprs,
    check_domain_compat,
};
use crate::front::check::typeck::types::{resolve_type_expr, resolve_type_expr_with_params};

impl Checker<'_> {
    fn check_fn_args(
        &self,
        params: &[Param],
        ftp: &BTreeSet<String>,
        args: (&[Ty], &[Option<String>]),
        op: &'static str,
        pos_offset: usize,
        span: Span,
    ) -> Result<(), CheckError> {
        let (arg_tys, arg_names) = args;
        for (idx, at) in arg_tys.iter().enumerate() {
            let param = match arg_names.get(idx).and_then(Option::as_deref) {
                Some(pname) => params.iter().find(|p| p.name == pname),
                None => params.get(idx.saturating_add(pos_offset)),
            };
            if let Some(p) = param {
                let pty = resolve_type_expr_with_params(&p.ty, self.table, ftp)?;
                check_dim_pair(op, &pty, at, span)?;
            }
        }
        Ok(())
    }

    fn check_invariant_args(
        &self,
        inv_name: &str,
        params: &[Param],
        args: (&[Ty], &[Option<String>]),
        op: &'static str,
        span: Span,
    ) -> Result<Ty, CheckError> {
        let (arg_tys, arg_names) = args;
        let mut bound = vec![false; params.len()];
        let given = arg_tys.len();
        for (idx, at) in arg_tys.iter().enumerate() {
            let place = match arg_names.get(idx).and_then(Option::as_deref) {
                Some(pname) => params.iter().position(|p| p.name == pname),
                None => (idx < params.len()).then_some(idx),
            };
            let Some(place) = place else {
                if let Some(Some(pname)) = arg_names.get(idx) {
                    return Err(CheckError::TypeMismatch {
                        expected: format!("known parameter of invariant `{inv_name}`"),
                        found: format!("parameter `{pname}`"),
                        span,
                    });
                }
                return Err(CheckError::TypeMismatch {
                    expected: format!("{} argument(s) for invariant `{inv_name}`", params.len()),
                    found: format!("{given} argument(s)"),
                    span,
                });
            };
            let Some(p) = params.get(place) else {
                continue;
            };
            if let Some(slot) = bound.get_mut(place) {
                if *slot {
                    return Err(CheckError::TypeMismatch {
                        expected: format!("unique argument for parameter `{}`", p.name),
                        found: format!("repeated argument for `{}`", p.name),
                        span,
                    });
                }
                *slot = true;
            }
            let pty = resolve_type_expr(&p.ty, self.table)?;
            check_dim_pair(op, &pty, at, span)?;
        }
        for (p, is_bound) in params.iter().zip(bound.iter()) {
            if !*is_bound && p.default.is_none() {
                return Err(CheckError::TypeMismatch {
                    expected: format!("argument for required parameter `{}` of `{inv_name}`", p.name),
                    found: format!("{given} argument(s)"),
                    span,
                });
            }
        }
        Ok(Ty::Bool)
    }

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
        let callee_ty = self.check_expr(file, label, callee, env)?;
        let mut arg_tys = Vec::with_capacity(args.len());
        for a in args {
            arg_tys.push(self.check_expr(file, label, a, env)?);
        }
        if let Expr::Ident { name, .. } = callee
            && !env.contains_key(name)
            && let Some(inv_ref) = self.table.lookup_invariant(name)
        {
            return self.check_invariant_args(
                name,
                &inv_ref.decl.params,
                (&arg_tys, arg_names),
                "call",
                span,
            );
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
        if let Expr::Ident { name, .. } = callee
            && let Some(fn_ref) = self.table.fns.get(name)
        {
            let ftp: BTreeSet<String> = fn_ref
                .decl
                .type_params
                .iter()
                .map(|tp| tp.name.clone())
                .collect();
            self.check_fn_args(&fn_ref.decl.params, &ftp, (&arg_tys, arg_names), "call", 0, span)?;
            if let Some(ref ret) = fn_ref.decl.ret_ty {
                return resolve_type_expr_with_params(ret, self.table, &ftp);
            }
        } else if let Expr::Ident { name, .. } = callee {
            let expr_refs: Vec<Option<&Expr>> = args.iter().map(Some).collect();
            if let Some(ret) = check_builtin_call(name, &arg_tys, &expr_refs, span)? {
                return Ok(ret);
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
                    if let Some(fn_ref) = self.table.fns.get(name) {
                        let ftp: BTreeSet<String> = fn_ref
                            .decl
                            .type_params
                            .iter()
                            .map(|tp| tp.name.clone())
                            .collect();
                        if let Some(first_p) = fn_ref.decl.params.first() {
                            let pty = resolve_type_expr_with_params(&first_p.ty, self.table, &ftp)?;
                            check_dim_pair("|>", &pty, &lhs_ty, span)?;
                        }
                        let mut rhs_tys = Vec::with_capacity(args.len());
                        for a in args {
                            rhs_tys.push(self.check_expr(file, label, a, env)?);
                        }
                        self.check_fn_args(
                            &fn_ref.decl.params,
                            &ftp,
                            (&rhs_tys, arg_names),
                            "|>",
                            1,
                            span,
                        )?;
                        if let Some(ref ret) = fn_ref.decl.ret_ty {
                            return resolve_type_expr_with_params(ret, self.table, &ftp);
                        }
                        return Ok(Ty::Unknown);
                    }
                    if !env.contains_key(name)
                        && let Some(inv_ref) = self.table.lookup_invariant(name)
                    {
                        let params = inv_ref.decl.params.clone();
                        let mut all_tys = Vec::with_capacity(args.len().saturating_add(1));
                        let mut all_names = Vec::with_capacity(arg_names.len().saturating_add(1));
                        all_tys.push(lhs_ty);
                        all_names.push(None);
                        for a in args {
                            all_tys.push(self.check_expr(file, label, a, env)?);
                        }
                        all_names.extend(arg_names.iter().cloned());
                        return self.check_invariant_args(
                            name,
                            &params,
                            (&all_tys, &all_names),
                            "|>",
                            span,
                        );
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
                if let Some(fn_ref) = self.table.fns.get(name) {
                    let ftp: BTreeSet<String> = fn_ref
                        .decl
                        .type_params
                        .iter()
                        .map(|tp| tp.name.clone())
                        .collect();
                    if let Some(first_p) = fn_ref.decl.params.first() {
                        let pty = resolve_type_expr_with_params(&first_p.ty, self.table, &ftp)?;
                        check_dim_pair("|>", &pty, &lhs_ty, span)?;
                    }
                    if let Some(ref ret) = fn_ref.decl.ret_ty {
                        return resolve_type_expr_with_params(ret, self.table, &ftp);
                    }
                    return Ok(Ty::Unknown);
                }
                if !env.contains_key(name)
                    && let Some(inv_ref) = self.table.lookup_invariant(name)
                {
                    return self.check_invariant_args(
                        name,
                        &inv_ref.decl.params,
                        (&[lhs_ty], &[]),
                        "|>",
                        span,
                    );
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

    pub(crate) fn check_stmt(
        &mut self,
        file: &str,
        label: &str,
        stmt: &Stmt,
        env: &mut BTreeMap<String, Ty>,
    ) -> Result<(), CheckError> {
        match stmt {
            Stmt::Let {
                is_proof: _,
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
                let bound_ty = check_binding_type(
                    ty.as_ref(),
                    vty,
                    value,
                    self.table,
                    &self.type_params,
                    *span,
                )?;
                if let Some(pat) = pattern {
                    bind_pattern(pat, &bound_ty, env);
                }
                if !name.is_empty() {
                    env.insert(name.clone(), bound_ty);
                }
                Ok(())
            }
            Stmt::Eq {
                lhs,
                rhs,
                within,
                span,
            } => {
                let lt = self.check_expr(file, label, lhs, env)?;
                let rt = self.check_expr(file, label, rhs, env)?;
                check_dim_pair_exprs("==", &lt, &rt, Some(lhs), Some(rhs), *span)?;
                if let Some(w) = within {
                    let wty = self.check_expr(file, label, w, env)?;
                    check_dim_pair_exprs("within", &lt, &wty, Some(lhs), Some(w), *span)?;
                }
                Ok(())
            }
            Stmt::Rel { expr, .. } | Stmt::Expr { expr, .. } => {
                let _ = self.check_expr(file, label, expr, env)?;
                Ok(())
            }
            Stmt::Invariant {
                expr, origin, span, ..
            } => {
                if let Some(o) = origin {
                    self.record_origin(file, label, o, env)?;
                }
                let ity = self.check_expr(file, label, expr, env)?;
                check_bool_cond(&ity, "invariant", *span)
            }
            Stmt::Solve {
                name,
                ty,
                domain,
                guess,
                span,
            } => {
                let resolved = self.resolve_type(ty)?;
                if let Some(d) = domain {
                    let dty = self.check_expr(file, name, d, env)?;
                    check_domain_compat(&resolved, &dty, *span)?;
                }
                if let Some(g) = guess {
                    let gty = self.check_expr(file, name, g, env)?;
                    check_dim_pair_exprs("guess", &resolved, &gty, None, Some(g), *span)?;
                }
                env.insert(name.clone(), resolved);
                Ok(())
            }
            Stmt::Connect { from, targets, .. } => {
                if let Some(ref idx) = from.index {
                    let _ = self.check_expr(file, label, idx, env)?;
                }
                for t in targets {
                    if let Some(ref idx) = t.index {
                        let _ = self.check_expr(file, label, idx, env)?;
                    }
                }
                Ok(())
            }
        }
    }
}
