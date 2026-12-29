use arc_compiler::syntax::{
    EnumDecl, FnDecl, InvariantDecl, Item, ItemKind, LayerBinding, LayerDecl, PartDecl, PortDecl,
    PropDecl, SpecDecl, TestDecl, TraitDecl, TraitField, TypeDecl, UnitDecl, format_expr,
};

use crate::lsp::format_ast::{
    fmt_needs, fmt_param, fmt_params_inline, fmt_path, fmt_prop_param, fmt_type,
};
use crate::lsp::symbols::{ProvenanceInfo, SymbolEntry, SymbolKind};
use crate::lsp::symbols_expr::{collect_expr_provenance, collect_stmt_provenance};
use crate::lsp::symbols_prov::{collect_part_members, index_params};
use crate::lsp::text::{LineIndex, SymbolSpan};

pub(crate) fn index_item(item: &Item, index: &LineIndex) -> Option<SymbolEntry> {
    let span = SymbolSpan::from_syntax(item.span, index);
    let is_pub = item.is_pub();
    let mut entry = match &item.kind {
        ItemKind::Unit(d) => index_unit_decl(d, is_pub, span),
        ItemKind::Part(d) => index_part(d, is_pub, span, index),
        ItemKind::Port(d) => index_port_decl(d, is_pub, span, index),
        ItemKind::Fn(d) => index_fn_decl(d, is_pub, span, index),
        ItemKind::Type(d) => index_type_decl(d, is_pub, span),
        ItemKind::Enum(d) => index_enum_decl(d, is_pub, span),
        ItemKind::Trait(d) => index_trait_decl(d, is_pub, span, index),
        ItemKind::Layer(d) => index_layer_decl(d, is_pub, span, index),
        ItemKind::Invariant(d) => index_invariant_decl(d, is_pub, span, index),
        ItemKind::Prop(d) => index_prop_decl(d, is_pub, span, index),
        ItemKind::Spec(d) => index_spec_decl(d, is_pub, span, index),
        ItemKind::Test(d) => index_test_decl(d, is_pub, span, index),
        ItemKind::Use(_) | ItemKind::Package(_) | ItemKind::Workspace(_) => return None,
    };
    entry.docs = item.docs.clone();
    Some(entry)
}

fn index_unit_decl(d: &UnitDecl, is_pub: bool, span: SymbolSpan) -> SymbolEntry {
    let sig = format!(
        "{}unit {} = {}",
        vis_prefix(is_pub),
        d.name,
        format_expr(&d.value)
    );
    let mut entry = SymbolEntry::leaf(d.name.clone(), SymbolKind::Unit, is_pub, sig, span);
    collect_expr_provenance(&d.value, &mut entry.provenance);
    entry
}

fn vis_prefix(is_pub: bool) -> &'static str {
    if is_pub { "pub " } else { "" }
}

fn index_part(d: &PartDecl, is_pub: bool, span: SymbolSpan, index: &LineIndex) -> SymbolEntry {
    let needs = fmt_needs(&d.needs);
    let params: Vec<String> = d.params.iter().map(fmt_param).collect();
    let needs_str = if needs.is_empty() {
        String::new()
    } else {
        format!(" needs {{ {} }}", needs.join(", "))
    };
    let signature = format!(
        "{}part {}({}){needs_str}",
        vis_prefix(is_pub),
        d.name,
        fmt_params_inline(&d.params)
    );
    let mut children = Vec::new();
    let mut ports = Vec::new();
    let mut provenance = Vec::new();
    index_params(&d.params, index, &mut children, &mut provenance);
    collect_part_members(&d.members, index, &mut children, &mut ports, &mut provenance);
    SymbolEntry {
        name: d.name.clone(),
        kind: SymbolKind::Part,
        is_pub,
        signature,
        docs: Vec::new(),
        span,
        needs,
        params,
        ports,
        provenance,
        children,
    }
}

fn index_port_decl(d: &PortDecl, is_pub: bool, span: SymbolSpan, index: &LineIndex) -> SymbolEntry {
    let mut children = Vec::new();
    let mut ports = Vec::new();
    for f in &d.fields {
        let sig = format!("{}: {}", f.name, fmt_type(&f.ty));
        ports.push(sig.clone());
        children.push(SymbolEntry::leaf(
            f.name.clone(),
            SymbolKind::Field,
            false,
            sig,
            SymbolSpan::from_syntax(f.span, index),
        ));
    }
    SymbolEntry {
        name: d.name.clone(),
        kind: SymbolKind::Port,
        is_pub,
        signature: format!(
            "{}port {} {{ {} }}",
            vis_prefix(is_pub),
            d.name,
            ports.join(", ")
        ),
        docs: Vec::new(),
        span,
        needs: Vec::new(),
        params: Vec::new(),
        ports,
        provenance: Vec::new(),
        children,
    }
}

