use std::collections::BTreeMap;

use arc_compiler::syntax::{GreenElement, GreenNode, ParseOutput, format_file, parse};
use arc_sys::io::{Diagnostic, Severity, Span as DiagSpan};

use crate::lsp::error::LspError;
use crate::lsp::symbols::SymbolIndex;
use crate::lsp::text::LineIndex;

#[derive(Debug, Clone)]
pub struct OpenDoc {
    pub uri: String,
    pub version: i64,
    pub text: String,
    pub parse: ParseOutput,
    pub green_hash: u64,
    pub content_blake3: blake3::Hash,
    pub line_index: LineIndex,
    pub symbols: SymbolIndex,
}

impl OpenDoc {
    pub fn diagnostics(&self) -> Vec<Diagnostic> {
        let mut out: Vec<Diagnostic> = self
            .parse
            .errors
            .iter()
            .map(|err| {
                let pos = self.line_index.position_at(err.span.start);
                let start = usize::try_from(err.span.start).unwrap_or(0);
                let end = usize::try_from(err.span.end).unwrap_or(start);
                Diagnostic::new(Severity::Error, "E0001", err.message.clone())
                    .with_span(DiagSpan::new(self.uri.clone(), start, end, pos.line, pos.col))
            })
            .collect();
        out.extend(crate::lsp::semantic_help::norm_ref_diagnostics(self));
        out
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DocUpdate {
    pub version: i64,
    pub semantic_changed: bool,
    pub green_hash: u64,
    pub prev_green_hash: Option<u64>,
    pub content_blake3: blake3::Hash,
    pub error_count: usize,
    pub symbol_count: usize,
}

#[derive(Debug, Default)]
pub struct DocStore {
    docs: BTreeMap<String, OpenDoc>,
}

impl DocStore {
    pub fn new() -> Self {
        Self {
            docs: BTreeMap::new(),
        }
    }

    pub fn len(&self) -> usize {
        self.docs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.docs.is_empty()
    }

    pub fn get(&self, uri: &str) -> Option<&OpenDoc> {
        self.docs.get(uri)
    }

    pub fn uris(&self) -> impl Iterator<Item = &str> {
        self.docs.keys().map(String::as_str)
    }

    pub fn open(&mut self, uri: impl Into<String>, version: i64, text: impl Into<String>) -> DocUpdate {
        let uri = uri.into();
        let text = text.into();
        let prev = self.docs.get(&uri).map(|d| (d.green_hash, d.content_blake3));
        let doc = build_doc(uri.clone(), version, text);
        let semantic_changed = match prev {
            Some((prev_g, prev_b)) => {
                prev_g != doc.green_hash || prev_b != doc.content_blake3
            }
            None => true,
        };
        let update = DocUpdate {
            version,
            semantic_changed,
            green_hash: doc.green_hash,
            prev_green_hash: prev.map(|(g, _)| g),
            content_blake3: doc.content_blake3,
            error_count: doc.parse.errors.len(),
            symbol_count: doc.symbols.top_level().len(),
        };
        self.docs.insert(uri, doc);
        update
    }

    pub fn change(&mut self, uri: &str, version: i64, text: impl Into<String>) -> Result<DocUpdate, LspError> {
        let existing = self.docs.get(uri).ok_or_else(|| LspError::DocumentNotOpen {
            uri: uri.to_owned(),
        })?;
        if version < existing.version {
            return Err(LspError::StaleVersion {
                uri: uri.to_owned(),
                current: existing.version,
                incoming: version,
            });
        }
        let prev_g = existing.green_hash;
        let prev_b = existing.content_blake3;
        let doc = build_doc(uri.to_owned(), version, text.into());
        let semantic_changed = prev_g != doc.green_hash || prev_b != doc.content_blake3;
        let update = DocUpdate {
            version,
            semantic_changed,
            green_hash: doc.green_hash,
            prev_green_hash: Some(prev_g),
            content_blake3: doc.content_blake3,
            error_count: doc.parse.errors.len(),
            symbol_count: doc.symbols.top_level().len(),
        };
        self.docs.insert(uri.to_owned(), doc);
        Ok(update)
    }

    pub fn close(&mut self, uri: &str) -> bool {
        self.docs.remove(uri).is_some()
    }

    pub fn diagnostics(&self, uri: &str) -> Result<Vec<Diagnostic>, LspError> {
        let doc = self.docs.get(uri).ok_or_else(|| LspError::DocumentNotOpen {
            uri: uri.to_owned(),
        })?;
        Ok(doc.diagnostics())
    }

    pub fn symbols(&self, uri: &str) -> Result<&SymbolIndex, LspError> {
        let doc = self.docs.get(uri).ok_or_else(|| LspError::DocumentNotOpen {
            uri: uri.to_owned(),
        })?;
        Ok(&doc.symbols)
    }

    pub fn format_document(&self, uri: &str) -> Result<String, LspError> {
        let doc = self.docs.get(uri).ok_or_else(|| LspError::DocumentNotOpen {
            uri: uri.to_owned(),
        })?;
        if !doc.parse.is_ok() {
            return Err(LspError::FormatHasSyntaxErrors {
                uri: uri.to_owned(),
                error_count: doc.parse.errors.len(),
            });
        }
        Ok(format_file(&doc.parse.file))
    }
}

fn build_doc(uri: String, version: i64, text: String) -> OpenDoc {
    let parse_out = parse(&text);
    let green_hash = parse_out.green.green_hash();
    let content_blake3 = structural_blake3_hash(&parse_out.green);
    let line_index = LineIndex::build(&text);
    let symbols = SymbolIndex::build(&uri, &parse_out.file, &line_index);
    OpenDoc {
        uri,
        version,
        text,
        parse: parse_out,
        green_hash,
        content_blake3,
        line_index,
        symbols,
    }
}

pub fn structural_blake3_hash(root: &GreenNode) -> blake3::Hash {
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"arc-lsp-green-0.1.0");
    hash_green_node(&mut hasher, root);
    hasher.finalize()
}

fn hash_green_node(hasher: &mut blake3::Hasher, node: &GreenNode) {
    hasher.update(&[0x01]);
    hasher.update(&node.kind().tag().to_le_bytes());
    let mut count: u32 = 0;
    for child in node.children() {
        match child {
            GreenElement::Node(sub) => {
                hash_green_node(hasher, sub);
                count = count.saturating_add(1);
            }
            GreenElement::Token(tok) => {
                if !tok.is_trivia() {
                    hasher.update(&[0x02]);
                    hasher.update(&tok.kind().as_u16().to_le_bytes());
                    let bytes = tok.text().as_bytes();
                    let len_u64 = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
                    hasher.update(&len_u64.to_le_bytes());
                    hasher.update(bytes);
                    count = count.saturating_add(1);
                }
            }
        }
    }
    hasher.update(&[0x03]);
    hasher.update(&count.to_le_bytes());
}
