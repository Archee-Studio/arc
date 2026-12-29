use crate::front::syntax::{BinaryOp, Expr};
use arc_sys::io::Fix;

use crate::front::lint::expr_refs::collect_expr_refs;
use crate::front::lint::rule::LintRuleId;
use crate::front::lint::walk::{BindingEntry, LintCtx, SolveEntry, mark_used};
use crate::front::lint::walk_stmt::ConnKey;

const MAGIC_TOL: f64 = 1e-10;

const fn gcd(mut a: u32, mut b: u32) -> u32 {
    while b != 0 {
        let r = a % b;
        a = b;
        b = r;
    }
    a
}

fn magic_float_suggestion(raw: &str) -> Option<String> {
    let clean: String = raw.chars().filter(|c| *c != '_').collect();
    if clean.contains('e') || clean.contains('E') {
        return None;
    }
    let (int_part, frac_part) = clean.split_once('.')?;
    let frac_trimmed = frac_part.trim_end_matches('0');
    if frac_trimmed.len() < 10 {
        return None;
    }
    let val = clean.parse::<f64>().ok()?;
    if !val.is_finite() || val <= 0.0 {
        return None;
    }
    if (val - std::f64::consts::PI).abs() <= MAGIC_TOL {
        return Some("pi".to_owned());
    }
    let whole = if int_part.is_empty() {
        0_u64
    } else {
        int_part.parse::<u64>().ok()?
    };
    if whole > 1_000_000 {
        return None;
    }
    let frac = val.fract();
    for denom in [3_u32, 6, 7, 9] {
        let denom_f = f64::from(denom);
        for rem in 1_u32..denom {
            if gcd(rem, denom) != 1 {
                continue;
            }
            let expected = f64::from(rem) / denom_f;
            if (frac - expected).abs() <= MAGIC_TOL {
                let numer = whole
                    .saturating_mul(u64::from(denom))
                    .saturating_add(u64::from(rem));
                return Some(format!("{numer} / {denom}"));
            }
        }
    }
    None
}

impl<'a> LintCtx<'a> {
    pub(crate) fn visit_expr(&mut self, expr: &Expr) {
        self.visit_expr_ctx(expr, false);
    }

    fn visit_expr_ctx(&mut self, expr: &Expr, needs_parens: bool) {
        match expr {
            Expr::Fit { value, .. } => self.visit_expr(value),
            Expr::Tolerance { value, tol, .. } => {
                self.visit_expr(value);
                self.visit_expr(&tol.delta);
            }
            Expr::AsymTolerance {
                base, upper, lower, ..
            } => {
                self.visit_expr(base);
                self.visit_expr(upper);
                self.visit_expr(lower);
            }
            Expr::Cast { expr: inner, .. }
            | Expr::FactoredUnit { expr: inner, .. }
            | Expr::Anchor { target: inner, .. }
            | Expr::Unary { expr: inner, .. }
            | Expr::Paren { inner, .. }
            | Expr::Field { target: inner, .. }
            | Expr::Provide { body: inner, .. }
            | Expr::Lambda { body: inner, .. } => self.visit_expr(inner),
            Expr::Range { start, end, .. } => {
                self.visit_expr(start);
                self.visit_expr(end);
            }
            Expr::Binary { op, lhs, rhs, .. } => {
                let lhs_parens = matches!(op, BinaryOp::Pow);
                let rhs_parens = matches!(op, BinaryOp::Mul | BinaryOp::Div | BinaryOp::Pow);
                self.visit_expr_ctx(lhs, lhs_parens);
                self.visit_expr_ctx(rhs, rhs_parens);
            }
            Expr::Pipe { lhs, rhs, .. } => {
                self.visit_expr(lhs);
                self.visit_expr(rhs);
            }
            Expr::Index { target, index, .. } => {
                self.visit_expr(target);
                self.visit_expr(index);
            }
            Expr::Call { callee, args, .. } => {
                self.visit_expr(callee);
                for arg in args {
                    self.visit_expr(arg);
                }
            }
            Expr::StructLit { fields, spread, .. } => {
                for field in fields {
                    if let Some(value) = &field.value {
                        self.visit_expr(value);
                    }
                }
                if let Some(s) = spread {
                    self.visit_expr(s);
                }
            }
            Expr::List { items, .. } | Expr::Tuple { items, .. } => {
                for item in items {
                    self.visit_expr(item);
                }
            }
            Expr::Block { stmts, tail, .. } => {
                let mut scopes: Vec<Vec<BindingEntry>> = vec![Vec::new()];
                let mut connections: Vec<ConnKey> = Vec::new();
                let mut solves: Vec<SolveEntry> = Vec::new();
                let mut constraint_refs: Vec<String> = Vec::new();
                self.walk_stmts(
                    stmts,
                    &mut scopes,
                    &mut connections,
                    &mut solves,
                    &mut constraint_refs,
                );
                if let Some(t) = tail {
                    self.visit_expr(t);
                    let mut refs = Vec::new();
                    collect_expr_refs(t, &mut refs);
                    mark_used(&mut scopes, &refs);
                }
                self.finish_solves(solves, &constraint_refs);
                if let Some(top) = scopes.pop() {
                    self.finish_unused_bindings(top);
                }
            }
            Expr::If {
                cond,
                then_branch,
                else_branch,
                ..
            } => {
                self.visit_expr(cond);
                self.visit_expr(then_branch);
                if let Some(e) = else_branch {
                    self.visit_expr(e);
                }
            }
            Expr::Match {
                scrutinee, arms, ..
            } => {
                self.visit_expr(scrutinee);
                for arm in arms {
                    if let Some(guard) = &arm.guard {
                        self.visit_expr(guard);
                    }
                    self.visit_expr(&arm.body);
                }
            }
            Expr::For {
                iter, filter, body, ..
            }
            | Expr::Quantifier {
                iter, filter, body, ..
            } => {
                self.visit_expr(iter);
                if let Some(f) = filter {
                    self.visit_expr(f);
                }
                self.visit_expr(body);
            }
            Expr::Origin { expr, origin, .. } => {
                self.visit_expr(expr);
                self.check_origin(origin);
            }
            Expr::Placed {
                value,
                hosts,
                options,
                ..
            } => {
                self.visit_expr(value);
                for h in hosts {
                    self.visit_expr(h);
                }
                for opt in options {
                    self.visit_expr(&opt.value);
                }
            }
            Expr::Float { raw, span } => {
                if let Some(base_suggestion) = magic_float_suggestion(raw) {
                    let suggestion = if needs_parens && base_suggestion.contains('/') {
                        format!("({base_suggestion})")
                    } else {
                        base_suggestion
                    };
                    let fix = Fix::new(
                        self.diag_span(*span),
                        suggestion.clone(),
                        format!("replace magic float approximation `{raw}` with `{suggestion}`"),
                    );
                    self.emit(
                        LintRuleId::MagicFloatApprox,
                        *span,
                        format!(
                            "float literal `{raw}` approximates `{suggestion}`; prefer the exact expression"
                        ),
                        Some(fix),
                    );
                }
            }
            Expr::Int { .. }
            | Expr::Quantity { .. }
            | Expr::Bool { .. }
            | Expr::Str { .. }
            | Expr::RawStr { .. }
            | Expr::Ident { .. }
            | Expr::SelfRef { .. }
            | Expr::DotVariant { .. }
            | Expr::Error { .. } => {}
        }
    }
}