fn index_fn_decl(d: &FnDecl, is_pub: bool, span: SymbolSpan, index: &LineIndex) -> SymbolEntry {
    let needs = fmt_needs(&d.needs);
    let params: Vec<String> = d.params.iter().map(fmt_param).collect();
    let ret = d
        .ret_ty
        .as_ref()
        .map(|t| format!(" -> {}", fmt_type(t)))
        .unwrap_or_default();
    let needs_str = if needs.is_empty() {
        String::new()
    } else {
        format!(" needs {{ {} }}", needs.join(", "))
    };
    let mut children = Vec::new();
    let mut provenance = Vec::new();
    index_params(&d.params, index, &mut children, &mut provenance);
    collect_expr_provenance(&d.body, &mut provenance);
    SymbolEntry {
        name: d.name.clone(),
        kind: SymbolKind::Fn,
        is_pub,
        signature: format!(
            "{}fn {}({}){ret}{needs_str}",
            vis_prefix(is_pub),
            d.name,
            fmt_params_inline(&d.params)
        ),
        docs: Vec::new(),
        span,
        needs,
        params,
        ports: Vec::new(),
        provenance,
        children,
    }
}

fn index_type_decl(d: &TypeDecl, is_pub: bool, span: SymbolSpan) -> SymbolEntry {
    let ref_s = d
        .refinement
        .as_ref()
        .map(|r| format!(" where {}", format_expr(r)))
        .unwrap_or_default();
    let sig = format!(
        "{}type {} = {}{ref_s}",
        vis_prefix(is_pub),
        d.name,
        fmt_type(&d.ty)
    );
    SymbolEntry::leaf(d.name.clone(), SymbolKind::Type, is_pub, sig, span)
}

fn index_enum_decl(d: &EnumDecl, is_pub: bool, span: SymbolSpan) -> SymbolEntry {
    let children = d
        .variants
        .iter()
        .map(|v| {
            SymbolEntry::leaf(
                v.clone(),
                SymbolKind::EnumVariant,
                is_pub,
                format!("{}.{v}", d.name),
                span,
            )
        })
        .collect();
    let mut entry = SymbolEntry::leaf(
        d.name.clone(),
        SymbolKind::Enum,
        is_pub,
        format!(
            "{}enum {} {{ {} }}",
            vis_prefix(is_pub),
            d.name,
            d.variants.join(", ")
        ),
        span,
    );
    entry.children = children;
    entry
}

fn index_trait_decl(
    d: &TraitDecl,
    is_pub: bool,
    span: SymbolSpan,
    index: &LineIndex,
) -> SymbolEntry {
    let children = d
        .fields
        .iter()
        .map(|f| match f {
            TraitField::AssocType { name, bounds, span } => {
                let bound_s = if bounds.is_empty() {
                    String::new()
                } else {
                    format!(
                        ": {}",
                        bounds
                            .iter()
                            .map(fmt_path)
                            .collect::<Vec<_>>()
                            .join(" + ")
                    )
                };
                SymbolEntry::leaf(
                    name.clone(),
                    SymbolKind::Type,
                    false,
                    format!("type {name}{bound_s}"),
                    SymbolSpan::from_syntax(*span, index),
                )
            }
            TraitField::Field { name, ty, span } => SymbolEntry::leaf(
                name.clone(),
                SymbolKind::Field,
                false,
                format!("{name}: {}", fmt_type(ty)),
                SymbolSpan::from_syntax(*span, index),
            ),
            TraitField::Method {
                name,
                params,
                ret_ty,
                default_body,
                span,
            } => {
                let ret = ret_ty
                    .as_ref()
                    .map(|t| format!(" -> {}", fmt_type(t)))
                    .unwrap_or_default();
                let mut entry = SymbolEntry::leaf(
                    name.clone(),
                    SymbolKind::Fn,
                    false,
                    format!("fn {name}({}){ret}", fmt_params_inline(params)),
                    SymbolSpan::from_syntax(*span, index),
                );
                entry.params = params.iter().map(fmt_param).collect();
                index_params(params, index, &mut entry.children, &mut entry.provenance);
                if let Some(body) = default_body {
                    collect_expr_provenance(body, &mut entry.provenance);
                }
                entry
            }
        })
        .collect();
    let mut entry = SymbolEntry::leaf(
        d.name.clone(),
        SymbolKind::Trait,
        is_pub,
        format!("{}trait {}", vis_prefix(is_pub), d.name),
        span,
    );
    entry.children = children;
    entry
}

