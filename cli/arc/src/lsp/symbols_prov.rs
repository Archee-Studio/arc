use arc_compiler::syntax::{Expr, JoinKind, Param, PartMember, format_expr};

use crate::lsp::format_ast::{fmt_param, fmt_path, fmt_type};
use crate::lsp::symbols::{ProvenanceInfo, SymbolEntry, SymbolKind};
use crate::lsp::symbols_expr::{collect_expr_provenance, collect_origin_expr_provenance};
use crate::lsp::text::{LineIndex, SymbolSpan};

pub(crate) fn index_params(
    params: &[Param],
    index: &LineIndex,
    children: &mut Vec<SymbolEntry>,
    provenance: &mut Vec<ProvenanceInfo>,
) {
    for param in params {
        let mut entry = SymbolEntry::leaf(
            param.name.clone(),
            SymbolKind::Param,
            false,
            fmt_param(param),
            SymbolSpan::from_syntax(param.span, index),
        );
        if let Some(ref origin) = param.origin {
            let info = ProvenanceInfo::from_origin(origin, Some(param.name.clone()));
            entry.provenance.push(info.clone());
            provenance.push(info);
            collect_origin_expr_provenance(origin, provenance);
        }
        children.push(entry);
    }
}

fn fmt_join_exprs(exprs: &[Expr]) -> String {
    exprs
        .iter()
        .map(format_expr)
        .collect::<Vec<_>>()
        .join(", ")
}

pub(crate) fn collect_part_members(
    members: &[PartMember],
    index: &LineIndex,
    children: &mut Vec<SymbolEntry>,
    ports: &mut Vec<String>,
    provenance: &mut Vec<ProvenanceInfo>,
) {
    for member in members {
        collect_part_member(member, index, children, ports, provenance);
    }
}

