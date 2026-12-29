use arc_compiler::provenance::parse_norm_ref;
use arc_sys::io::{Diagnostic, Severity, Span as DiagSpan};

use crate::lsp::complete::{CompletionItem, CompletionKind};
use crate::lsp::doc::{DocStore, OpenDoc};
use crate::lsp::hover::HoverInfo;
pub use crate::lsp::semantic_catalog::{
    CAD_HINTS, CadHintDoc, STD_MCAD_MODULES, STD_PAPER_MODULES, STD_ROBOTICS_MODULES, StdModuleDoc,
};
use crate::lsp::semantic_catalog::{find_cad_hint, find_std_module};
use crate::lsp::semantic_scan::{
    PerCitation, StdImportRef, collect_per_citations, find_per_citation_at, find_std_import_at,
    ident_span_at, is_in_cad_block, is_in_string, trailing_ident,
};
use crate::lsp::symbols::{OriginTag, ProvenanceInfo, SymbolKind};
use crate::lsp::text::SymbolSpan;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DefinitionLocation {
    pub uri: String,
    pub span: SymbolSpan,
}

pub(crate) fn hover_semantic(doc: &OpenDoc, line: u32, col: u32) -> Option<HoverInfo> {
    let offset = usize::try_from(doc.line_index.offset_at(line, col)?).ok()?;
    if let Some(cit) = find_per_citation_at(&doc.text, offset) {
        return Some(norm_ref_hover(doc, &cit));
    }
    if let Some(imp) = find_std_import_at(&doc.text, offset)
        && let Some(module) = find_std_module(imp.namespace, imp.module)
    {
        return Some(std_module_hover(doc, imp, module));
    }
    if !is_in_string(&doc.text, offset)
        && is_in_cad_block(&doc.text, offset)
        && let Some((start, end, ident)) = ident_span_at(&doc.text, offset)
        && let Some(hint) = find_cad_hint(ident)
    {
        return Some(cad_hint_hover(doc, start, end, hint));
    }
    None
}

pub(crate) fn complete_std_import(
    doc: &OpenDoc,
    line: u32,
    col: u32,
) -> Option<Vec<CompletionItem>> {
    let before = doc.line_index.prefix_before(&doc.text, line, col);
    let trimmed = before.trim_start();
    let after_use = trimmed
        .strip_prefix("use")
        .and_then(|s| s.strip_prefix(|c: char| c.is_ascii_whitespace()))
        .map(str::trim_start)?;
    let rest = after_use.strip_prefix("std/")?;
    if rest
        .chars()
        .any(|c| c.is_ascii_whitespace() || matches!(c, '{' | '}' | ';'))
    {
        return Some(Vec::new());
    }
    let mut items = Vec::new();
    match rest.split_once('/') {
        None => {
            for (label, detail) in [
                ("mcad", "standard mechanical parts catalog (std/mcad/)"),
                ("paper", "drawing sheet records (std/paper/)"),
                ("robotics", "standard robotics modules catalog (std/robotics/)"),
            ] {
                if label.starts_with(rest) {
                    items.push(CompletionItem {
                        label: label.to_owned(),
                        kind: CompletionKind::Module,
                        detail: detail.to_owned(),
                    });
                }
            }
        }
        Some((ns, mod_prefix)) => {
            if mod_prefix.contains('/') {
                return Some(Vec::new());
            }
            let catalog = match ns {
                "mcad" => STD_MCAD_MODULES,
                "paper" => STD_PAPER_MODULES,
                "robotics" => STD_ROBOTICS_MODULES,
                _ => return Some(Vec::new()),
            };
            for entry in catalog {
                if entry.name.starts_with(mod_prefix) {
                    items.push(CompletionItem {
                        label: entry.name.to_owned(),
                        kind: CompletionKind::Module,
                        detail: format!("{} — {}", entry.path, entry.summary),
                    });
                }
            }
        }
    }
    items.sort_by(|a, b| a.label.cmp(&b.label));
    Some(items)
}

pub(crate) fn complete_cad_hints(
    doc: &OpenDoc,
    line: u32,
    col: u32,
) -> Option<Vec<CompletionItem>> {
    let offset = usize::try_from(doc.line_index.offset_at(line, col)?).ok()?;
    if is_in_string(&doc.text, offset) || !is_in_cad_block(&doc.text, offset) {
        return None;
    }
    let before = doc.line_index.prefix_before(&doc.text, line, col);
    let prefix = trailing_ident(before);
    let head = before
        .get(..before.len().saturating_sub(prefix.len()))
        .unwrap_or("")
        .trim_end();
    if head.ends_with(':') {
        return None;
    }
    let mut items: Vec<CompletionItem> = CAD_HINTS
        .iter()
        .filter(|h| h.key.starts_with(prefix))
        .map(|h| CompletionItem {
            label: h.key.to_owned(),
            kind: CompletionKind::Symbol(SymbolKind::Field),
            detail: format!("{} — {} ({})", h.value_type, h.standard, h.summary),
        })
        .collect();
    items.sort_by(|a, b| a.label.cmp(&b.label));
    Some(items)
}

pub(crate) fn norm_ref_diagnostics(doc: &OpenDoc) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    for cit in collect_per_citations(&doc.text) {
        if let Err(err) = parse_norm_ref(&cit.raw) {
            let start_u32 = u32::try_from(cit.lit_start).unwrap_or(0);
            let pos = doc.line_index.position_at(start_u32);
            out.push(
                Diagnostic::new(Severity::Warning, "W0201", err.to_string()).with_span(
                    DiagSpan::new(doc.uri.clone(), cit.lit_start, cit.lit_end, pos.line, pos.col),
                ),
            );
        }
    }
    out
}