fn index_layer_decl(
    d: &LayerDecl,
    is_pub: bool,
    span: SymbolSpan,
    index: &LineIndex,
) -> SymbolEntry {
    let children = d
        .bindings
        .iter()
        .map(|b| match b {
            LayerBinding::Value { name, value, span } => SymbolEntry::leaf(
                name.clone(),
                SymbolKind::Binding,
                false,
                format!("{name} = {}", format_expr(value)),
                SymbolSpan::from_syntax(*span, index),
            ),
            LayerBinding::Method { decl, span } => {
                index_fn_decl(decl, false, SymbolSpan::from_syntax(*span, index), index)
            }
        })
        .collect();
    let mut entry = SymbolEntry::leaf(
        d.name.clone(),
        SymbolKind::Layer,
        is_pub,
        format!(
            "{}layer {}: {}",
            vis_prefix(is_pub),
            d.name,
            fmt_path(&d.trait_path)
        ),
        span,
    );
    entry.children = children;
    entry
}

fn index_invariant_decl(
    d: &InvariantDecl,
    is_pub: bool,
    span: SymbolSpan,
    index: &LineIndex,
) -> SymbolEntry {
    let mut entry = SymbolEntry::leaf(
        d.name.clone(),
        SymbolKind::Invariant,
        is_pub,
        format!(
            "{}invariant {}({})",
            vis_prefix(is_pub),
            d.name,
            fmt_params_inline(&d.params)
        ),
        span,
    );
    entry.params = d.params.iter().map(fmt_param).collect();
    if let Some(ref o) = d.origin {
        entry.provenance.push(ProvenanceInfo::from_origin(o, None));
    }
    index_params(&d.params, index, &mut entry.children, &mut entry.provenance);
    collect_expr_provenance(&d.body, &mut entry.provenance);
    entry
}

fn index_prop_decl(d: &PropDecl, is_pub: bool, span: SymbolSpan, index: &LineIndex) -> SymbolEntry {
    let params: Vec<String> = d.params.iter().map(fmt_prop_param).collect();
    let mut entry = SymbolEntry::leaf(
        d.name.clone(),
        SymbolKind::Prop,
        is_pub,
        format!("{}prop {}({})", vis_prefix(is_pub), d.name, params.join(", ")),
        span,
    );
    entry.params = params;
    if let Some(ref o) = d.origin {
        entry.provenance.push(ProvenanceInfo::from_origin(o, None));
    }
    for param in &d.params {
        if let Some(ref dom) = param.domain {
            collect_expr_provenance(dom, &mut entry.provenance);
        }
        entry.children.push(SymbolEntry::leaf(
            param.name.clone(),
            SymbolKind::Param,
            false,
            fmt_prop_param(param),
            SymbolSpan::from_syntax(param.span, index),
        ));
    }
    collect_expr_provenance(&d.body, &mut entry.provenance);
    entry
}

fn index_spec_decl(d: &SpecDecl, is_pub: bool, span: SymbolSpan, index: &LineIndex) -> SymbolEntry {
    let mut provenance = Vec::new();
    if let Some(ref o) = d.header_origin {
        provenance.push(ProvenanceInfo::from_origin(o, None));
    }
    if let Some(ref o) = d.origin {
        provenance.push(ProvenanceInfo::from_origin(o, None));
    }
    let children = d
        .invariants
        .iter()
        .map(|inv| {
            let expr_s = format_expr(&inv.expr);
            let name = inv.message.clone().unwrap_or_else(|| expr_s.clone());
            let mut child = SymbolEntry::leaf(
                name,
                SymbolKind::Invariant,
                false,
                format!("invariant {expr_s}"),
                SymbolSpan::from_syntax(inv.span, index),
            );
            if let Some(ref o) = inv.origin {
                let info = ProvenanceInfo::from_origin(o, inv.message.clone());
                child.provenance.push(info.clone());
                provenance.push(info);
            }
            let mut expr_prov = Vec::new();
            collect_expr_provenance(&inv.expr, &mut expr_prov);
            provenance.extend(expr_prov.iter().cloned());
            child.provenance.extend(expr_prov);
            child
        })
        .collect();
    let mut entry = SymbolEntry::leaf(
        d.name.clone(),
        SymbolKind::Spec,
        is_pub,
        format!("{}spec {}", vis_prefix(is_pub), d.name),
        span,
    );
    entry.provenance = provenance;
    entry.children = children;
    entry
}

fn index_test_decl(d: &TestDecl, is_pub: bool, span: SymbolSpan, index: &LineIndex) -> SymbolEntry {
    let sig = if d.params.is_empty() {
        format!("{}test \"{}\"", vis_prefix(is_pub), d.name)
    } else {
        format!(
            "{}test \"{}\" ({})",
            vis_prefix(is_pub),
            d.name,
            fmt_params_inline(&d.params)
        )
    };
    let mut entry = SymbolEntry::leaf(d.name.clone(), SymbolKind::Test, is_pub, sig, span);
    entry.params = d.params.iter().map(fmt_param).collect();
    index_params(&d.params, index, &mut entry.children, &mut entry.provenance);
    for stmt in &d.body {
        collect_stmt_provenance(stmt, &mut entry.provenance);
    }
    entry
}
