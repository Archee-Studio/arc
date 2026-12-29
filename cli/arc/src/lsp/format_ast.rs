use arc_compiler::syntax::{
    ConnectEndpoint, NeedsClause, Origin, OriginKind, OriginTarget, Param, Path, PropParam,
    TypeExpr, format_expr,
};

pub(crate) fn fmt_path(path: &Path) -> String {
    path.segments.join(".")
}

pub(crate) fn fmt_connect_endpoint(ep: &ConnectEndpoint) -> String {
    let mut out = fmt_path(&ep.path);
    if let Some(ref anchor) = ep.anchor {
        out.push('#');
        out.push_str(anchor);
    }
    if let Some(ref index) = ep.index {
        out.push('[');
        out.push_str(&format_expr(index));
        out.push(']');
    }
    out
}

pub(crate) fn fmt_type(ty: &TypeExpr) -> String {
    let mut out = String::new();
    write_type(&mut out, ty);
    out
}

fn write_type(out: &mut String, ty: &TypeExpr) {
    match ty {
        TypeExpr::Path { path, args, .. } => {
            out.push_str(&fmt_path(path));
            if !args.is_empty() {
                out.push('<');
                for (i, arg) in args.iter().enumerate() {
                    if i > 0 {
                        out.push_str(", ");
                    }
                    write_type(out, arg);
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
                write_type(out, p);
            }
            out.push(')');
            if let Some(r) = ret {
                out.push_str(" -> ");
                write_type(out, r);
            }
        }
        TypeExpr::Fn { params, ret, .. } => {
            out.push_str("fn(");
            for (i, p) in params.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                write_type(out, p);
            }
            out.push(')');
            if let Some(r) = ret {
                out.push_str(" -> ");
                write_type(out, r);
            }
        }
        TypeExpr::Tuple { items, .. } => {
            out.push('(');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                write_type(out, item);
            }
            out.push(')');
        }
        TypeExpr::Unit { .. } => out.push_str("()"),
        TypeExpr::Error { .. } => out.push_str("<error>"),
    }
}

pub(crate) fn fmt_origin_kind(kind: OriginKind) -> &'static str {
    match kind {
        OriginKind::Given => "given",
        OriginKind::Measured => "measured",
        OriginKind::Assumed => "assumed",
        OriginKind::Per => "per",
    }
}

pub(crate) fn fmt_origin_target(target: &OriginTarget) -> String {
    match target {
        OriginTarget::Text(s) => format!("\"{s}\""),
        OriginTarget::MultiText(items) => {
            let joined = items
                .iter()
                .map(|s| format!("\"{s}\""))
                .collect::<Vec<_>>()
                .join(", ");
            format!("[{joined}]")
        }
        OriginTarget::Expr(e) => format_expr(e),
    }
}

pub(crate) fn fmt_origin(origin: &Origin) -> String {
    let mut out = format!(
        "{} {}",
        fmt_origin_kind(origin.kind),
        fmt_origin_target(&origin.target)
    );
    if let Some(ref digest) = origin.digest {
        out.push_str(" @ ");
        out.push_str(&format_expr(digest));
    }
    if !origin.meta.is_empty() {
        let fields = origin
            .meta
            .iter()
            .map(|f| format!("{}: {}", f.key, format_expr(&f.value)))
            .collect::<Vec<_>>()
            .join(", ");
        out.push_str(" (");
        out.push_str(&fields);
        out.push(')');
    }
    out
}

pub(crate) fn fmt_param(param: &Param) -> String {
    let mut out = format!("{}: {}", param.name, fmt_type(&param.ty));
    if let Some(ref def) = param.default {
        out.push_str(" = ");
        out.push_str(&format_expr(def));
    }
    if let Some(ref origin) = param.origin {
        out.push(' ');
        out.push_str(&fmt_origin(origin));
    }
    out
}

pub(crate) fn fmt_prop_param(param: &PropParam) -> String {
    let mut out = format!("{}: {}", param.name, fmt_type(&param.ty));
    if let Some(ref dom) = param.domain {
        out.push_str(" in ");
        out.push_str(&format_expr(dom));
    }
    out
}

pub(crate) fn fmt_needs(needs: &Option<NeedsClause>) -> Vec<String> {
    match needs {
        Some(clause) => clause.items.iter().map(fmt_path).collect(),
        None => Vec::new(),
    }
}

pub(crate) fn fmt_params_inline(params: &[Param]) -> String {
    params.iter().map(fmt_param).collect::<Vec<_>>().join(", ")
}