fn collect_part_member(
    member: &PartMember,
    index: &LineIndex,
    children: &mut Vec<SymbolEntry>,
    ports: &mut Vec<String>,
    provenance: &mut Vec<ProvenanceInfo>,
) {
    match member {
        PartMember::Attributed {
            attrs,
            member: inner,
            ..
        } => {
            for attr in attrs {
                for arg in &attr.args {
                    collect_expr_provenance(&arg.value, provenance);
                }
            }
            collect_part_member(inner, index, children, ports, provenance);
        }
        PartMember::Port {
            name,
            path,
            args,
            span,
        } => {
            let path_s = fmt_path(path);
            let sig = if args.is_empty() {
                format!("port {name}: {path_s}")
            } else {
                format!("port {name}: {path_s}({})", fmt_join_exprs(args))
            };
            for arg in args {
                collect_expr_provenance(arg, provenance);
            }
            ports.push(format!("{name}: {path_s}"));
            children.push(SymbolEntry::leaf(
                name.clone(),
                SymbolKind::Port,
                false,
                sig,
                SymbolSpan::from_syntax(*span, index),
            ));
        }
        PartMember::Let {
            name,
            pattern,
            ty,
            value,
            origin,
            span,
        } => {
            let label = if !name.is_empty() {
                name.clone()
            } else if pattern.is_some() {
                "<pattern>".to_owned()
            } else {
                String::new()
            };
            let ty_s = ty
                .as_ref()
                .map(|t| format!(": {}", fmt_type(t)))
                .unwrap_or_default();
            let prefix = "let ";
            let mut entry = SymbolEntry::leaf(
                label.clone(),
                SymbolKind::Binding,
                false,
                format!("{prefix}{label}{ty_s} = {}", format_expr(value)),
                SymbolSpan::from_syntax(*span, index),
            );
            if let Some(orig) = origin {
                let info = ProvenanceInfo::from_origin(orig, Some(label));
                entry.provenance.push(info.clone());
                provenance.push(info);
                collect_origin_expr_provenance(orig, &mut entry.provenance);
            }
            collect_expr_provenance(value, &mut entry.provenance);
            provenance.extend(entry.provenance.iter().cloned());
            children.push(entry);
        }
        PartMember::Assign {
            name,
            ty,
            value,
            origin,
            span,
        } => {
            let ty_s = ty
                .as_ref()
                .map(|t| format!(": {}", fmt_type(t)))
                .unwrap_or_default();
            let mut entry = SymbolEntry::leaf(
                name.clone(),
                SymbolKind::Binding,
                false,
                format!("{name}{ty_s} = {}", format_expr(value)),
                SymbolSpan::from_syntax(*span, index),
            );
            if let Some(orig) = origin {
                let info = ProvenanceInfo::from_origin(orig, Some(name.clone()));
                entry.provenance.push(info.clone());
                provenance.push(info);
                collect_origin_expr_provenance(orig, &mut entry.provenance);
            }
            collect_expr_provenance(value, &mut entry.provenance);
            provenance.extend(entry.provenance.iter().cloned());
            children.push(entry);
        }
        PartMember::Unknown {
            name,
            ty,
            domain,
            origin,
            span,
        } => {
            if let Some(d) = domain {
                collect_expr_provenance(d, provenance);
            }
            if let Some(o) = origin {
                provenance.push(ProvenanceInfo::from_origin(o, Some(name.clone())));
            }
            let dom_s = domain
                .as_ref()
                .map(|d| format!(" in {}", format_expr(d)))
                .unwrap_or_default();
            children.push(SymbolEntry::leaf(
                name.clone(),
                SymbolKind::Unknown,
                false,
                format!("{name}: {}{dom_s}", fmt_type(ty)),
                SymbolSpan::from_syntax(*span, index),
            ));
        }
        PartMember::Join {
            targets,
            kind,
            hosts,
            options,
            entries,
            span,
        } => {
            let mut sig = if targets.is_empty() {
                "join".to_owned()
            } else {
                format!("join {}", fmt_join_exprs(targets))
            };
            match kind {
                JoinKind::Chain => {}
                JoinKind::On => {
                    sig.push_str(" on ");
                    sig.push_str(&fmt_join_exprs(hosts));
                }
                JoinKind::In => {
                    sig.push_str(" in ");
                    sig.push_str(&fmt_join_exprs(hosts));
                }
            }
            if !entries.is_empty() {
                let names = entries
                    .iter()
                    .map(|e| format_expr(&e.target))
                    .collect::<Vec<_>>()
                    .join(", ");
                sig.push_str(" { ");
                sig.push_str(&names);
                sig.push_str(" }");
            }
            let mut entry = SymbolEntry::leaf(
                sig.clone(),
                SymbolKind::Binding,
                false,
                sig,
                SymbolSpan::from_syntax(*span, index),
            );
            for t in targets {
                collect_expr_provenance(t, &mut entry.provenance);
            }
            for h in hosts {
                collect_expr_provenance(h, &mut entry.provenance);
            }
            for opt in options {
                collect_expr_provenance(&opt.value, &mut entry.provenance);
            }
            for group_entry in entries {
                collect_expr_provenance(&group_entry.target, &mut entry.provenance);
                for opt in &group_entry.options {
                    collect_expr_provenance(&opt.value, &mut entry.provenance);
                }
            }
            provenance.extend(entry.provenance.iter().cloned());
            children.push(entry);
        }
        PartMember::Require {
            expr,
            origin,
            message,
            span,
        } => {
            let expr_s = format_expr(expr);
            let label = message.clone().unwrap_or_else(|| expr_s.clone());
            let mut entry = SymbolEntry::leaf(
                label,
                SymbolKind::Rule,
                false,
                format!("require {expr_s}"),
                SymbolSpan::from_syntax(*span, index),
            );
            if let Some(orig) = origin {
                let info = ProvenanceInfo::from_origin(orig, message.clone());
                entry.provenance.push(info.clone());
                provenance.push(info);
                collect_origin_expr_provenance(orig, &mut entry.provenance);
            }
            collect_expr_provenance(expr, &mut entry.provenance);
            provenance.extend(entry.provenance.iter().cloned());
            children.push(entry);
        }
        PartMember::If {
            cond,
            then_members,
            else_members,
            ..
        } => {
            collect_expr_provenance(cond, provenance);
            collect_part_members(then_members, index, children, ports, provenance);
            collect_part_members(else_members, index, children, ports, provenance);
        }
        PartMember::Expr { expr, .. } => {
            collect_expr_provenance(expr, provenance);
        }
    }
}
