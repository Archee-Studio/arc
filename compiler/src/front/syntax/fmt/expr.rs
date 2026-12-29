use crate::front::syntax::ast::{
    BinaryOp, Expr, JoinKind, QuantifierKind, TypeExpr, UnaryOp, UnitExp, UnitExpr, UnitOp,
};
use crate::front::syntax::fmt::{write_origin, write_path};
use crate::front::syntax::fmt::part::fmt_stmt;
use crate::front::syntax::fmt::pattern::fmt_pattern;

pub(crate) fn write_escaped_str(out: &mut String, s: &str) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out.push('"');
}

fn write_indent(out: &mut String, indent: usize) {
    for _ in 0..indent {
        out.push_str("    ");
    }
}

fn fmt_signed_bound(out: &mut String, bound: &Expr, indent: usize) {
    if !matches!(bound, Expr::Unary { op: UnaryOp::Neg, .. }) {
        out.push('+');
    }
    fmt_expr(out, bound, indent);
}

pub(crate) fn fmt_type(out: &mut String, ty: &TypeExpr) {
    match ty {
        TypeExpr::Path { path, args, .. } => {
            write_path(out, path);
            if !args.is_empty() {
                out.push('<');
                for (i, a) in args.iter().enumerate() {
                    if i > 0 {
                        out.push_str(", ");
                    }
                    fmt_type(out, a);
                }
                out.push('>');
            }
        }
        TypeExpr::Part {
            params,
            param_names,
            ret,
            ..
        } => {
            out.push_str("part(");
            for (i, p) in params.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                if let Some(Some(name)) = param_names.get(i) {
                    out.push_str(name);
                    out.push_str(": ");
                }
                fmt_type(out, p);
            }
            out.push(')');
            if let Some(r) = ret {
                out.push_str(" -> ");
                fmt_type(out, r);
            }
        }
        TypeExpr::Fn { params, ret, .. } => {
            out.push_str("fn(");
            for (i, p) in params.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                fmt_type(out, p);
            }
            out.push(')');
            if let Some(r) = ret {
                out.push_str(" -> ");
                fmt_type(out, r);
            }
        }
        TypeExpr::Tuple { items, .. } => {
            out.push('(');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                fmt_type(out, item);
            }
            if items.len() == 1 {
                out.push(',');
            }
            out.push(')');
        }
        TypeExpr::Unit { .. } => out.push_str("()"),
        TypeExpr::Error { .. } => out.push_str("<error>"),
    }
}

pub(crate) fn fmt_unit(out: &mut String, unit: &UnitExpr) {
    for f in &unit.factors {
        match f.op {
            None => {}
            Some(UnitOp::Mul) => out.push_str(" * "),
            Some(UnitOp::Div) => out.push('/'),
        }
        out.push_str(&f.symbol);
        if let Some(ref exp) = f.exp {
            out.push('^');
            match exp {
                UnitExp::Int(n) => out.push_str(&n.to_string()),
                UnitExp::Frac(n, d) => {
                    out.push('(');
                    out.push_str(&n.to_string());
                    out.push('/');
                    out.push_str(&d.to_string());
                    out.push(')');
                }
            }
        }
    }
}

