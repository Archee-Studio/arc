use crate::syntax::{Expr, Span, Stmt, TestDecl, format_expr};

use crate::lint::expr_refs::{
    collect_expr_refs, collect_origin_refs, collect_pattern_binds,
    collect_type_refs,
};
use crate::lint::rule::LintRuleId;
use crate::lint::walk::{BindingEntry, LintCtx, mark_used};
use arc_sys::io::Fix;

pub(crate) type ConnKey = Vec<String>;

impl<'a> LintCtx<'a> {
    pub(crate) fn check_repeated_join(
        &mut self,
        targets: &[Expr],
        span: Span,
        connections: &mut [Vec<ConnKey>],
    ) {
        let key: ConnKey = targets.iter().map(format_expr).collect();
        if connections.iter().flatten().any(|known| known == &key) {
            let fix = Fix::new(self.diag_span(span), "", "remove the repeated join");
            let say = format!("`join {}` is written twice", key.join(", "));
            self.emit(LintRuleId::DuplicateConnection, span, say, Some(fix));
        } else if let Some(frame) = connections.last_mut() {
            frame.push(key);
        }
    }

    pub(crate) fn visit_test_decl(&mut self, test: &TestDecl) {
        for param in &test.params {
            if let Some(domain) = &param.domain {
                self.visit_expr(domain);
            }
        }
        if let Some(origin) = &test.origin {
            self.check_origin(origin);
        }
        if test.body.is_empty() {
            self.emit(
                LintRuleId::EmptyInvariantBlock,
                test.span,
                format!("test `{}` is empty and checks nothing", test.name),
                None,
            );
        }
        let mut scopes: Vec<Vec<BindingEntry>> = vec![Vec::new()];

        self.walk_stmts(&test.body, &mut scopes);
        if let Some(top) = scopes.pop() {
            self.finish_unused_bindings(top);
        }
    }

    pub(crate) fn walk_stmts(
        &mut self,
        stmts: &[Stmt],
        scopes: &mut [Vec<BindingEntry>],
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
                Stmt::Require {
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
                    self.check_empty_rule(expr, *span);
                    self.visit_expr_mark(expr, scopes);
                }
                Stmt::Expr { expr, .. } => {
                    self.visit_expr_mark(expr, scopes);
                }
            }
        }
    }
}
