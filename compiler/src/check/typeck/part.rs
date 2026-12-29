use std::collections::BTreeMap;

use crate::syntax::PartMember;

use crate::check::error::CheckError;
use crate::check::hir::Ty;
use crate::check::typeck::Checker;
use crate::check::typeck::join::check_join_options;
use crate::check::typeck::ops::{
    bind_pattern, check_binding_type, check_bool_cond,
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
                PartMember::Unknown {
                    name,
                    ty,
                    domain,
                    origin,
                    span,
                } => {
                    let resolved = self.resolve_type(ty)?;
                    if let Some(d) = domain {
                        let dty = self.check_expr(file, name, d, env)?;
                        check_domain_compat(&resolved, &dty, *span)?;
                    }
                    if let Some(o) = origin {
                        self.record_origin(file, &format!("{part_name}.{name}"), o, env)?;
                    }
                    env.insert(name.clone(), resolved);
                }
                PartMember::Expr { expr, .. } => {
                    let _ = self.check_expr(file, part_name, expr, env)?;
                }
                PartMember::Require {
                    expr, origin, span, ..
                } => {
                    if let Some(o) = origin {
                        self.record_origin(file, part_name, o, env)?;
                    }
                    let ity = self.check_expr(file, part_name, expr, env)?;
                    check_bool_cond(&ity, "require", *span)?;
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
