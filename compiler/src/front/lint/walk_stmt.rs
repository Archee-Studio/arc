use crate::front::syntax::{ConnectEndpoint, Stmt, TestDecl, format_expr};

use crate::front::lint::expr_refs::{
    collect_connect_endpoint_refs, collect_expr_refs, collect_origin_refs, collect_pattern_binds,
    collect_type_refs,
};
use crate::front::lint::rule::LintRuleId;
use crate::front::lint::walk::{BindingEntry, LintCtx, SolveEntry, mark_used};
use arc_sys::io::Fix;

pub(crate) type EndpointKey = (Vec<String>, Option<String>, Option<String>);
pub(crate) type ConnKey = (EndpointKey, EndpointKey);

pub(crate) fn endpoint_key(ep: &ConnectEndpoint) -> EndpointKey {
    (
        ep.path.segments.clone(),
        ep.anchor.clone(),
        ep.index.as_ref().map(format_expr),
    )
}

pub(crate) fn fmt_endpoint(ep: &ConnectEndpoint) -> String {
    let mut out = ep.path.segments.join(".");
    if let Some(anchor) = &ep.anchor {
        out.push('#');
        out.push_str(anchor);
    }
    if let Some(idx) = &ep.index {
        out.push('[');
        out.push_str(&format_expr(idx));
        out.push(']');
    }
    out
}

impl<'a> LintCtx<'a> {
    pub(crate) fn check_connect(
        &mut self,
        from: &ConnectEndpoint,
        targets: &[ConnectEndpoint],
        span: crate::front::syntax::Span,
        scopes: &mut [Vec<BindingEntry>],
        connections: &mut [Vec<ConnKey>],
    ) {
        let mut refs = Vec::new();
        collect_connect_endpoint_refs(from, &mut refs);
        if let Some(idx) = &from.index {
            self.visit_expr(idx);
        }
        for target in targets {
            collect_connect_endpoint_refs(target, &mut refs);
            if let Some(idx) = &target.index {
                self.visit_expr(idx);
            }
        }
        mark_used(scopes, &refs);

        let from_key = endpoint_key(from);
        let mut is_dup_flags = Vec::with_capacity(targets.len());
        let mut kept_targets = Vec::new();
        for target in targets {
            let key = (from_key.clone(), endpoint_key(target));
            let is_dup = connections
                .iter()
                .any(|frame| frame.iter().any(|existing| existing == &key));
            is_dup_flags.push(is_dup);
            if !is_dup {
                kept_targets.push(fmt_endpoint(target));
                if let Some(cur) = connections.last_mut() {
                    cur.push(key);
                }
            }
        }
        let multi_replacement = if targets.len() > 1 {
            match kept_targets.as_slice() {
                [] => String::new(),
                [only] => format!("connect {} -> {only}", fmt_endpoint(from)),
                many => format!("connect {} -> [{}]", fmt_endpoint(from), many.join(", ")),
            }
        } else {
            String::new()
        };
        let mut emitted_fix = false;
        for (target, is_dup) in targets.iter().zip(is_dup_flags) {
            if !is_dup {
                continue;
            }
            let fix = if !emitted_fix {
                emitted_fix = true;
                Some(Fix::new(
                    self.diag_span(span),
                    multi_replacement.clone(),
                    "remove the duplicate connection",
                ))
            } else {
                None
            };
            let label = format!(
                "duplicate connection `{} -> {}`",
                fmt_endpoint(from),
                fmt_endpoint(target)
            );
            self.emit(LintRuleId::DuplicateConnection, span, label, fix);
        }
    }

    pub(crate) fn visit_test_decl(&mut self, test: &TestDecl) {
        self.check_params(&test.params);
        let mut scopes: Vec<Vec<BindingEntry>> = vec![Vec::new()];
        let mut connections: Vec<ConnKey> = Vec::new();
        let mut solves: Vec<SolveEntry> = Vec::new();
        let mut constraint_refs: Vec<String> = Vec::new();

        self.walk_stmts(
            &test.body,
            &mut scopes,
            &mut connections,
            &mut solves,
            &mut constraint_refs,
        );

        self.finish_solves(solves, &constraint_refs);
        if let Some(top) = scopes.pop() {
            self.finish_unused_bindings(top);
        }
    }

    pub(crate) fn walk_stmts(
        &mut self,
        stmts: &[Stmt],
        scopes: &mut [Vec<BindingEntry>],
        connections: &mut Vec<ConnKey>,
        solves: &mut Vec<SolveEntry>,
        constraint_refs: &mut Vec<String>,
    ) {
        if let Some(cur) = scopes.last_mut() {
            for stmt in stmts {
                if let Stmt::Let {
                    name,
                    pattern,
                    span,
                    ..
                } = stmt
                {
                    if let Some(pat) = pattern {
                        let mut binds = Vec::new();
                        collect_pattern_binds(pat, &mut binds);
                        for b in binds {
                            cur.push(BindingEntry {
                                name: b.to_owned(),
                                span: *span,
                                used: false,
                            });
                        }
                    } else if !name.is_empty() {
                        cur.push(BindingEntry {
                            name: name.clone(),
                            span: *span,
                            used: false,
                        });
                    }
                }
            }
        }

        for stmt in stmts {
            match stmt {
                Stmt::Let {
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
                Stmt::Eq {
                    lhs, rhs, within, ..
                } => {
                    self.visit_constraint_expr(lhs, scopes, constraint_refs);
                    self.visit_constraint_expr(rhs, scopes, constraint_refs);
                    if let Some(w) = within {
                        self.visit_constraint_expr(w, scopes, constraint_refs);
                    }
                }
                Stmt::Rel { expr, .. } => {
                    self.visit_constraint_expr(expr, scopes, constraint_refs);
                }
                Stmt::Connect {
                    from,
                    targets,
                    span,
                } => {
                    let mut frames = vec![std::mem::take(connections)];
                    self.check_connect(from, targets, *span, scopes, &mut frames);
                    if let Some(updated) = frames.pop() {
                        *connections = updated;
                    }
                }
                Stmt::Invariant {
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
                Stmt::Solve {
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
                Stmt::Expr { expr, .. } => {
                    self.visit_expr_mark(expr, scopes);
                }
            }
        }
    }
}
