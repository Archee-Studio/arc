use std::collections::BTreeSet;

use arc_compiler::provenance::parse_norm_ref;
use arc_compiler::syntax::{
    Expr, Item, ItemKind, Origin, OriginKind, OriginTarget, PartMember, Path, TypeExpr, UnitExp,
    UnitExpr, UnitOp,
};

pub(crate) fn collect_part_sig_details(
    members: &[PartMember],
    ports: &mut Vec<String>,
    norms: &mut BTreeSet<String>,
) {
    for member in members {
        match member {
            PartMember::Attributed { member: inner, .. } => {
                collect_part_sig_details(std::slice::from_ref(inner), ports, norms);
            }
            PartMember::Port { name, path, .. } => {
                ports.push(format!("port {name}: {}", format_path(path)));
            }
            PartMember::Let { origin, .. }
            | PartMember::Assign { origin, .. }
            | PartMember::Invariant { origin, .. } => {
                if let Some(org) = origin {
                    push_norm_texts(org, norms);
                }
            }
            PartMember::Case { members: inner, .. }
            | PartMember::Sweep { members: inner, .. } => {
                collect_part_sig_details(inner, ports, norms);
            }
            PartMember::If {
                then_members,
                else_members,
                ..
            } => {
                collect_part_sig_details(then_members, ports, norms);
                collect_part_sig_details(else_members, ports, norms);
            }
            PartMember::Solve { .. }
            | PartMember::Eq { .. }
            | PartMember::Rel { .. }
            | PartMember::Minimize { .. }
            | PartMember::Maximize { .. }
            | PartMember::Connect { .. }
            | PartMember::Join { .. }
            | PartMember::Expr { .. } => {}
        }
    }
}

pub(crate) fn push_inline_origin(out: &mut String, origin: &Origin) {
    if origin.kind != OriginKind::Per {
        return;
    }
    let mut refs = BTreeSet::new();
    push_norm_texts(origin, &mut refs);
    for r in refs {
        out.push_str(" per \"");
        out.push_str(&r);
        out.push('"');
    }
}

pub(crate) fn push_norm_texts(origin: &Origin, out: &mut BTreeSet<String>) {
    if origin.kind != OriginKind::Per {
        return;
    }
    match &origin.target {
        OriginTarget::Text(text) => {
            out.insert(canonical_norm_or_raw(text));
        }
        OriginTarget::MultiText(items) => {
            for text in items {
                out.insert(canonical_norm_or_raw(text));
            }
        }
        OriginTarget::Expr(_) => {}
    }
}

fn canonical_norm_or_raw(raw: &str) -> String {
    parse_norm_ref(raw).map_or_else(|_err| raw.to_owned(), |nr| nr.canonical_id())
}

pub(crate) fn collect_item_norm_refs(item: &Item, out: &mut BTreeSet<String>) {
    match &item.kind {
        ItemKind::Part(d) => {
            for p in &d.params {
                if let Some(ref org) = p.origin {
                    push_norm_texts(org, out);
                }
            }
            for c in &d.contracts {
                if let Some(ref org) = c.origin {
                    push_norm_texts(org, out);
                }
            }
            let mut ports = Vec::new();
            collect_part_sig_details(&d.members, &mut ports, out);
        }
        ItemKind::Fn(d) => {
            for p in &d.params {
                if let Some(ref org) = p.origin {
                    push_norm_texts(org, out);
                }
            }
            for c in &d.contracts {
                if let Some(ref org) = c.origin {
                    push_norm_texts(org, out);
                }
            }
        }
        ItemKind::Invariant(d) => {
            if let Some(ref org) = d.origin {
                push_norm_texts(org, out);
            }
        }
        ItemKind::Prop(d) => {
            if let Some(ref org) = d.origin {
                push_norm_texts(org, out);
            }
        }
        ItemKind::Spec(d) => {
            if let Some(ref org) = d.header_origin {
                push_norm_texts(org, out);
            }
            if let Some(ref org) = d.origin {
                push_norm_texts(org, out);
            }
            for inv in &d.invariants {
                if let Some(ref org) = inv.origin {
                    push_norm_texts(org, out);
                }
            }
        }
        ItemKind::Use(_)
        | ItemKind::Package(_)
        | ItemKind::Workspace(_)
        | ItemKind::Unit(_)
        | ItemKind::Port(_)
        | ItemKind::Type(_)
        | ItemKind::Enum(_)
        | ItemKind::Trait(_)
        | ItemKind::Layer(_)
        | ItemKind::Test(_) => {}
    }
}

