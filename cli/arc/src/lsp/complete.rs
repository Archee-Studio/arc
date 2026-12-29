use std::collections::BTreeSet;

use crate::lsp::doc::OpenDoc;
use crate::lsp::symbols::SymbolKind;

const ARCL_KEYWORDS: &[&str] = &[
    "arcl",
    "as",
    "assumed",
    "case",
    "connect",
    "else",
    "ensures",
    "enum",
    "eq",
    "exists",
    "false",
    "fn",
    "for",
    "forall",
    "given",
    "if",
    "in",
    "invariant",
    "join",
    "layer",
    "let",
    "match",
    "maximize",
    "measured",
    "minimize",
    "needs",
    "package",
    "part",
    "per",
    "port",
    "prop",
    "provide",
    "pub",
    "rel",
    "requires",
    "self",
    "solve",
    "spec",
    "test",
    "trait",
    "true",
    "type",
    "unit",
    "use",
    "where",
    "workspace",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CompletionKind {
    Keyword,
    Module,
    Symbol(SymbolKind),
}

impl CompletionKind {
    pub const fn lsp_code(self) -> u32 {
        match self {
            Self::Keyword => 14,
            Self::Module => 9,
            Self::Symbol(SymbolKind::Part) => 7,
            Self::Symbol(SymbolKind::Port) => 10,
            Self::Symbol(SymbolKind::Fn) => 3,
            Self::Symbol(SymbolKind::Type) => 22,
            Self::Symbol(SymbolKind::Unit) => 11,
            Self::Symbol(SymbolKind::Enum) => 13,
            Self::Symbol(SymbolKind::EnumVariant) => 20,
            Self::Symbol(SymbolKind::Trait) => 8,
            Self::Symbol(SymbolKind::Layer) => 9,
            Self::Symbol(SymbolKind::Invariant | SymbolKind::Prop) => 6,
            Self::Symbol(SymbolKind::Spec) => 8,
            Self::Symbol(SymbolKind::Test) => 3,
            Self::Symbol(SymbolKind::Field) => 5,
            Self::Symbol(SymbolKind::Param | SymbolKind::Binding | SymbolKind::Solve) => 6,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompletionItem {
    pub label: String,
    pub kind: CompletionKind,
    pub detail: String,
}

enum Context {
    MemberOf(String),
    Ports,
    Layers,
    Types,
    General,
}

pub fn complete_at_doc(doc: &OpenDoc, line: u32, col: u32) -> Vec<CompletionItem> {
    if let Some(items) = crate::lsp::semantic_help::complete_std_import(doc, line, col) {
        return items;
    }
    if let Some(items) = crate::lsp::semantic_help::complete_cad_hints(doc, line, col) {
        return items;
    }
    let before = doc.line_index.prefix_before(&doc.text, line, col);
    let prefix = trailing_ident(before);
    let head = before
        .get(..before.len().saturating_sub(prefix.len()))
        .unwrap_or("")
        .trim_end();
    let ctx = classify_context(head);
    let mut items = Vec::new();
    let mut seen = BTreeSet::new();

    match ctx {
        Context::MemberOf(owner) => {
            if owner == "self" {
                if let Some(part) = doc.symbols.find_enclosing_part(line, col) {
                    for child in &part.children {
                        push_item(
                            &mut items,
                            &mut seen,
                            child.name.clone(),
                            CompletionKind::Symbol(child.kind),
                            child.signature.clone(),
                            prefix,
                        );
                    }
                }
            } else {
                for sym in doc.symbols.find_by_name(&owner) {
                    for child in &sym.children {
                        push_item(
                            &mut items,
                            &mut seen,
                            child.name.clone(),
                            CompletionKind::Symbol(child.kind),
                            child.signature.clone(),
                            prefix,
                        );
                    }
                }
            }
        }
        Context::Ports => {
            if let Some(part) = doc.symbols.find_enclosing_part(line, col) {
                for child in &part.children {
                    if child.kind == SymbolKind::Port {
                        push_item(
                            &mut items,
                            &mut seen,
                            child.name.clone(),
                            CompletionKind::Symbol(SymbolKind::Port),
                            child.signature.clone(),
                            prefix,
                        );
                    }
                }
            }
            for port in doc.symbols.ports() {
                push_item(
                    &mut items,
                    &mut seen,
                    port.name.clone(),
                    CompletionKind::Symbol(SymbolKind::Port),
                    port.signature.clone(),
                    prefix,
                );
            }
        }
        Context::Layers => {
            for layer in doc.symbols.layers() {
                push_item(
                    &mut items,
                    &mut seen,
                    layer.name.clone(),
                    CompletionKind::Symbol(SymbolKind::Layer),
                    layer.signature.clone(),
                    prefix,
                );
            }
            for sym in doc.symbols.top_level() {
                if sym.kind == SymbolKind::Trait {
                    push_item(
                        &mut items,
                        &mut seen,
                        sym.name.clone(),
                        CompletionKind::Symbol(SymbolKind::Trait),
                        sym.signature.clone(),
                        prefix,
                    );
                }
            }
            for part in doc.symbols.top_level() {
                for need in &part.needs {
                    push_item(
                        &mut items,
                        &mut seen,
                        need.clone(),
                        CompletionKind::Symbol(SymbolKind::Layer),
                        format!("required layer {need}"),
                        prefix,
                    );
                }
            }
        }
        Context::Types => {
            for sym in doc.symbols.top_level() {
                if matches!(
                    sym.kind,
                    SymbolKind::Type
                        | SymbolKind::Enum
                        | SymbolKind::Trait
                        | SymbolKind::Port
                        | SymbolKind::Part
                ) {
                    push_item(
                        &mut items,
                        &mut seen,
                        sym.name.clone(),
                        CompletionKind::Symbol(sym.kind),
                        sym.signature.clone(),
                        prefix,
                    );
                }
            }
        }
        Context::General => {
            for sym in doc.symbols.top_level() {
                push_item(
                    &mut items,
                    &mut seen,
                    sym.name.clone(),
                    CompletionKind::Symbol(sym.kind),
                    sym.signature.clone(),
                    prefix,
                );
            }
            if let Some(enclosing) = doc
                .symbols
                .find_enclosing_part(line, col)
                .or_else(|| doc.symbols.find_enclosing_item(line, col))
            {
                for child in &enclosing.children {
                    push_item(
                        &mut items,
                        &mut seen,
                        child.name.clone(),
                        CompletionKind::Symbol(child.kind),
                        child.signature.clone(),
                        prefix,
                    );
                }
            }
            for kw in ARCL_KEYWORDS {
                push_item(
                    &mut items,
                    &mut seen,
                    (*kw).to_owned(),
                    CompletionKind::Keyword,
                    "keyword".to_owned(),
                    prefix,
                );
            }
        }
    }

    items
}

fn push_item(
    items: &mut Vec<CompletionItem>,
    seen: &mut BTreeSet<String>,
    label: String,
    kind: CompletionKind,
    detail: String,
    prefix: &str,
) {
    if !prefix.is_empty() && !label.starts_with(prefix) {
        return;
    }
    if seen.insert(label.clone()) {
        items.push(CompletionItem {
            label,
            kind,
            detail,
        });
    }
}

fn has_unclosed_block(head: &str, opener: &str) -> bool {
    let Some(idx) = head.rfind(opener) else {
        return false;
    };
    let after = head
        .get(idx.saturating_add(opener.len())..)
        .unwrap_or("");
    !after.contains('}')
}

fn contains_word(s: &str, word: &str) -> bool {
    s.split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .any(|tok| tok == word)
}

fn classify_context(head: &str) -> Context {
    if let Some(before_dot) = head.strip_suffix('.') {
        let owner = trailing_ident(before_dot);
        if !owner.is_empty() {
            return Context::MemberOf(owner.to_owned());
        }
    }
    if trailing_ident(head) == "connect" {
        return Context::Ports;
    }
    if let Some(before_arrow) = head.strip_suffix("->") {
        if contains_word(before_arrow, "connect") {
            return Context::Ports;
        }
        return Context::Types;
    }
    if has_unclosed_block(head, "needs {") || has_unclosed_block(head, "provide {") {
        return Context::Layers;
    }
    if head.ends_with(':') {
        return Context::Types;
    }
    Context::General
}

fn trailing_ident(s: &str) -> &str {
    let bytes = s.as_bytes();
    let mut start = bytes.len();
    while start > 0 {
        let prev = bytes.get(start.saturating_sub(1)).copied();
        match prev {
            Some(b) if b.is_ascii_alphanumeric() || b == b'_' => {
                start = start.saturating_sub(1);
            }
            _ => break,
        }
    }
    s.get(start..).unwrap_or("")
}
