use crate::front::syntax::{ConnectEndpoint, Expr, Origin, OriginTarget, Path, Pattern, Stmt, TypeExpr};

pub(crate) fn is_empty_block(expr: &Expr) -> bool {
    matches!(expr, Expr::Block { stmts, tail: None, .. } if stmts.is_empty())
}

pub(crate) fn collect_path_root<'a>(path: &'a Path, out: &mut Vec<&'a str>) {
    if let Some(first) = path.segments.first() {
        out.push(first.as_str());
    }
}

pub(crate) fn collect_connect_endpoint_refs<'a>(ep: &'a ConnectEndpoint, out: &mut Vec<&'a str>) {
    collect_path_root(&ep.path, out);
    if let Some(idx) = &ep.index {
        collect_expr_refs(idx, out);
    }
}

pub(crate) fn collect_pattern_binds<'a>(pat: &'a Pattern, out: &mut Vec<&'a str>) {
    match pat {
        Pattern::Ident { name, .. } => out.push(name.as_str()),
        Pattern::Tuple { items, .. } => {
            for item in items {
                collect_pattern_binds(item, out);
            }
        }
        Pattern::Record { fields, .. } => {
            for field in fields {
                let bound = field.rename.as_deref().unwrap_or(field.name.as_str());
                out.push(bound);
            }
        }
        Pattern::Range { start, end, .. } => {
            if let Some(s) = start {
                collect_pattern_binds(s, out);
            }
            if let Some(e) = end {
                collect_pattern_binds(e, out);
            }
        }
        Pattern::Wildcard { .. }
        | Pattern::DotVariant { .. }
        | Pattern::Bool { .. }
        | Pattern::Int { .. }
        | Pattern::Float { .. }
        | Pattern::Str { .. }
        | Pattern::Path { .. }
        | Pattern::Error { .. } => {}
    }
}

pub(crate) fn collect_type_refs<'a>(ty: &'a TypeExpr, out: &mut Vec<&'a str>) {
    match ty {
        TypeExpr::Path { path, args, .. } => {
            collect_path_root(path, out);
            for arg in args {
                collect_type_refs(arg, out);
            }
        }
        TypeExpr::Part { params, ret, .. } | TypeExpr::Fn { params, ret, .. } => {
            for param in params {
                collect_type_refs(param, out);
            }
            if let Some(ret_ty) = ret {
                collect_type_refs(ret_ty, out);
            }
        }
        TypeExpr::Tuple { items, .. } => {
            for item in items {
                collect_type_refs(item, out);
            }
        }
        TypeExpr::Unit { .. } | TypeExpr::Error { .. } => {}
    }
}

pub(crate) fn collect_origin_refs<'a>(origin: &'a Origin, out: &mut Vec<&'a str>) {
    if let OriginTarget::Expr(expr) = &origin.target {
        collect_expr_refs(expr, out);
    }
    if let Some(digest) = &origin.digest {
        collect_expr_refs(digest, out);
    }
    for field in &origin.meta {
        collect_expr_refs(&field.value, out);
    }
}

pub(crate) fn collect_stmt_refs<'a>(stmt: &'a Stmt, out: &mut Vec<&'a str>) {
    match stmt {
        Stmt::Let {
            ty, value, origin, ..
        } => {
            if let Some(t) = ty {
                collect_type_refs(t, out);
            }
            collect_expr_refs(value, out);
            if let Some(o) = origin {
                collect_origin_refs(o, out);
            }
        }
        Stmt::Eq {
            lhs, rhs, within, ..
        } => {
            collect_expr_refs(lhs, out);
            collect_expr_refs(rhs, out);
            if let Some(w) = within {
                collect_expr_refs(w, out);
            }
        }
        Stmt::Rel { expr, .. } => collect_expr_refs(expr, out),
        Stmt::Connect { from, targets, .. } => {
            collect_connect_endpoint_refs(from, out);
            for target in targets {
                collect_connect_endpoint_refs(target, out);
            }
        }
        Stmt::Invariant { expr, origin, .. } => {
            collect_expr_refs(expr, out);
            if let Some(o) = origin {
                collect_origin_refs(o, out);
            }
        }
        Stmt::Solve {
            ty, domain, guess, ..
        } => {
            collect_type_refs(ty, out);
            if let Some(d) = domain {
                collect_expr_refs(d, out);
            }
            if let Some(g) = guess {
                collect_expr_refs(g, out);
            }
        }
        Stmt::Expr { expr, .. } => collect_expr_refs(expr, out),
    }
}

