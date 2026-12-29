use crate::front::syntax::{Expr, PartDecl, PartMember};

use crate::front::lint::expr_refs::{
    collect_expr_refs, collect_origin_refs, collect_pattern_binds, collect_type_refs,
};
use crate::front::lint::walk::{BindingEntry, LintCtx, SolveEntry, mark_used};
use crate::front::lint::walk_stmt::ConnKey;

fn register_member_bindings(member: &PartMember, scope: &mut Vec<BindingEntry>) {
    match member {
        PartMember::Attributed { member: inner, .. } => register_member_bindings(inner, scope),
        PartMember::Let {
            name,
            pattern,
            span,
            ..
        } => {
            if let Some(pat) = pattern {
                let mut binds = Vec::new();
                collect_pattern_binds(pat, &mut binds);
                for b in binds {
                    scope.push(BindingEntry {
                        name: b.to_owned(),
                        span: *span,
                        used: false,
                    });
                }
            } else if !name.is_empty() {
                scope.push(BindingEntry {
                    name: name.clone(),
                    span: *span,
                    used: false,
                });
            }
        }
        PartMember::Assign { name, span, .. } => {
            scope.push(BindingEntry {
                name: name.clone(),
                span: *span,
                used: false,
            });
        }
        _ => {}
    }
}

impl<'a> LintCtx<'a> {
    pub(crate) fn visit_part(&mut self, part: &PartDecl) {
        self.check_params(&part.params);
        self.check_contracts(&part.contracts);
        if let Some(dec) = &part.decreases {
            self.visit_expr(dec);
        }
        let mut scopes: Vec<Vec<BindingEntry>> = vec![Vec::new()];
        let mut connections: Vec<Vec<ConnKey>> = vec![Vec::new()];
        let mut solves: Vec<SolveEntry> = Vec::new();
        let mut constraint_refs: Vec<String> = Vec::new();

        self.walk_part_members(
            &part.members,
            &mut scopes,
            &mut connections,
            &mut solves,
            &mut constraint_refs,
        );

        for contract in &part.contracts {
            let mut refs = Vec::new();
            collect_expr_refs(&contract.expr, &mut refs);
            mark_used(&mut scopes, &refs);
            for r in refs {
                constraint_refs.push(r.to_owned());
            }
        }

        self.finish_solves(solves, &constraint_refs);
        if let Some(top) = scopes.pop() {
            self.finish_unused_bindings(top);
        }
    }

    pub(crate) fn visit_expr_mark(&mut self, expr: &Expr, scopes: &mut [Vec<BindingEntry>]) {
        self.visit_expr(expr);
        let mut refs = Vec::new();
        collect_expr_refs(expr, &mut refs);
        mark_used(scopes, &refs);
    }

    pub(crate) fn visit_constraint_expr(
        &mut self,
        expr: &Expr,
        scopes: &mut [Vec<BindingEntry>],
        constraint_refs: &mut Vec<String>,
    ) {
        self.visit_expr(expr);
        let mut refs = Vec::new();
        collect_expr_refs(expr, &mut refs);
        mark_used(scopes, &refs);
        for r in refs {
            constraint_refs.push(r.to_owned());
        }
    }

    fn walk_member_branch(
        &mut self,
        members: &[PartMember],
        prebound: Option<BindingEntry>,
        scopes: &mut Vec<Vec<BindingEntry>>,
        connections: &mut Vec<Vec<ConnKey>>,
        constraint_refs: &mut Vec<String>,
    ) {
        let mut scope = Vec::new();
        if let Some(entry) = prebound {
            scope.push(entry);
        }
        scopes.push(scope);
        connections.push(Vec::new());
        let mut branch_solves = Vec::new();
        let mut local_refs = Vec::new();
        self.walk_part_members(
            members,
            scopes,
            connections,
            &mut branch_solves,
            &mut local_refs,
        );
        self.finish_solves(branch_solves, &local_refs);
        let _ = connections.pop();
        if let Some(finished) = scopes.pop() {
            for r in local_refs {
                if !finished.iter().any(|b| b.name == r) {
                    constraint_refs.push(r);
                }
            }
            self.finish_unused_bindings(finished);
        }
    }

    fn walk_part_members(
        &mut self,
        members: &[PartMember],
        scopes: &mut Vec<Vec<BindingEntry>>,
        connections: &mut Vec<Vec<ConnKey>>,
        solves: &mut Vec<SolveEntry>,
        constraint_refs: &mut Vec<String>,
    ) {
        if let Some(cur) = scopes.last_mut() {
            for member in members {
                register_member_bindings(member, cur);
            }
        }
        for member in members {
            self.walk_part_member(member, scopes, connections, solves, constraint_refs);
        }
    }

