use std::collections::BTreeMap;

use crate::syntax::PartMember;

use crate::check::error::CheckError;
use crate::check::hir::Ty;
use crate::check::typeck::Checker;
use crate::check::typeck::inputs::Given;
use crate::check::typeck::ops::{
    bind_pattern, check_bool_cond,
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
            let result = self.check_member(file, part_name, m, env, ports, child_parts);
            self.keep(result)?;
        }
        Ok(())
    }

    fn check_member(
        &mut self,
        file: &str,
        part_name: &str,
        m: &PartMember,
        env: &mut BTreeMap<String, Ty>,
        ports: &mut BTreeMap<String, String>,
        child_parts: &mut BTreeMap<String, String>,
    ) -> Result<(), CheckError> {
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
                let bound_ty = self.check_binding(ty.as_ref(), vty, value, *span)?;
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
                let bound_ty = self.check_binding(ty.as_ref(), vty, value, *span)?;
                if let Ty::Part(ref pn) = bound_ty {
                    child_parts.insert(name.clone(), pn.clone());
                }
                env.insert(name.clone(), bound_ty);
            }
            PartMember::Port {
                name, path, args, span,
            } => {
                let mut given = Vec::with_capacity(args.len());
                for a in args {
                    given.push(Given {
                        name: None,
                        ty: self.check_expr(file, part_name, a, env)?,
                        expr: Some(a),
                        span: a.span(),
                    });
                }
                if let Some(pname) = path.segments.last() {
                    self.port(pname, &given, *span)?;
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
                let req_env = if !env.contains_key("fea") && self.later.contains("sim") {
                    let mut with_fea = env.clone();
                    with_fea.insert("fea".to_owned(), Ty::Part("FeaResult".to_owned()));
                    Some(with_fea)
                } else {
                    None
                };
                let active = req_env.as_ref().unwrap_or(env);
                if let Some(o) = origin {
                    self.record_origin(file, part_name, o, active)?;
                }
                let ity = self.check_expr(file, part_name, expr, active)?;
                check_bool_cond(&ity, "require", *span)?;
            }
            PartMember::Join {
                targets,
                hosts,
                options,
                entries,
                ..
            } => {
                for place in targets.iter().chain(hosts) {
                    self.check_place(file, part_name, place, env)?;
                }
                self.check_options(file, part_name, options, env)?;
                for entry in entries {
                    self.check_place(file, part_name, &entry.target, env)?;
                    self.check_options(file, part_name, &entry.options, env)?;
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
        Ok(())
    }
}
