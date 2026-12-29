use crate::lsp::doc::OpenDoc;
use crate::lsp::symbols::{ProvenanceInfo, SymbolEntry, SymbolKind};
use crate::lsp::text::SymbolSpan;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HoverInfo {
    pub name: String,
    pub kind: SymbolKind,
    pub is_pub: bool,
    pub signature: String,
    pub docs: Vec<String>,
    pub params: Vec<String>,
    pub ports: Vec<String>,
    pub needs: Vec<String>,
    pub provenance: Vec<ProvenanceInfo>,
    pub span: SymbolSpan,
    pub markdown: String,
}

impl HoverInfo {
    pub fn from_symbol(entry: &SymbolEntry) -> Self {
        let mut md = format!("```arcl\n{}\n```\n\nkind: `{}`", entry.signature, entry.kind.as_str());
        if !entry.docs.is_empty() {
            md.push_str("\n\n");
            md.push_str(&entry.docs.join("\n"));
        }
        if !entry.params.is_empty() {
            md.push_str("\n\nparams:");
            for p in &entry.params {
                md.push_str("\n- `");
                md.push_str(p);
                md.push('`');
            }
        }
        if !entry.ports.is_empty() {
            md.push_str("\n\nports:");
            for port in &entry.ports {
                md.push_str("\n- `");
                md.push_str(port);
                md.push('`');
            }
        }
        if !entry.needs.is_empty() {
            md.push_str("\n\nneeds: ");
            md.push_str(&entry.needs.join(", "));
        }
        if !entry.provenance.is_empty() {
            md.push_str("\n\nprovenance:");
            for prov in &entry.provenance {
                md.push_str("\n- ");
                md.push_str(&prov.format_line());
            }
        }
        Self {
            name: entry.name.clone(),
            kind: entry.kind,
            is_pub: entry.is_pub,
            signature: entry.signature.clone(),
            docs: entry.docs.clone(),
            params: entry.params.clone(),
            ports: entry.ports.clone(),
            needs: entry.needs.clone(),
            provenance: entry.provenance.clone(),
            span: entry.span,
            markdown: md,
        }
    }
}

pub fn hover_at_doc(doc: &OpenDoc, line: u32, col: u32) -> Option<HoverInfo> {
    if let Some(info) = crate::lsp::semantic_help::hover_semantic(doc, line, col) {
        return Some(info);
    }
    let pos = crate::lsp::text::Position::new(line, col);
    if let Some(ident) = ident_at(doc, line, col)
        && let Some(sym) = doc.symbols.find_by_name(&ident).into_iter().find(|sym| {
            matches!(
                sym.kind,
                SymbolKind::Part
                    | SymbolKind::Port
                    | SymbolKind::Fn
                    | SymbolKind::Type
                    | SymbolKind::Unit
                    | SymbolKind::Enum
                    | SymbolKind::Trait
                    | SymbolKind::Layer
                    | SymbolKind::Spec
                    | SymbolKind::Prop
                    | SymbolKind::Invariant
                    | SymbolKind::Test
            ) && sym.span.contains_pos(pos)
        })
    {
        return Some(HoverInfo::from_symbol(sym));
    }
    if let Some(sym) = doc.symbols.find_at(line, col) {
        return Some(HoverInfo::from_symbol(sym));
    }
    if let Some(ident) = ident_at(doc, line, col) {
        let found = doc.symbols.find_by_name(&ident);
        return found.first().map(|entry| HoverInfo::from_symbol(entry));
    }
    None
}

fn ident_at(doc: &OpenDoc, line: u32, col: u32) -> Option<String> {
    let offset = usize::try_from(doc.line_index.offset_at(line, col)?).ok()?;
    let bytes = doc.text.as_bytes();
    let is_id = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    let mut start = offset.min(bytes.len());
    while start > 0 {
        let prev = bytes.get(start.saturating_sub(1)).copied()?;
        if is_id(prev) {
            start = start.saturating_sub(1);
        } else {
            break;
        }
    }
    let mut end = offset.min(bytes.len());
    while let Some(&b) = bytes.get(end) {
        if is_id(b) {
            end = end.saturating_add(1);
        } else {
            break;
        }
    }
    if start >= end {
        return None;
    }
    doc.text.get(start..end).map(str::to_owned)
}