    fn walk_part_member(
        &mut self,
        member: &PartMember,
        scopes: &mut Vec<Vec<BindingEntry>>,
        connections: &mut Vec<Vec<ConnKey>>,
        solves: &mut Vec<SolveEntry>,
        constraint_refs: &mut Vec<String>,
    ) {
        match member {
            PartMember::Attributed {
                attrs,
                member: inner,
                ..
            } => {
                for attr in attrs {
                    for arg in &attr.args {
                        self.visit_expr_mark(&arg.value, scopes);
                    }
                }
                self.walk_part_member(inner, scopes, connections, solves, constraint_refs);
            }
            PartMember::Let {
                ty, value, origin, ..
            }
            | PartMember::Assign {
                ty, value, origin, ..
            } => {
                let mut refs = Vec::new();
                if let Some(t) = ty {
                    collect_type_refs(t, &mut refs);
                }
                if let Some(o) = origin {
                    self.check_origin(o);
                    collect_origin_refs(o, &mut refs);
                }
                self.visit_expr(value);
                collect_expr_refs(value, &mut refs);
                mark_used(scopes, &refs);
            }
            PartMember::Port { args, .. } => {
                for arg in args {
                    self.visit_expr_mark(arg, scopes);
                }
            }
            PartMember::Solve {
                name,
                ty,
                domain,
                guess,
                span,
            } => {
                let mut refs = Vec::new();
                collect_type_refs(ty, &mut refs);
                if let Some(d) = domain {
                    self.visit_expr(d);
                    collect_expr_refs(d, &mut refs);
                }
                if let Some(g) = guess {
                    self.visit_expr(g);
                    collect_expr_refs(g, &mut refs);
                }
                mark_used(scopes, &refs);
                solves.push(SolveEntry {
                    name: name.clone(),
                    span: *span,
                    ty_end: ty.span().end,
                    has_domain: domain.is_some(),
                    constrained: false,
                });
            }
            PartMember::Eq {
                lhs, rhs, within, ..
            } => {
                self.visit_constraint_expr(lhs, scopes, constraint_refs);
                self.visit_constraint_expr(rhs, scopes, constraint_refs);
                if let Some(w) = within {
                    self.visit_constraint_expr(w, scopes, constraint_refs);
                }
            }
            PartMember::Rel { expr, .. } => {
                self.visit_constraint_expr(expr, scopes, constraint_refs);
            }
            PartMember::Minimize {
                expr, condition, ..
            }
            | PartMember::Maximize {
                expr, condition, ..
            } => {
                self.visit_expr_mark(expr, scopes);
                if let Some(cond) = condition {
                    self.visit_expr_mark(cond, scopes);
                }
            }
            PartMember::Connect {
                from,
                targets,
                span,
            } => {
                self.check_connect(from, targets, *span, scopes, connections);
            }
            PartMember::Join {
                targets,
                hosts,
                options,
                entries,
                ..
            } => {
                for t in targets {
                    self.visit_expr_mark(t, scopes);
                }
                for h in hosts {
                    self.visit_expr_mark(h, scopes);
                }
                for opt in options {
                    self.visit_expr_mark(&opt.value, scopes);
                }
                for entry in entries {
                    self.visit_expr_mark(&entry.target, scopes);
                    for opt in &entry.options {
                        self.visit_expr_mark(&opt.value, scopes);
                    }
                }
            }
            PartMember::Invariant {
                expr,
                origin,
                span,
                ..
            } => {
                if let Some(o) = origin {
                    self.check_origin(o);
                    let mut orefs = Vec::new();
                    collect_origin_refs(o, &mut orefs);
                    mark_used(scopes, &orefs);
                }
                self.check_empty_invariant_expr(expr, *span, "invariant");
                self.visit_constraint_expr(expr, scopes, constraint_refs);
            }
            PartMember::Case { members, .. } => {
                self.walk_member_branch(members, None, scopes, connections, constraint_refs);
            }
            PartMember::Sweep {
                var,
                range,
                step,
                members,
                span,
            } => {
                self.visit_expr_mark(range, scopes);
                if let Some(s) = step {
                    self.visit_expr_mark(s, scopes);
                }
                let pre = BindingEntry {
                    name: var.clone(),
                    span: *span,
                    used: true,
                };
                self.walk_member_branch(members, Some(pre), scopes, connections, constraint_refs);
            }
            PartMember::If {
                cond,
                then_members,
                else_members,
                ..
            } => {
                self.visit_expr_mark(cond, scopes);
                self.walk_member_branch(then_members, None, scopes, connections, constraint_refs);
                if !else_members.is_empty() {
                    self.walk_member_branch(
                        else_members,
                        None,
                        scopes,
                        connections,
                        constraint_refs,
                    );
                }
            }
            PartMember::Expr { expr, .. } => {
                self.visit_expr_mark(expr, scopes);
            }
        }
    }
}
