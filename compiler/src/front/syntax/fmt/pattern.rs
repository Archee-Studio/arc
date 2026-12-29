use crate::front::syntax::ast::Pattern;
use crate::front::syntax::fmt::write_path;
use crate::front::syntax::fmt::expr::write_escaped_str;

pub(crate) fn fmt_pattern(out: &mut String, pat: &Pattern) {
    match pat {
        Pattern::Wildcard { .. } => out.push('_'),
        Pattern::DotVariant { name, .. } => {
            out.push('.');
            out.push_str(name);
        }
        Pattern::Ident { name, .. } => out.push_str(name),
        Pattern::Bool { value, .. } => out.push_str(if *value { "true" } else { "false" }),
        Pattern::Int { raw, .. } | Pattern::Float { raw, .. } => out.push_str(raw),
        Pattern::Str { value, .. } => write_escaped_str(out, value),
        Pattern::Path { path, .. } => write_path(out, path),
        Pattern::Range {
            start,
            end,
            inclusive,
            ..
        } => {
            if let Some(s) = start {
                fmt_pattern(out, s);
            }
            if *inclusive {
                out.push_str("..=");
            } else {
                out.push_str("..");
            }
            if let Some(e) = end {
                fmt_pattern(out, e);
            }
        }
        Pattern::Tuple { items, .. } => {
            out.push('(');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                fmt_pattern(out, item);
            }
            if items.len() == 1 {
                out.push(',');
            }
            out.push(')');
        }
        Pattern::Record { fields, .. } => {
            out.push_str("{ ");
            for (i, f) in fields.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                out.push_str(&f.name);
                if let Some(ref r) = f.rename {
                    out.push_str(": ");
                    out.push_str(r);
                }
            }
            out.push_str(" }");
        }
        Pattern::Error { .. } => out.push_str("<error>"),
    }
}
