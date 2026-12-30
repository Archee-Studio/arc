use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use arc_compiler::lint::{LintConfig, lint_named_file};
use arc_compiler::syntax::{ParseOutput, Span, format_file, parse};
use arc_sys::io::{Diagnostic, Severity, Span as DiagSpan};

use crate::cmd::verdict::{Verdict, code_of, verdict};
use crate::lsp::desk::{Desk, Place};
use crate::lsp::error::LspError;
use crate::lsp::symbols::SymbolIndex;
use crate::lsp::text::LineIndex;

#[derive(Debug, Clone)]
pub struct OpenDoc {
    pub uri: String,
    pub place: Place,
    pub version: i64,
    pub text: String,
    pub parse: ParseOutput,
    pub line_index: LineIndex,
    pub symbols: SymbolIndex,
}

impl OpenDoc {
    fn new(uri: &str, root: &Path, version: i64, text: String) -> Self {
        let parse = parse(&text);
        let line_index = LineIndex::build(&text);
        Self {
            uri: uri.to_owned(),
            place: Place::of(uri, root),
            version,
            symbols: SymbolIndex::build(uri, &parse.file, &line_index),
            parse,
            line_index,
            text,
        }
    }

    fn error(&self, code: &str, message: String, span: Option<Span>) -> Diagnostic {
        let span = span.unwrap_or(Span::EMPTY);
        let pos = self.line_index.position_at(span.start);
        let start = usize::try_from(span.start).unwrap_or(0);
        let end = usize::try_from(span.end).unwrap_or(start);
        Diagnostic::new(Severity::Error, code, message)
            .with_span(DiagSpan::new(self.place.path.clone(), start, end, pos.line, pos.col))
    }
}

#[derive(Debug)]
pub struct DocStore {
    docs: BTreeMap<String, OpenDoc>,
    root: PathBuf,
}

impl DocStore {
    #[must_use]
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self {
            docs: BTreeMap::new(),
            root: root.into(),
        }
    }

    pub fn set_root(&mut self, root: PathBuf) {
        for doc in self.docs.values_mut() {
            doc.place = Place::of(&doc.uri, &root);
        }
        self.root = root;
    }

    #[must_use]
    pub fn get(&self, uri: &str) -> Option<&OpenDoc> {
        self.docs.get(uri)
    }

    pub fn uris(&self) -> impl Iterator<Item = &str> {
        self.docs.keys().map(String::as_str)
    }

    pub(crate) fn desk<'a>(&'a self, doc: &'a OpenDoc) -> Desk<'a> {
        Desk::new(&self.docs, &doc.place.folder)
    }

    pub fn open(&mut self, uri: &str, version: i64, text: impl Into<String>) {
        let doc = OpenDoc::new(uri, &self.root, version, text.into());
        let _ = self.docs.insert(uri.to_owned(), doc);
    }

    pub fn change(&mut self, uri: &str, version: i64, text: impl Into<String>) -> Result<(), LspError> {
        let current = self.known(uri)?.version;
        if version < current {
            return Err(LspError::StaleVersion {
                uri: uri.to_owned(),
                current,
                incoming: version,
            });
        }
        self.open(uri, version, text);
        Ok(())
    }

    pub fn close(&mut self, uri: &str) -> bool {
        self.docs.remove(uri).is_some()
    }

    pub fn known(&self, uri: &str) -> Result<&OpenDoc, LspError> {
        self.docs.get(uri).ok_or_else(|| LspError::DocumentNotOpen { uri: uri.to_owned() })
    }

    pub fn diagnostics(&self, uri: &str) -> Result<Vec<Diagnostic>, LspError> {
        let doc = self.known(uri)?;
        let path = doc.place.path.as_str();
        let report = lint_named_file(path, &doc.text, &LintConfig::new());
        let mut out: Vec<Diagnostic> = report.findings.into_iter().map(|one| one.diagnostic).collect();
        match verdict(&self.desk(doc), path, &doc.text, &[]) {
            Verdict::Unread(errors) => {
                out.extend(errors.into_iter().map(|one| doc.error("PARSE", one.message, Some(one.span))));
            }
            Verdict::Refused(found) => {
                out.extend(found.iter().map(|one| doc.error(code_of(one), one.to_string(), one.span())));
            }
            Verdict::Passed { .. } => {}
        }
        Ok(out)
    }

    pub fn format_document(&self, uri: &str) -> Result<String, LspError> {
        let doc = self.known(uri)?;
        if !doc.parse.is_ok() {
            return Err(LspError::FormatHasSyntaxErrors {
                uri: uri.to_owned(),
                error_count: doc.parse.errors.len(),
            });
        }
        Ok(format_file(&doc.parse.file))
    }
}
