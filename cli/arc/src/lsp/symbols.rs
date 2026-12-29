use arc_compiler::syntax::{File, Origin, OriginKind};

use crate::lsp::format_ast::fmt_origin_target;
use crate::lsp::symbols_build::index_item;
use crate::lsp::text::{LineIndex, Position, SymbolSpan};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SymbolKind {
    Part,
    Port,
    Fn,
    Type,
    Unit,
    Enum,
    EnumVariant,
    Trait,
    Layer,
    Invariant,
    Prop,
    Spec,
    Test,
    Param,
    Field,
    Binding,
    Solve,
}

impl SymbolKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Part => "part",
            Self::Port => "port",
            Self::Fn => "fn",
            Self::Type => "type",
            Self::Unit => "unit",
            Self::Enum => "enum",
            Self::EnumVariant => "variant",
            Self::Trait => "trait",
            Self::Layer => "layer",
            Self::Invariant => "invariant",
            Self::Prop => "prop",
            Self::Spec => "spec",
            Self::Test => "test",
            Self::Param => "param",
            Self::Field => "field",
            Self::Binding => "let",
            Self::Solve => "solve",
        }
    }

    pub const fn lsp_code(self) -> u32 {
        match self {
            Self::Part => 23,
            Self::Port => 11,
            Self::Fn => 12,
            Self::Type => 26,
            Self::Unit => 14,
            Self::Enum => 10,
            Self::EnumVariant => 22,
            Self::Trait => 11,
            Self::Layer => 2,
            Self::Invariant => 14,
            Self::Prop => 14,
            Self::Spec => 11,
            Self::Test => 6,
            Self::Param => 13,
            Self::Field => 8,
            Self::Binding => 13,
            Self::Solve => 13,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OriginTag {
    Given,
    Measured,
    Assumed,
    Per,
}

impl OriginTag {
    pub const fn from_ast(kind: OriginKind) -> Self {
        match kind {
            OriginKind::Given => Self::Given,
            OriginKind::Measured => Self::Measured,
            OriginKind::Assumed => Self::Assumed,
            OriginKind::Per => Self::Per,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Given => "given",
            Self::Measured => "measured",
            Self::Assumed => "assumed",
            Self::Per => "per",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProvenanceInfo {
    pub kind: OriginTag,
    pub target: String,
    pub label: Option<String>,
}

impl ProvenanceInfo {
    pub fn from_origin(origin: &Origin, label: Option<String>) -> Self {
        Self {
            kind: OriginTag::from_ast(origin.kind),
            target: fmt_origin_target(&origin.target),
            label,
        }
    }

    pub fn format_line(&self) -> String {
        match &self.label {
            Some(label) => format!("{} {} ({})", self.kind.as_str(), self.target, label),
            None => format!("{} {}", self.kind.as_str(), self.target),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SymbolEntry {
    pub name: String,
    pub kind: SymbolKind,
    pub is_pub: bool,
    pub signature: String,
    pub docs: Vec<String>,
    pub span: SymbolSpan,
    pub needs: Vec<String>,
    pub params: Vec<String>,
    pub ports: Vec<String>,
    pub provenance: Vec<ProvenanceInfo>,
    pub children: Vec<SymbolEntry>,
}

impl SymbolEntry {
    pub(crate) fn leaf(
        name: String,
        kind: SymbolKind,
        is_pub: bool,
        signature: String,
        span: SymbolSpan,
    ) -> Self {
        Self {
            name,
            kind,
            is_pub,
            signature,
            docs: Vec::new(),
            span,
            needs: Vec::new(),
            params: Vec::new(),
            ports: Vec::new(),
            provenance: Vec::new(),
            children: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SymbolIndex {
    pub uri: String,
    pub module_docs: Vec<String>,
    items: Vec<SymbolEntry>,
}

impl SymbolIndex {
    pub fn build(uri: &str, file: &File, index: &LineIndex) -> Self {
        let mut items = Vec::new();
        for item in &file.items {
            if let Some(entry) = index_item(item, index) {
                items.push(entry);
            }
        }
        Self {
            uri: uri.to_owned(),
            module_docs: file.module_docs.clone(),
            items,
        }
    }

    pub fn top_level(&self) -> &[SymbolEntry] {
        &self.items
    }

    pub fn all_flat(&self) -> Vec<&SymbolEntry> {
        let mut out = Vec::new();
        for entry in &self.items {
            collect_flat(entry, &mut out);
        }
        out
    }

    pub fn find_by_name(&self, name: &str) -> Vec<&SymbolEntry> {
        let mut out = Vec::new();
        for entry in &self.items {
            collect_by_name(entry, name, &mut out);
        }
        out
    }

    pub fn find_at(&self, line: u32, col: u32) -> Option<&SymbolEntry> {
        let pos = Position::new(line, col);
        find_innermost(&self.items, pos)
    }

    pub fn find_enclosing_part(&self, line: u32, col: u32) -> Option<&SymbolEntry> {
        let pos = Position::new(line, col);
        self.items
            .iter()
            .find(|entry| entry.kind == SymbolKind::Part && entry.span.contains_pos(pos))
    }

    pub fn find_enclosing_item(&self, line: u32, col: u32) -> Option<&SymbolEntry> {
        let pos = Position::new(line, col);
        self.items.iter().find(|entry| entry.span.contains_pos(pos))
    }

    pub fn layers(&self) -> Vec<&SymbolEntry> {
        self.items
            .iter()
            .filter(|e| e.kind == SymbolKind::Layer)
            .collect()
    }

    pub fn ports(&self) -> Vec<&SymbolEntry> {
        let mut out = Vec::new();
        for entry in &self.items {
            collect_kind(entry, SymbolKind::Port, &mut out);
        }
        out
    }
}

fn collect_flat<'a>(entry: &'a SymbolEntry, out: &mut Vec<&'a SymbolEntry>) {
    out.push(entry);
    for child in &entry.children {
        collect_flat(child, out);
    }
}

fn collect_by_name<'a>(entry: &'a SymbolEntry, name: &str, out: &mut Vec<&'a SymbolEntry>) {
    if entry.name == name {
        out.push(entry);
    }
    for child in &entry.children {
        collect_by_name(child, name, out);
    }
}

fn collect_kind<'a>(entry: &'a SymbolEntry, kind: SymbolKind, out: &mut Vec<&'a SymbolEntry>) {
    if entry.kind == kind {
        out.push(entry);
    }
    for child in &entry.children {
        collect_kind(child, kind, out);
    }
}

fn find_innermost<'a>(entries: &'a [SymbolEntry], pos: Position) -> Option<&'a SymbolEntry> {
    let mut best: Option<&'a SymbolEntry> = None;
    for entry in entries {
        if !entry.span.contains_pos(pos) {
            continue;
        }
        let candidate = find_innermost(&entry.children, pos).unwrap_or(entry);
        match best {
            Some(prev) if candidate.span.width() >= prev.span.width() => {}
            _ => best = Some(candidate),
        }
    }
    best
}