pub(crate) fn collect_expr_refs<'a>(expr: &'a Expr, out: &mut Vec<&'a str>) {
    match expr {
        Expr::Ident { name, .. } => out.push(name.as_str()),
        Expr::Fit { value, .. } => collect_expr_refs(value, out),
        Expr::Tolerance { value, tol, .. } => {
            collect_expr_refs(value, out);
            collect_expr_refs(&tol.delta, out);
        }
        Expr::AsymTolerance {
            base, upper, lower, ..
        } => {
            collect_expr_refs(base, out);
            collect_expr_refs(upper, out);
            collect_expr_refs(lower, out);
        }
        Expr::Cast { expr: inner, .. }
        | Expr::FactoredUnit { expr: inner, .. }
        | Expr::Anchor { target: inner, .. }
        | Expr::Unary { expr: inner, .. }
        | Expr::Paren { inner, .. } => collect_expr_refs(inner, out),
        Expr::Range { start, end, .. } => {
            collect_expr_refs(start, out);
            collect_expr_refs(end, out);
        }
        Expr::Binary { lhs, rhs, .. } | Expr::Pipe { lhs, rhs, .. } => {
            collect_expr_refs(lhs, out);
            collect_expr_refs(rhs, out);
        }
        Expr::Field { target, .. } => collect_expr_refs(target, out),
        Expr::Index { target, index, .. } => {
            collect_expr_refs(target, out);
            collect_expr_refs(index, out);
        }
        Expr::Call { callee, args, .. } => {
            collect_expr_refs(callee, out);
            for arg in args {
                collect_expr_refs(arg, out);
            }
        }
        Expr::StructLit {
            target,
            fields,
            spread,
            ..
        } => {
            collect_path_root(target, out);
            for field in fields {
                if let Some(value) = &field.value {
                    collect_expr_refs(value, out);
                } else {
                    out.push(field.name.as_str());
                }
            }
            if let Some(s) = spread {
                collect_expr_refs(s, out);
            }
        }
        Expr::List { items, .. } | Expr::Tuple { items, .. } => {
            for item in items {
                collect_expr_refs(item, out);
            }
        }
        Expr::Block { stmts, tail, .. } => {
            let mut bound = Vec::new();
            for stmt in stmts {
                match stmt {
                    Stmt::Let {
                        name, pattern, ..
                    } => {
                        if let Some(pat) = pattern {
                            collect_pattern_binds(pat, &mut bound);
                        } else if !name.is_empty() {
                            bound.push(name.as_str());
                        }
                    }
                    Stmt::Solve { name, .. } => bound.push(name.as_str()),
                    _ => {}
                }
            }
            let mut inner = Vec::new();
            for stmt in stmts {
                collect_stmt_refs(stmt, &mut inner);
            }
            if let Some(t) = tail {
                collect_expr_refs(t, &mut inner);
            }
            for name in inner {
                if !bound.contains(&name) {
                    out.push(name);
                }
            }
        }
        Expr::Provide { layers, body, .. } => {
            for layer in layers {
                collect_path_root(layer, out);
            }
            collect_expr_refs(body, out);
        }
        Expr::If {
            cond,
            then_branch,
            else_branch,
            ..
        } => {
            collect_expr_refs(cond, out);
            collect_expr_refs(then_branch, out);
            if let Some(e) = else_branch {
                collect_expr_refs(e, out);
            }
        }
        Expr::Match {
            scrutinee, arms, ..
        } => {
            collect_expr_refs(scrutinee, out);
            for arm in arms {
                let mut bound = Vec::new();
                collect_pattern_binds(&arm.pattern, &mut bound);
                let mut inner = Vec::new();
                if let Some(guard) = &arm.guard {
                    collect_expr_refs(guard, &mut inner);
                }
                collect_expr_refs(&arm.body, &mut inner);
                for name in inner {
                    if !bound.contains(&name) {
                        out.push(name);
                    }
                }
            }
        }
        Expr::For {
            var,
            pattern,
            iter,
            filter,
            body,
            ..
        } => {
            collect_expr_refs(iter, out);
            let mut bound = vec![var.as_str()];
            if let Some(pat) = pattern {
                collect_pattern_binds(pat, &mut bound);
            }
            let mut inner = Vec::new();
            if let Some(f) = filter {
                collect_expr_refs(f, &mut inner);
            }
            collect_expr_refs(body, &mut inner);
            for name in inner {
                if !bound.contains(&name) {
                    out.push(name);
                }
            }
        }
        Expr::Quantifier {
            var,
            iter,
            filter,
            body,
            ..
        } => {
            collect_expr_refs(iter, out);
            let mut inner = Vec::new();
            if let Some(f) = filter {
                collect_expr_refs(f, &mut inner);
            }
            collect_expr_refs(body, &mut inner);
            for name in inner {
                if name != var.as_str() {
                    out.push(name);
                }
            }
        }
        Expr::Lambda { params, body, .. } => {
            for param in params {
                if let Some(t) = &param.ty {
                    collect_type_refs(t, out);
                }
            }
            let mut inner = Vec::new();
            collect_expr_refs(body, &mut inner);
            for name in inner {
                if !params.iter().any(|p| p.name.as_str() == name) {
                    out.push(name);
                }
            }
        }
        Expr::Origin { expr, origin, .. } => {
            collect_expr_refs(expr, out);
            collect_origin_refs(origin, out);
        }
        Expr::Placed {
            value,
            hosts,
            options,
            ..
        } => {
            collect_expr_refs(value, out);
            for h in hosts {
                collect_expr_refs(h, out);
            }
            for opt in options {
                collect_expr_refs(&opt.value, out);
            }
        }
        Expr::Int { .. }
        | Expr::Float { .. }
        | Expr::Quantity { .. }
        | Expr::Bool { .. }
        | Expr::Str { .. }
        | Expr::RawStr { .. }
        | Expr::SelfRef { .. }
        | Expr::DotVariant { .. }
        | Expr::Error { .. } => {}
    }
}
