use std::collections::BTreeMap;

use crate::front::syntax::PartMember;

use crate::front::check::error::CheckError;
use crate::front::check::hir::Ty;
use crate::front::check::typeck::Checker;
use crate::front::check::typeck::join::check_join_options;
use crate::front::check::typeck::ops::{
    bind_pattern, check_binding_type, check_bool_cond, check_dim_pair, check_dim_pair_exprs,
    check_domain_compat,
};

impl Checker<'_> {
    pub(crate) fn check_part_members(
        &mut self,
        file: &str,
        part_name: &str,
        members: &[PartMember],
        env: &mut BTreeMap<String, Ty>,
        ports: &mut BTreeMap<String, String>,
        child_parts: &mut BTreeMap<String, String>,
    ) -> Result<(), CheckError> {
        for m in members {
            match m {
                PartMember::Attributed { member, .. } => {
                    self.check_part_members(
                        file,
                        part_name,
                        std::slice::from_ref(member.as_ref()),
                        env,
                        ports,
                        child_parts,
                    )?;
                }
                PartMember::Let {
                    is_proof: _,
                    name,
                    pattern,
                    ty,
                    value,
                    origin,
                    span,
                } => {
                    let lbl = format!("{part_name}.{name}");
                    if let Some(o) = origin {
                        self.record_origin(file, &lbl, o, env)?;
                    }
                    let vty = self.check_expr(file, &lbl, value, env)?;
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
                        if let Ty::Part(ref pn) = bound_ty {
                            child_parts.insert(name.clone(), pn.clone());
                        }
                        env.insert(name.clone(), bound_ty);
                    }
                }
                PartMember::Assign {
                    name,
                    ty,
                    value,
                    origin,
                    span,
                } => {
                    let lbl = format!("{part_name}.{name}");
                    if let Some(o) = origin {
                        self.record_origin(file, &lbl, o, env)?;
                    }
                    let vty = self.check_expr(file, &lbl, value, env)?;
                    let bound_ty = check_binding_type(
                        ty.as_ref(),
                        vty,
                        value,
                        self.table,
                        &self.type_params,
                        *span,
                    )?;
                    if let Ty::Part(ref pn) = bound_ty {
                        child_parts.insert(name.clone(), pn.clone());
                    }
                    env.insert(name.clone(), bound_ty);
                }
                PartMember::Port {
                    name, path, args, ..
                } => {
                    for a in args {
                        let _ = self.check_expr(file, part_name, a, env)?;
                    }
                    if let Some(pname) = path.segments.last() {
                        ports.insert(name.clone(), pname.clone());
                        env.insert(name.clone(), Ty::Port(pname.clone()));
                    }
                }
                PartMember::Solve {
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
                }
                PartMember::Eq {
                    lhs,
                    rhs,
                    within,
                    span,
                } => {
                    let lt = self.check_expr(file, part_name, lhs, env)?;
                    let rt = self.check_expr(file, part_name, rhs, env)?;
                    check_dim_pair_exprs("==", &lt, &rt, Some(lhs), Some(rhs), *span)?;
                    if let Some(w) = within {
                        let wty = self.check_expr(file, part_name, w, env)?;
                        check_dim_pair_exprs("within", &lt, &wty, Some(lhs), Some(w), *span)?;
                    }
                }
                PartMember::Minimize {
                    expr,
                    condition,
                    span,
                }
                | PartMember::Maximize {
                    expr,
                    condition,
                    span,
                } => {
                    let _ = self.check_expr(file, part_name, expr, env)?;
                    if let Some(cond) = condition {
                        let cty = self.check_expr(file, part_name, cond, env)?;
                        check_bool_cond(&cty, "where", *span)?;
                    }
                }
                PartMember::Rel { expr, .. } | PartMember::Expr { expr, .. } => {
                    let _ = self.check_expr(file, part_name, expr, env)?;
                }
                PartMember::Invariant {
                    expr, origin, span, ..
                } => {
                    if let Some(o) = origin {
                        self.record_origin(file, part_name, o, env)?;
                    }
                    let ity = self.check_expr(file, part_name, expr, env)?;
                    check_bool_cond(&ity, "invariant", *span)?;
                }
                PartMember::Connect { from, targets, .. } => {
                    if let Some(ref idx) = from.index {
                        let _ = self.check_expr(file, part_name, idx, env)?;
                    }
                    for t in targets {
                        if let Some(ref idx) = t.index {
                            let _ = self.check_expr(file, part_name, idx, env)?;
                        }
                    }
                }
                PartMember::Join {
                    targets,
                    hosts,
                    options,
                    entries,
                    ..
                } => {
                    for t in targets {
                        let _ = self.check_expr(file, part_name, t, env)?;
                    }
                    for h in hosts {
                        let _ = self.check_expr(file, part_name, h, env)?;
                    }
                    let mut opt_tys = Vec::with_capacity(options.len());
                    for opt in options {
                        opt_tys.push(self.check_expr(file, part_name, &opt.value, env)?);
                    }
                    check_join_options(options, &opt_tys)?;
                    for entry in entries {
                        let _ = self.check_expr(file, part_name, &entry.target, env)?;
                        let mut entry_opt_tys = Vec::with_capacity(entry.options.len());
                        for opt in &entry.options {
                            entry_opt_tys.push(self.check_expr(
                                file,
                                part_name,
                                &opt.value,
                                env,
                            )?);
                        }
                        check_join_options(&entry.options, &entry_opt_tys)?;
                    }
                }
                PartMember::Case { members, .. } => {
                    let mut ce = env.clone();
                    self.check_part_members(file, part_name, members, &mut ce, ports, child_parts)?;
                }
                PartMember::Sweep {
                    var,
                    range,
                    step,
                    members,
                    span,
                } => {
                    let rty = self.check_expr(file, part_name, range, env)?;
                    let elem_ty = match rty {
                        Ty::Range(inner) | Ty::List(inner) => *inner,
                        other => other,
                    };
                    if let Some(st) = step {
                        let sty = self.check_expr(file, part_name, st, env)?;
                        check_dim_pair("step", &elem_ty, &sty, *span)?;
                    }
                    let mut se = env.clone();
                    se.insert(var.clone(), elem_ty);
                    self.check_part_members(file, part_name, members, &mut se, ports, child_parts)?;
                }
                PartMember::If {
                    cond,
                    then_members,
                    else_members,
                    span,
                } => {
                    let cty = self.check_expr(file, part_name, cond, env)?;
                    check_bool_cond(&cty, "if", *span)?;
                    let mut te = env.clone();
                    self.check_part_members(
                        file,
                        part_name,
                        then_members,
                        &mut te,
                        ports,
                        child_parts,
                    )?;
                    let mut ee = env.clone();
                    self.check_part_members(
                        file,
                        part_name,
                        else_members,
                        &mut ee,
                        ports,
                        child_parts,
                    )?;
                }
            }
        }
        Ok(())
    }
}