pub(crate) fn definition_at_doc(
    docs: &DocStore,
    doc: &OpenDoc,
    line: u32,
    col: u32,
) -> Option<DefinitionLocation> {
    let offset = usize::try_from(doc.line_index.offset_at(line, col)?).ok()?;
    if let Some(imp) = find_std_import_at(&doc.text, offset) {
        let suffix = format!("std/{}/{}.arcl", imp.namespace, imp.module);
        for uri in docs.uris() {
            if uri.ends_with(&suffix) {
                return Some(DefinitionLocation {
                    uri: uri.to_owned(),
                    span: SymbolSpan {
                        start: 0,
                        end: 0,
                        line: 1,
                        col: 1,
                        end_line: 1,
                        end_col: 1,
                    },
                });
            }
        }
        return None;
    }
    let (_, _, ident) = ident_span_at(&doc.text, offset)?;
    let sym = doc.symbols.find_by_name(ident).into_iter().next()?;
    Some(DefinitionLocation {
        uri: doc.uri.clone(),
        span: sym.span,
    })
}

fn span_from_bytes(doc: &OpenDoc, start: usize, end: usize) -> SymbolSpan {
    let start_u32 = u32::try_from(start).unwrap_or(0);
    let end_u32 = u32::try_from(end).unwrap_or(start_u32);
    let s = doc.line_index.position_at(start_u32);
    let e = doc.line_index.position_at(end_u32);
    SymbolSpan {
        start: start_u32,
        end: end_u32,
        line: s.line,
        col: s.col,
        end_line: e.line,
        end_col: e.col,
    }
}

fn norm_ref_hover(doc: &OpenDoc, cit: &PerCitation) -> HoverInfo {
    let span = span_from_bytes(doc, cit.lit_start, cit.lit_end);
    let sig = format!("per \"{}\"", cit.raw);
    match parse_norm_ref(&cit.raw) {
        Ok(norm) => {
            let canonical = norm.canonical_id();
            let edition = norm.edition.as_deref().unwrap_or("undated");
            let clause = norm.clause.as_deref().unwrap_or("none");
            let status = if norm.is_dated() { "dated" } else { "undated" };
            let md = format!(
                "```arcl\n{sig}\n```\n\nnormative reference (`arc-provenance`)\n- canonical: `{canonical}`\n- body: `{}`\n- code: `{}`\n- edition: `{edition}`\n- clause: `{clause}`\n- status: `{status}`",
                norm.body, norm.code
            );
            HoverInfo {
                name: canonical.clone(),
                kind: SymbolKind::Norm,
                is_pub: false,
                signature: sig,
                docs: vec![
                    format!("body: {}", norm.body),
                    format!("code: {}", norm.code),
                    format!("edition: {edition}"),
                    format!("clause: {clause}"),
                ],
                params: Vec::new(),
                ports: Vec::new(),
                needs: Vec::new(),
                provenance: vec![ProvenanceInfo {
                    kind: OriginTag::Per,
                    target: format!("\"{}\"", cit.raw),
                    label: Some(canonical),
                }],
                span,
                markdown: md,
            }
        }
        Err(err) => {
            let msg = err.to_string();
            let md = format!(
                "```arcl\n{sig}\n```\n\ninvalid normative reference (`arc-provenance`)\n- error: {msg}"
            );
            HoverInfo {
                name: cit.raw.clone(),
                kind: SymbolKind::Norm,
                is_pub: false,
                signature: sig,
                docs: vec![msg],
                params: Vec::new(),
                ports: Vec::new(),
                needs: Vec::new(),
                provenance: vec![ProvenanceInfo {
                    kind: OriginTag::Per,
                    target: format!("\"{}\"", cit.raw),
                    label: None,
                }],
                span,
                markdown: md,
            }
        }
    }
}

fn cad_hint_hover(doc: &OpenDoc, start: usize, end: usize, hint: &CadHintDoc) -> HoverInfo {
    let sig = format!("{}: {}", hint.key, hint.value_type);
    let md = format!(
        "```arcl\n{sig}\n```\n\n`cad` drafting hint (`{}`)\n\n{}",
        hint.standard, hint.summary
    );
    HoverInfo {
        name: hint.key.to_owned(),
        kind: SymbolKind::Field,
        is_pub: false,
        signature: sig,
        docs: vec![hint.summary.to_owned()],
        params: Vec::new(),
        ports: Vec::new(),
        needs: Vec::new(),
        provenance: Vec::new(),
        span: span_from_bytes(doc, start, end),
        markdown: md,
    }
}

fn std_module_hover(doc: &OpenDoc, imp: StdImportRef<'_>, module: &StdModuleDoc) -> HoverInfo {
    let sig = format!("use {}", module.path);
    let md = format!(
        "```arcl\n{sig}\n```\n\nstandard library module\n\n{}",
        module.summary
    );
    HoverInfo {
        name: module.path.to_owned(),
        kind: SymbolKind::Layer,
        is_pub: true,
        signature: sig,
        docs: vec![module.summary.to_owned()],
        params: Vec::new(),
        ports: Vec::new(),
        needs: Vec::new(),
        provenance: Vec::new(),
        span: span_from_bytes(doc, imp.start, imp.end),
        markdown: md,
    }
}