pub(crate) fn format_path(path: &Path) -> String {
    path.segments.join(".")
}

pub(crate) fn push_type(out: &mut String, ty: &TypeExpr) {
    match ty {
        TypeExpr::Path { path, args, .. } => {
            out.push_str(&format_path(path));
            if !args.is_empty() {
                out.push('<');
                for (idx, arg) in args.iter().enumerate() {
                    if idx > 0 {
                        out.push_str(", ");
                    }
                    push_type(out, arg);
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
            for (idx, param) in params.iter().enumerate() {
                if idx > 0 {
                    out.push_str(", ");
                }
                if let Some(Some(name)) = param_names.get(idx) {
                    out.push_str(name);
                    out.push_str(": ");
                }
                push_type(out, param);
            }
            out.push(')');
            if let Some(r) = ret {
                out.push_str(" -> ");
                push_type(out, r);
            }
        }
        TypeExpr::Fn { params, ret, .. } => {
            out.push_str("fn(");
            for (idx, param) in params.iter().enumerate() {
                if idx > 0 {
                    out.push_str(", ");
                }
                push_type(out, param);
            }
            out.push(')');
            if let Some(r) = ret {
                out.push_str(" -> ");
                push_type(out, r);
            }
        }
        TypeExpr::Tuple { items, .. } => {
            out.push('(');
            for (idx, item) in items.iter().enumerate() {
                if idx > 0 {
                    out.push_str(", ");
                }
                push_type(out, item);
            }
            out.push(')');
        }
        TypeExpr::Unit { .. } => out.push_str("()"),
        TypeExpr::Error { .. } => out.push_str("<error>"),
    }
}

pub(crate) fn format_unit_expr(unit: &UnitExpr) -> String {
    let mut out = String::new();
    for (idx, factor) in unit.factors.iter().enumerate() {
        if idx > 0 {
            match factor.op {
                Some(UnitOp::Div) => out.push('/'),
                Some(UnitOp::Mul) | None => out.push('*'),
            }
        }
        out.push_str(&factor.symbol);
        if let Some(ref exp) = factor.exp {
            match exp {
                UnitExp::Int(n) => {
                    out.push('^');
                    out.push_str(&n.to_string());
                }
                UnitExp::Frac(num, den) => {
                    out.push_str("^(");
                    out.push_str(&num.to_string());
                    out.push('/');
                    out.push_str(&den.to_string());
                    out.push(')');
                }
            }
        }
    }
    out
}

pub(crate) fn extract_unit_hint(expr: &Expr) -> Option<String> {
    match expr {
        Expr::Quantity { unit, .. } => Some(format_unit_expr(unit)),
        Expr::Paren { inner, .. }
        | Expr::Origin { expr: inner, .. }
        | Expr::Unary { expr: inner, .. } => extract_unit_hint(inner),
        _ => None,
    }
}

pub(crate) fn push_compact_expr(out: &mut String, expr: &Expr) {
    match expr {
        Expr::Int { raw, .. } | Expr::Float { raw, .. } => out.push_str(raw),
        Expr::Quantity { raw, unit, .. } => {
            out.push_str(raw);
            out.push(' ');
            out.push_str(&format_unit_expr(unit));
        }
        Expr::Range {
            start,
            end,
            inclusive,
            ..
        } => {
            push_compact_expr(out, start);
            out.push_str(if *inclusive { "..=" } else { ".." });
            push_compact_expr(out, end);
        }
        Expr::Paren { inner, .. } | Expr::Origin { expr: inner, .. } => {
            push_compact_expr(out, inner);
        }
        Expr::Unary { op, expr: inner, .. } => {
            match op {
                arc_compiler::syntax::UnaryOp::Neg => out.push('-'),
                arc_compiler::syntax::UnaryOp::Not => out.push('!'),
            }
            push_compact_expr(out, inner);
        }
        Expr::Ident { name, .. } => out.push_str(name),
        _ => out.push_str("..."),
    }
}
