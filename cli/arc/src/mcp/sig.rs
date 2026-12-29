use std::collections::BTreeSet;

use arc_compiler::syntax::{
    Contract, EnumDecl, File, FnDecl, InvariantDecl, Item, ItemKind, LayerDecl, Param, PartDecl,
    PortDecl, PropDecl, SpecDecl, TraitDecl, TraitField, TypeDecl, TypeParam, UnitDecl,
};

use crate::mcp::sig_fmt::{
    collect_item_norm_refs, collect_part_sig_details, extract_unit_hint, format_path,
    push_compact_expr, push_inline_origin, push_norm_texts, push_type,
};

pub(crate) struct SigReport {
    pub(crate) signature: String,
    pub(crate) norm_refs: Vec<String>,
    pub(crate) pub_count: usize,
    pub(crate) raw_bytes: usize,
    pub(crate) sig_bytes: usize,
}

pub(crate) fn extract_signature(file: &File, raw_bytes: usize) -> SigReport {
    let mut lines = Vec::new();
    let mut norm_refs = BTreeSet::new();
    let mut pub_count = 0usize;

    for item in &file.items {
        collect_item_norm_refs(item, &mut norm_refs);
        if !item.is_pub() {
            continue;
        }
        if let Some(line) = format_pub_item(item) {
            pub_count = pub_count.saturating_add(1);
            lines.push(line);
        }
    }

    let signature = lines.join("\n");
    let sig_bytes = signature.len();
    SigReport {
        signature,
        norm_refs: norm_refs.into_iter().collect(),
        pub_count,
        raw_bytes,
        sig_bytes,
    }
}

fn format_pub_item(item: &Item) -> Option<String> {
    match &item.kind {
        ItemKind::Part(d) => Some(format_part_sig(d)),
        ItemKind::Fn(d) => Some(format_fn_sig(d)),
        ItemKind::Port(d) => Some(format_port_sig(d)),
        ItemKind::Type(d) => Some(format_type_sig(d)),
        ItemKind::Enum(d) => Some(format_enum_sig(d)),
        ItemKind::Unit(d) => Some(format_unit_sig(d)),
        ItemKind::Trait(d) => Some(format_trait_sig(d)),
        ItemKind::Layer(d) => Some(format_layer_sig(d)),
        ItemKind::Invariant(d) => Some(format_invariant_sig(d)),
        ItemKind::Prop(d) => Some(format_prop_sig(d)),
        ItemKind::Spec(d) => Some(format_spec_sig(d)),
        ItemKind::Use(_) | ItemKind::Package(_) | ItemKind::Workspace(_) | ItemKind::Test(_) => {
            None
        }
    }
}

fn format_part_sig(d: &PartDecl) -> String {
    let mut out = String::from("pub part ");
    out.push_str(&d.name);
    push_type_params(&mut out, &d.type_params);
    push_params(&mut out, &d.params);
    let mut ports = Vec::new();
    let mut part_norms = BTreeSet::new();
    collect_part_sig_details(&d.members, &mut ports, &mut part_norms);
    if !ports.is_empty() {
        out.push_str(" { ");
        out.push_str(&ports.join(", "));
        out.push_str(" }");
    }
    push_contract_norms(&mut out, &d.contracts);
    for r in part_norms {
        out.push_str(" per \"");
        out.push_str(&r);
        out.push('"');
    }
    out
}

fn format_fn_sig(d: &FnDecl) -> String {
    let mut out = String::from("pub fn ");
    out.push_str(&d.name);
    push_type_params(&mut out, &d.type_params);
    push_params(&mut out, &d.params);
    if let Some(ref ret) = d.ret_ty {
        out.push_str(" -> ");
        push_type(&mut out, ret);
    }
    push_contract_norms(&mut out, &d.contracts);
    out
}

fn format_port_sig(d: &PortDecl) -> String {
    let mut out = String::from("pub port ");
    out.push_str(&d.name);
    out.push_str(" { ");
    for (idx, field) in d.fields.iter().enumerate() {
        if idx > 0 {
            out.push_str(", ");
        }
        out.push_str(&field.name);
        out.push_str(": ");
        push_type(&mut out, &field.ty);
        if let Some(ref def) = field.default
            && let Some(unit) = extract_unit_hint(def)
        {
            out.push_str(" [");
            out.push_str(&unit);
            out.push(']');
        }
    }
    out.push_str(" }");
    out
}

fn format_type_sig(d: &TypeDecl) -> String {
    let mut out = String::from("pub type ");
    out.push_str(&d.name);
    push_type_params(&mut out, &d.type_params);
    out.push_str(" = ");
    push_type(&mut out, &d.ty);
    out
}

