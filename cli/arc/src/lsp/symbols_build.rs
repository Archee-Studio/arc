use arc_compiler::syntax::{
    EnumDecl, FnDecl, Item, ItemKind, LayerBinding, LayerDecl, PartDecl, PortDecl,
    TestDecl, TraitDecl, TraitField, TypeDecl, format_expr,
};

use crate::lsp::format_ast::{
    fmt_needs, fmt_param, fmt_params_inline, fmt_path, fmt_test_param, fmt_type,
};
use crate::lsp::symbols::{ProvenanceInfo, SymbolEntry, SymbolKind};
use crate::lsp::symbols_expr::{collect_expr_provenance, collect_stmt_provenance};
use crate::lsp::symbols_prov::{collect_part_members, index_params};
use crate::lsp::text::{LineIndex, SymbolSpan};

pub(crate) fn index_item(item: &Item, index: &LineIndex) -> Option<SymbolEntry> {
    let span = SymbolSpan::from_syntax(item.span, index);
    let is_pub = item.is_pub();
    let mut entry = match &item.kind {
        ItemKind::Part(d) => index_part(d, is_pub, span, index),
        ItemKind::Port(d) => index_port_decl(d, is_pub, span, index),
        ItemKind::Fn(d) => index_fn_decl(d, is_pub, span, index),
        ItemKind::Type(d) => index_type_decl(d, is_pub, span),
        ItemKind::Enum(d) => index_enum_decl(d, is_pub, span),
        ItemKind::Trait(d) => index_trait_decl(d, is_pub, span, index),
        ItemKind::Layer(d) => index_layer_decl(d, is_pub, span, index),
        ItemKind::Test(d) => index_test_decl(d, is_pub, span, index),
        ItemKind::Use(_) | ItemKind::Package(_) | ItemKind::Workspace(_) => return None,
    };
    entry.docs = item.docs.clone();
    Some(entry)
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
    if let Some(ref o) = d.origin {
        provenance.push(ProvenanceInfo::from_origin(o, None));
    }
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
    if let Some(ref o) = d.origin {
        provenance.push(ProvenanceInfo::from_origin(o, None));
    }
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
        .map(|r| format!(" require {}", format_expr(r)))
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

fn index_test_decl(d: &TestDecl, is_pub: bool, span: SymbolSpan, index: &LineIndex) -> SymbolEntry {
    let params: Vec<String> = d.params.iter().map(fmt_test_param).collect();
    let taken = if params.is_empty() {
        String::new()
    } else {
        format!(" ({})", params.join(", "))
    };
    let sig = format!("{}test \"{}\"{taken}", vis_prefix(is_pub), d.name);
    let mut entry = SymbolEntry::leaf(d.name.clone(), SymbolKind::Test, is_pub, sig, span);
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
            fmt_test_param(param),
            SymbolSpan::from_syntax(param.span, index),
        ));
    }
    for stmt in &d.body {
        collect_stmt_provenance(stmt, &mut entry.provenance);
    }
    entry
}