pub(crate) fn fmt_expr(out: &mut String, expr: &Expr, indent: usize) {
    match expr {
        Expr::Int { raw, .. } | Expr::Float { raw, .. } => out.push_str(raw),
        Expr::Quantity { raw, unit, .. } => {
            out.push_str(raw);
            out.push(' ');
            fmt_unit(out, unit);
        }
        Expr::Fit { value, fit, .. } => {
            fmt_expr(out, value, indent);
            out.push_str(" @ ");
            out.push_str(&fit.hole);
            if !fit.shaft.is_empty() {
                out.push('/');
                out.push_str(&fit.shaft);
            }
        }
        Expr::Tolerance { value, tol, .. } => {
            fmt_expr(out, value, indent);
            out.push_str(" +- ");
            fmt_expr(out, &tol.delta, indent);
            if tol.is_percent {
                out.push('%');
            }
        }
        Expr::AsymTolerance {
            base, upper, lower, ..
        } => {
            fmt_expr(out, base, indent);
            out.push_str(" (");
            fmt_signed_bound(out, upper, indent);
            out.push_str(" / ");
            fmt_signed_bound(out, lower, indent);
            out.push(')');
        }
        Expr::Cast {
            expr: inner,
            target_unit,
            ..
        } => {
            fmt_expr(out, inner, indent);
            out.push_str(" as ");
            fmt_unit(out, target_unit);
        }
        Expr::Anchor { target, anchor, .. } => {
            fmt_expr(out, target, indent);
            out.push('#');
            out.push_str(anchor);
        }
        Expr::Range {
            start,
            end,
            inclusive,
            ..
        } => {
            fmt_expr(out, start, indent);
            if *inclusive {
                out.push_str("..=");
            } else {
                out.push_str("..");
            }
            fmt_expr(out, end, indent);
        }
        Expr::Bool { value, .. } => out.push_str(if *value { "true" } else { "false" }),
        Expr::Str { value, .. } => write_escaped_str(out, value),
        Expr::RawStr { value, .. } => {
            out.push_str("r\"");
            out.push_str(value);
            out.push('"');
        }
        Expr::Ident { name, .. } => out.push_str(name),
        Expr::SelfRef { .. } => out.push_str("self"),
        Expr::DotVariant { name, .. } => {
            out.push('.');
            out.push_str(name);
        }
        Expr::Unary {
            op, expr: inner, ..
        } => {
            match op {
                UnaryOp::Neg => out.push('-'),
                UnaryOp::Not => out.push('!'),
            }
            fmt_expr(out, inner, indent);
        }
        Expr::Binary { op, lhs, rhs, .. } => {
            fmt_expr(out, lhs, indent);
            out.push(' ');
            out.push_str(binary_op_str(*op));
            out.push(' ');
            fmt_expr(out, rhs, indent);
        }
        Expr::Pipe { lhs, rhs, .. } => {
            fmt_expr(out, lhs, indent);
            out.push_str(" |> ");
            fmt_expr(out, rhs, indent);
        }
        Expr::Field { target, name, .. } => {
            fmt_expr(out, target, indent);
            out.push('.');
            out.push_str(name);
        }
        Expr::Index { target, index, .. } => {
            fmt_expr(out, target, indent);
            out.push('[');
            fmt_expr(out, index, indent);
            out.push(']');
        }
        Expr::Call {
            callee,
            args,
            arg_names,
            ..
        } => {
            fmt_expr(out, callee, indent);
            out.push('(');
            for (i, a) in args.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                if let Some(Some(name)) = arg_names.get(i) {
                    out.push_str(name);
                    out.push_str(": ");
                }
                fmt_expr(out, a, indent);
            }
            out.push(')');
        }
        Expr::StructLit {
            target,
            fields,
            spread,
            ..
        } => {
            write_path(out, target);
            if fields.is_empty() && spread.is_none() {
                out.push_str(" {}");
                return;
            }
            out.push_str(" { ");
            for (i, f) in fields.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                out.push_str(&f.name);
                if let Some(ref v) = f.value {
                    out.push_str(": ");
                    fmt_expr(out, v, indent);
                }
            }
            if let Some(sp) = spread {
                if !fields.is_empty() {
                    out.push_str(", ");
                }
                out.push_str("..");
                fmt_expr(out, sp, indent);
            }
            out.push_str(" }");
        }
        Expr::List { items, .. } => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                fmt_expr(out, item, indent);
            }
            out.push(']');
        }
        Expr::Tuple { items, .. } => {
            out.push('(');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                fmt_expr(out, item, indent);
            }
            if items.len() == 1 {
                out.push(',');
            }
            out.push(')');
        }
        Expr::Block { stmts, tail, .. } => {
            if stmts.is_empty()
                && let Some(t) = tail
            {
                out.push_str("{ ");
                fmt_expr(out, t, indent);
                out.push_str(" }");
                return;
            }
            out.push_str("{\n");
            for (idx, s) in stmts.iter().enumerate() {
                write_indent(out, indent + 1);
                fmt_stmt(out, s, indent + 1);
                let is_last_expr_without_tail = tail.is_none()
                    && idx + 1 == stmts.len()
                    && matches!(s, crate::front::syntax::ast::Stmt::Expr { .. });
                if is_last_expr_without_tail {
                    out.push(';');
                }
                out.push('\n');
            }
            if let Some(t) = tail {
                write_indent(out, indent + 1);
                fmt_expr(out, t, indent + 1);
                out.push('\n');
            }
            write_indent(out, indent);
            out.push('}');
        }
        Expr::Provide { layers, body, .. } => {
            out.push_str("provide { ");
            for (i, l) in layers.iter().enumerate() {
                if i > 0 {
                    out.push_str(" + ");
                }
                write_path(out, l);
            }
            out.push_str(" } ");
            fmt_expr(out, body, indent);
        }
        Expr::If {
            cond,
            then_branch,
            else_branch,
            ..
        } => {
            out.push_str("if ");
            fmt_expr(out, cond, indent);
            out.push(' ');
            fmt_expr(out, then_branch, indent);
            if let Some(el) = else_branch {
                out.push_str(" else ");
                fmt_expr(out, el, indent);
            }
        }
        Expr::Match {
            scrutinee, arms, ..
        } => {
            out.push_str("match ");
            fmt_expr(out, scrutinee, indent);
            out.push_str(" {\n");
            for arm in arms {
                write_indent(out, indent + 1);
                fmt_pattern(out, &arm.pattern);
                if let Some(ref g) = arm.guard {
                    out.push_str(" if ");
                    fmt_expr(out, g, indent + 1);
                }
                out.push_str(" => ");
                fmt_expr(out, &arm.body, indent + 1);
                out.push('\n');
            }
            write_indent(out, indent);
            out.push('}');
        }
        Expr::For {
            var,
            pattern,
            iter,
            filter,
            body,
            ..
        } => {
            out.push_str("for ");
            if let Some(pat) = pattern {
                fmt_pattern(out, pat);
            } else {
                out.push_str(var);
            }
            out.push_str(" in ");
            fmt_expr(out, iter, indent);
            if let Some(flt) = filter {
                out.push_str(" where ");
                fmt_expr(out, flt, indent);
            }
            out.push(' ');
            fmt_expr(out, body, indent);
        }
        Expr::Quantifier {
            kind,
            var,
            iter,
            filter,
            body,
            ..
        } => {
            match kind {
                QuantifierKind::Forall => out.push_str("forall "),
                QuantifierKind::Exists => out.push_str("exists "),
            }
            out.push_str(var);
            out.push_str(" in ");
            fmt_expr(out, iter, indent);
            if let Some(flt) = filter {
                out.push_str(" where ");
                fmt_expr(out, flt, indent);
            }
            out.push(' ');
            fmt_expr(out, body, indent);
        }
        Expr::Lambda { params, body, .. } => {
            out.push('|');
            for (i, p) in params.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                out.push_str(&p.name);
                if let Some(ref t) = p.ty {
                    out.push_str(": ");
                    fmt_type(out, t);
                }
            }
            out.push_str("| ");
            fmt_expr(out, body, indent);
        }
        Expr::Origin { expr, origin, .. } => {
            fmt_expr(out, expr, indent);
            out.push(' ');
            write_origin(out, origin, indent);
        }
        Expr::Placed {
            value,
            kind,
            hosts,
            options,
            ..
        } => {
            fmt_expr(out, value, indent);
            match kind {
                JoinKind::Chain => {}
                JoinKind::On => out.push_str(" on "),
                JoinKind::In => out.push_str(" in "),
            }
            for (i, h) in hosts.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                fmt_expr(out, h, indent);
            }
            if !options.is_empty() {
                out.push_str(" { ");
                for (i, opt) in options.iter().enumerate() {
                    if i > 0 {
                        out.push_str(", ");
                    }
                    out.push_str(&opt.name);
                    out.push_str(" = ");
                    fmt_expr(out, &opt.value, indent);
                }
                out.push_str(" }");
            }
        }
        Expr::FactoredUnit { expr, unit, .. } => {
            fmt_expr(out, expr, indent);
            out.push(' ');
            fmt_unit(out, unit);
        }
        Expr::Paren { inner, .. } => {
            out.push('(');
            fmt_expr(out, inner, indent);
            out.push(')');
        }
        Expr::Error { .. } => out.push_str("<error>"),
    }
}

fn binary_op_str(op: BinaryOp) -> &'static str {
    match op {
        BinaryOp::Or => "||",
        BinaryOp::And => "&&",
        BinaryOp::Eq => "==",
        BinaryOp::Ne => "!=",
        BinaryOp::Lt => "<",
        BinaryOp::Le => "<=",
        BinaryOp::Gt => ">",
        BinaryOp::Ge => ">=",
        BinaryOp::In => "in",
        BinaryOp::Add => "+",
        BinaryOp::Sub => "-",
        BinaryOp::Mul => "*",
        BinaryOp::Div => "/",
        BinaryOp::Pow => "^",
    }
}