fn format_enum_sig(d: &EnumDecl) -> String {
    let mut out = String::from("pub enum ");
    out.push_str(&d.name);
    out.push_str(" { ");
    out.push_str(&d.variants.join(", "));
    out.push_str(" }");
    out
}

fn format_unit_sig(d: &UnitDecl) -> String {
    format!("pub unit {}", d.name)
}

fn format_trait_sig(d: &TraitDecl) -> String {
    let mut out = String::from("pub trait ");
    out.push_str(&d.name);
    push_type_params(&mut out, &d.type_params);
    let mut members = Vec::new();
    for field in &d.fields {
        match field {
            TraitField::AssocType { name, .. } => members.push(format!("type {name}")),
            TraitField::Field { name, ty, .. } => {
                let mut entry = format!("{name}: ");
                push_type(&mut entry, ty);
                members.push(entry);
            }
            TraitField::Method {
                name,
                params,
                ret_ty,
                ..
            } => {
                let mut entry = format!("fn {name}");
                push_params(&mut entry, params);
                if let Some(ret) = ret_ty {
                    entry.push_str(" -> ");
                    push_type(&mut entry, ret);
                }
                members.push(entry);
            }
        }
    }
    if !members.is_empty() {
        out.push_str(" { ");
        out.push_str(&members.join(", "));
        out.push_str(" }");
    }
    out
}

fn format_layer_sig(d: &LayerDecl) -> String {
    format!("pub layer {}: {}", d.name, format_path(&d.trait_path))
}

fn format_invariant_sig(d: &InvariantDecl) -> String {
    let mut out = String::from("pub invariant ");
    out.push_str(&d.name);
    push_params(&mut out, &d.params);
    if let Some(ref org) = d.origin {
        push_inline_origin(&mut out, org);
    }
    out
}

fn format_prop_sig(d: &PropDecl) -> String {
    let mut out = String::from("pub prop ");
    out.push_str(&d.name);
    out.push('(');
    for (idx, param) in d.params.iter().enumerate() {
        if idx > 0 {
            out.push_str(", ");
        }
        out.push_str(&param.name);
        out.push_str(": ");
        push_type(&mut out, &param.ty);
        if let Some(ref dom) = param.domain {
            out.push_str(" in ");
            push_compact_expr(&mut out, dom);
        }
    }
    out.push(')');
    if let Some(ref org) = d.origin {
        push_inline_origin(&mut out, org);
    }
    out
}

fn format_spec_sig(d: &SpecDecl) -> String {
    let mut out = String::from("pub spec ");
    out.push_str(&d.name);
    let mut refs = BTreeSet::new();
    if let Some(ref org) = d.header_origin {
        push_norm_texts(org, &mut refs);
    }
    if let Some(ref org) = d.origin {
        push_norm_texts(org, &mut refs);
    }
    for inv in &d.invariants {
        if let Some(ref org) = inv.origin {
            push_norm_texts(org, &mut refs);
        }
    }
    for r in refs {
        out.push_str(" per \"");
        out.push_str(&r);
        out.push('"');
    }
    out
}

fn push_type_params(out: &mut String, params: &[TypeParam]) {
    if params.is_empty() {
        return;
    }
    out.push('<');
    for (idx, param) in params.iter().enumerate() {
        if idx > 0 {
            out.push_str(", ");
        }
        out.push_str(&param.name);
        if !param.bounds.is_empty() {
            out.push_str(": ");
            let bounds: Vec<String> = param.bounds.iter().map(format_path).collect();
            out.push_str(&bounds.join(" + "));
        }
    }
    out.push('>');
}

fn push_params(out: &mut String, params: &[Param]) {
    out.push('(');
    for (idx, param) in params.iter().enumerate() {
        if idx > 0 {
            out.push_str(", ");
        }
        out.push_str(&param.name);
        out.push_str(": ");
        push_type(out, &param.ty);
        if let Some(ref def) = param.default
            && let Some(unit) = extract_unit_hint(def)
        {
            out.push_str(" [");
            out.push_str(&unit);
            out.push(']');
        }
        if let Some(ref org) = param.origin {
            push_inline_origin(out, org);
        }
    }
    out.push(')');
}

fn push_contract_norms(out: &mut String, contracts: &[Contract]) {
    let mut norms = BTreeSet::new();
    for contract in contracts {
        if let Some(ref org) = contract.origin {
            push_norm_texts(org, &mut norms);
        }
    }
    for r in norms {
        out.push_str(" per \"");
        out.push_str(&r);
        out.push('"');
    }
}
