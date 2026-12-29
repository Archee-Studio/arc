use arc_compiler::syntax::{Expr, Origin, OriginTarget, Stmt};

use crate::lsp::symbols::ProvenanceInfo;

pub(crate) fn collect_origin_expr_provenance(origin: &Origin, out: &mut Vec<ProvenanceInfo>) {
    if let OriginTarget::Expr(expr) = &origin.target {
        collect_expr_provenance(expr, out);
    }
    if let Some(ref digest) = origin.digest {
        collect_expr_provenance(digest, out);
    }
    for field in &origin.meta {
        collect_expr_provenance(&field.value, out);
    }
}

pub(crate) fn collect_expr_provenance(expr: &Expr, out: &mut Vec<ProvenanceInfo>) {
    match expr {
        Expr::Origin { expr, origin, .. } => {
            out.push(ProvenanceInfo::from_origin(origin, None));
            collect_origin_expr_provenance(origin, out);
            collect_expr_provenance(expr, out);
        }
        Expr::Fit { value, .. }
        | Expr::Cast { expr: value, .. }
        | Expr::FactoredUnit { expr: value, .. }
        | Expr::Anchor { target: value, .. }
        | Expr::Unary { expr: value, .. }
        | Expr::Paren { inner: value, .. }
        | Expr::Field { target: value, .. }
        | Expr::Provide { body: value, .. }
        | Expr::Lambda { body: value, .. } => {
            collect_expr_provenance(value, out);
        }
        Expr::Tolerance { value, tol, .. } => {
            collect_expr_provenance(value, out);
            collect_expr_provenance(&tol.delta, out);
        }
        Expr::AsymTolerance {
            base, upper, lower, ..
        } => {
            collect_expr_provenance(base, out);
            collect_expr_provenance(upper, out);
            collect_expr_provenance(lower, out);
        }
        Expr::Range {
            start: lhs,
            end: rhs,
            ..
        }
        | Expr::Binary { lhs, rhs, .. }
        | Expr::Pipe { lhs, rhs, .. }
        | Expr::Index {
            target: lhs,
            index: rhs,
            ..
        } => {
            collect_expr_provenance(lhs, out);
            collect_expr_provenance(rhs, out);
        }
        Expr::Call { callee, args, .. } => {
            collect_expr_provenance(callee, out);
            for arg in args {
                collect_expr_provenance(arg, out);
            }
        }
        Expr::StructLit { fields, spread, .. } => {
            for field in fields {
                if let Some(value) = &field.value {
                    collect_expr_provenance(value, out);
                }
            }
            if let Some(spread_expr) = spread {
                collect_expr_provenance(spread_expr, out);
            }
        }
        Expr::List { items, .. } | Expr::Tuple { items, .. } => {
            for item in items {
                collect_expr_provenance(item, out);
            }
        }
        Expr::Block { stmts, tail, .. } => {
            for stmt in stmts {
                collect_stmt_provenance(stmt, out);
            }
            if let Some(tail_expr) = tail {
                collect_expr_provenance(tail_expr, out);
            }
        }
        Expr::If {
            cond,
            then_branch,
            else_branch,
            ..
        } => {
            collect_expr_provenance(cond, out);
            collect_expr_provenance(then_branch, out);
            if let Some(else_expr) = else_branch {
                collect_expr_provenance(else_expr, out);
            }
        }
        Expr::Match {
            scrutinee, arms, ..
        } => {
            collect_expr_provenance(scrutinee, out);
            for arm in arms {
                if let Some(ref guard) = arm.guard {
                    collect_expr_provenance(guard, out);
                }
                collect_expr_provenance(&arm.body, out);
            }
        }
        Expr::For {
            iter, filter, body, ..
        }
        | Expr::Quantifier {
            iter, filter, body, ..
        } => {
            collect_expr_provenance(iter, out);
            if let Some(filter_expr) = filter {
                collect_expr_provenance(filter_expr, out);
            }
            collect_expr_provenance(body, out);
        }
        Expr::Placed {
            value,
            hosts,
            options,
            ..
        } => {
            collect_expr_provenance(value, out);
            for h in hosts {
                collect_expr_provenance(h, out);
            }
            for opt in options {
                collect_expr_provenance(&opt.value, out);
            }
        }
        Expr::Int { .. }
        | Expr::Float { .. }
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

pub(crate) fn collect_stmt_provenance(stmt: &Stmt, out: &mut Vec<ProvenanceInfo>) {
    match stmt {
        Stmt::Let {
            name,
            value,
            origin,
            ..
        } => {
            if let Some(orig) = origin {
                out.push(ProvenanceInfo::from_origin(orig, Some(name.clone())));
                collect_origin_expr_provenance(orig, out);
            }
            collect_expr_provenance(value, out);
        }
        Stmt::Invariant {
            expr,
            origin,
            message,
            ..
        } => {
            if let Some(orig) = origin {
                out.push(ProvenanceInfo::from_origin(orig, message.clone()));
                collect_origin_expr_provenance(orig, out);
            }
            collect_expr_provenance(expr, out);
        }
        Stmt::Eq {
            lhs, rhs, within, ..
        } => {
            collect_expr_provenance(lhs, out);
            collect_expr_provenance(rhs, out);
            if let Some(w) = within {
                collect_expr_provenance(w, out);
            }
        }
        Stmt::Rel { expr, .. } | Stmt::Expr { expr, .. } => {
            collect_expr_provenance(expr, out);
        }
        Stmt::Solve { domain, guess, .. } => {
            if let Some(dom) = domain {
                collect_expr_provenance(dom, out);
            }
            if let Some(g) = guess {
                collect_expr_provenance(g, out);
            }
        }
        Stmt::Connect { from, targets, .. } => {
            if let Some(ref idx) = from.index {
                collect_expr_provenance(idx, out);
            }
            for t in targets {
                if let Some(ref idx) = t.index {
                    collect_expr_provenance(idx, out);
                }
            }
        }
    }
}
