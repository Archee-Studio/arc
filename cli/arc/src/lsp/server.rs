use std::io::{BufRead, Write};
use std::path::PathBuf;

use arc_sys::io::{Diagnostic, Severity};

use crate::lsp::complete::{CompletionItem, complete};
use crate::lsp::desk::{path_of, uri_of};
use crate::lsp::doc::{DocStore, OpenDoc};
use crate::lsp::error::{FrameError, LspError};
use crate::lsp::framing::{read_frame, write_frame};
use crate::lsp::hover::{HoverInfo, hover};
use crate::lsp::json::{JsonValue, obj, parse_json};
use crate::lsp::symbols::SymbolEntry;
use crate::lsp::text::{LineIndex, Position, SymbolSpan};
use crate::lsp::uses::{Use, definition};

const PROTOCOL_VERSION: &str = "0.1.0";

#[derive(Debug)]
pub struct LspServer {
    docs: DocStore,
    initialized: bool,
    shutdown_requested: bool,
    exit_received: bool,
    pending_notifications: Vec<String>,
}

impl LspServer {
    #[must_use]
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self {
            docs: DocStore::new(root),
            initialized: false,
            shutdown_requested: false,
            exit_received: false,
            pending_notifications: Vec::new(),
        }
    }

    pub fn docs(&self) -> &DocStore {
        &self.docs
    }

    pub fn docs_mut(&mut self) -> &mut DocStore {
        &mut self.docs
    }

    pub const fn is_initialized(&self) -> bool {
        self.initialized
    }

    pub const fn is_shutdown_requested(&self) -> bool {
        self.shutdown_requested
    }

    fn hover_at(&self, uri: &str, at: Position) -> Result<Option<JsonValue>, LspError> {
        let doc = self.open_doc(uri)?;
        let found = hover(&self.docs.desk(doc), doc, doc.line_index.offset_at_clamped(at.line, at.col));
        Ok(found.map(|info| hover_to_json(&info, SymbolSpan::from_syntax(info.span, &doc.line_index))))
    }

    fn complete_at(&self, uri: &str, at: Position) -> Result<Vec<CompletionItem>, LspError> {
        let doc = self.open_doc(uri)?;
        Ok(complete(&self.docs.desk(doc), doc, doc.line_index.offset_at_clamped(at.line, at.col)))
    }

    fn definition_at(&self, uri: &str, at: Position) -> Result<Option<Use>, LspError> {
        let doc = self.open_doc(uri)?;
        Ok(definition(&self.docs.desk(doc), doc, doc.line_index.offset_at_clamped(at.line, at.col)))
    }

    pub(super) fn open_doc(&self, uri: &str) -> Result<&crate::lsp::doc::OpenDoc, LspError> {
        self.docs.known(uri)
    }

    pub fn format_document(&self, uri: &str) -> Result<String, LspError> {
        self.docs.format_document(uri)
    }

    pub fn take_notifications(&mut self) -> Vec<String> {
        std::mem::take(&mut self.pending_notifications)
    }

    pub fn dispatch_message(&mut self, raw_json: &str) -> Option<String> {
        let msg = match parse_json(raw_json) {
            Ok(v) => v,
            Err(err) => {
                return Some(error_response(
                    JsonValue::Null,
                    -32700,
                    &err.to_string(),
                ));
            }
        };
        if !matches!(msg, JsonValue::Object(_)) {
            return Some(error_response(
                JsonValue::Null,
                -32600,
                "JSON-RPC message must be an object",
            ));
        }
        let id = match msg.get("id") {
            Some(raw_id @ (JsonValue::Int(_) | JsonValue::Str(_) | JsonValue::Null)) => {
                Some(raw_id.clone())
            }
            Some(_) => {
                return Some(error_response(
                    JsonValue::Null,
                    -32600,
                    "JSON-RPC id must be string, integer, or null",
                ));
            }
            None => None,
        };
        let Some(method) = msg.get_str("method") else {
            return id.map(|req_id| error_response(req_id, -32600, "missing method"));
        };
        let params = msg.get("params");

        match (method, id) {
            ("initialize", Some(req_id)) => {
                self.initialized = true;
                if let Some(root) = root_of(params) {
                    self.docs.set_root(root);
                }
                Some(ok_response(req_id, initialize_result()))
            }
            ("initialized", None) => {
                self.initialized = true;
                None
            }
            ("textDocument/didOpen", None) => {
                self.handle_did_open(params);
                None
            }
            ("textDocument/didChange", None) => {
                self.handle_did_change(params);
                None
            }
            ("textDocument/didClose", None) => {
                self.handle_did_close(params);
                None
            }
            ("textDocument/didSave", None) => {
                let uris: Vec<String> = self.docs.uris().map(str::to_owned).collect();
                uris.iter().for_each(|uri| self.publish(uri));
                None
            }
            ("textDocument/documentSymbol", Some(req_id)) => {
                Some(self.handle_document_symbol(req_id, params))
            }
            ("textDocument/hover", Some(req_id)) => Some(self.handle_hover(req_id, params)),
            ("textDocument/definition", Some(req_id)) => {
                Some(self.handle_definition(req_id, params))
            }
            ("textDocument/completion", Some(req_id)) => {
                Some(self.handle_completion(req_id, params))
            }
            ("textDocument/references", Some(req_id)) => Some(self.handle_references(req_id, params)),
            ("textDocument/rename", Some(req_id)) => Some(self.handle_rename(req_id, params)),
            ("textDocument/formatting", Some(req_id)) => {
                Some(self.handle_formatting(req_id, params))
            }
            ("shutdown", Some(req_id)) => {
                self.shutdown_requested = true;
                Some(ok_response(req_id, JsonValue::Null))
            }
            ("exit", None) => {
                self.exit_received = true;
                None
            }
            (unknown, Some(req_id)) => Some(error_response(
                req_id,
                -32601,
                &format!("method not found: {unknown}"),
            )),
            (_, None) => None,
        }
    }

    pub fn serve<R: BufRead, W: Write>(
        &mut self,
        reader: &mut R,
        writer: &mut W,
    ) -> Result<(), FrameError> {
        while let Some(frame) = read_frame(reader)? {
            if let Some(reply) = self.dispatch_message(&frame) {
                write_frame(writer, &reply)?;
            }
            for note in self.take_notifications() {
                write_frame(writer, &note)?;
            }
            if self.exit_received {
                break;
            }
        }
        Ok(())
    }

    fn handle_did_open(&mut self, params: Option<&JsonValue>) {
        let Some(td) = params.and_then(|p| p.get("textDocument")) else {
            return;
        };
        let Some(uri) = td.get_str("uri") else {
            return;
        };
        let version = td.get_i64("version").unwrap_or(0);
        let text = td.get_str("text").unwrap_or("");
        self.docs.open(uri, version, text);
        self.publish(uri);
    }

    fn publish(&mut self, uri: &str) {
        if let Ok(diags) = self.docs.diagnostics(uri) {
            let note = publish_diagnostics_json(uri, &diags, self.docs.get(uri));
            self.pending_notifications.push(note);
        }
    }

    fn handle_did_change(&mut self, params: Option<&JsonValue>) {
        let Some(p) = params else {
            return;
        };
        let Some(td) = p.get("textDocument") else {
            return;
        };
        let Some(uri) = td.get_str("uri") else {
            return;
        };
        let version = td.get_i64("version").unwrap_or(0);
        let Some(changes) = p.get("contentChanges").and_then(JsonValue::as_array) else {
            return;
        };
        let Some(initial) = self.docs.get(uri).map(|d| d.text.clone()) else {
            return;
        };
        let Some(next_text) = apply_content_changes(&initial, changes) else {
            return;
        };
        if self.docs.change(uri, version, next_text).is_ok() {
            self.publish(uri);
        }
    }

    fn handle_did_close(&mut self, params: Option<&JsonValue>) {
        let Some(uri) = params
            .and_then(|p| p.get("textDocument"))
            .and_then(|td| td.get_str("uri"))
        else {
            return;
        };
        if self.docs.close(uri) {
            self.pending_notifications
                .push(publish_diagnostics_json(uri, &[], None));
        }
    }

    fn handle_document_symbol(&self, req_id: JsonValue, params: Option<&JsonValue>) -> String {
        let Some(uri) = params
            .and_then(|p| p.get("textDocument"))
            .and_then(|td| td.get_str("uri"))
        else {
            return error_response(req_id, -32602, "missing textDocument.uri");
        };
        match self.open_doc(uri) {
            Ok(doc) => {
                let syms = doc
                    .symbols
                    .top_level()
                    .iter()
                    .map(symbol_to_json)
                    .collect();
                ok_response(req_id, JsonValue::Array(syms))
            }
            Err(err) => error_response(req_id, -32001, &err.to_string()),
        }
    }

    fn handle_hover(&self, req_id: JsonValue, params: Option<&JsonValue>) -> String {
        let Some((uri, pos)) = extract_text_position(params) else {
            return error_response(req_id, -32602, "missing textDocument.uri or position");
        };
        match self.hover_at(uri, pos) {
            Ok(Some(info)) => ok_response(req_id, info),
            Ok(None) => ok_response(req_id, JsonValue::Null),
            Err(err) => error_response(req_id, -32001, &err.to_string()),
        }
    }

    fn handle_definition(&self, req_id: JsonValue, params: Option<&JsonValue>) -> String {
        let Some((uri, pos)) = extract_text_position(params) else {
            return error_response(req_id, -32602, "missing textDocument.uri or position");
        };
        match self.definition_at(uri, pos) {
            Ok(Some(loc)) => ok_response(req_id, obj(vec![("uri", JsonValue::Str(uri_of(&loc.file))), ("range", span_to_json(loc.span))])),
            Ok(None) => ok_response(req_id, JsonValue::Null),
            Err(err) => error_response(req_id, -32001, &err.to_string()),
        }
    }

    fn handle_completion(&self, req_id: JsonValue, params: Option<&JsonValue>) -> String {
        let Some((uri, pos)) = extract_text_position(params) else {
            return error_response(req_id, -32602, "missing textDocument.uri or position");
        };
        match self.complete_at(uri, pos) {
            Ok(items) => {
                let list = items
                    .iter()
                    .map(|item| {
                        obj(vec![
                            ("label", JsonValue::Str(item.label.clone())),
                            ("kind", JsonValue::Int(i64::from(item.kind.lsp_code()))),
                            ("detail", JsonValue::Str(item.detail.clone())),
                        ])
                    })
                    .collect();
                ok_response(req_id, JsonValue::Array(list))
            }
            Err(err) => error_response(req_id, -32001, &err.to_string()),
        }
    }

    fn handle_formatting(&self, req_id: JsonValue, params: Option<&JsonValue>) -> String {
        let Some(uri) = params
            .and_then(|p| p.get("textDocument"))
            .and_then(|td| td.get_str("uri"))
        else {
            return error_response(req_id, -32602, "missing textDocument.uri");
        };
        let Some(doc) = self.docs.get(uri) else {
            return error_response(
                req_id,
                -32001,
                &LspError::DocumentNotOpen {
                    uri: uri.to_owned(),
                }
                .to_string(),
            );
        };
        match self.format_document(uri) {
            Ok(formatted) if formatted == doc.text => {
                ok_response(req_id, JsonValue::Array(Vec::new()))
            }
            Ok(formatted) => {
                let end = doc.line_index.end_position();
                let edit = obj(vec![
                    ("range", range_to_json(Position::new(1, 1), end)),
                    ("newText", JsonValue::Str(formatted)),
                ]);
                ok_response(req_id, JsonValue::Array(vec![edit]))
            }
            Err(err) => error_response(req_id, -32002, &err.to_string()),
        }
    }
}

fn root_of(params: Option<&JsonValue>) -> Option<PathBuf> {
    let params = params?;
    let folders = params.get("workspaceFolders").and_then(JsonValue::as_array);
    let folder = folders.and_then(|all| all.first()).and_then(|one| one.get_str("uri"));
    path_of(folder.or_else(|| params.get_str("rootUri"))?)
}

fn initialize_result() -> JsonValue {
    let caps = obj(vec![
        (
            "textDocumentSync",
            obj(vec![
                ("openClose", JsonValue::Bool(true)),
                ("change", JsonValue::Int(1)),
                ("save", JsonValue::Bool(true)),
            ]),
        ),
        ("documentSymbolProvider", JsonValue::Bool(true)),
        ("hoverProvider", JsonValue::Bool(true)),
        ("definitionProvider", JsonValue::Bool(true)),
        ("referencesProvider", JsonValue::Bool(true)),
        (
            "completionProvider",
            obj(vec![(
                "triggerCharacters",
                JsonValue::Array(vec![
                    JsonValue::Str(".".to_owned()),
                    JsonValue::Str("(".to_owned()),
                ]),
            )]),
        ),
        ("documentFormattingProvider", JsonValue::Bool(true)),
        ("renameProvider", JsonValue::Bool(true)),
    ]);
    let info = obj(vec![
        ("name", JsonValue::Str("arc-lsp".to_owned())),
        ("version", JsonValue::Str(PROTOCOL_VERSION.to_owned())),
    ]);
    obj(vec![("capabilities", caps), ("serverInfo", info)])
}

fn apply_content_changes(initial: &str, changes: &[JsonValue]) -> Option<String> {
    if changes.is_empty() {
        return None;
    }
    let mut text = initial.to_owned();
    for change in changes {
        let new_text = change.get_str("text")?;
        if let Some(range) = change.get("range") {
            let start = extract_lsp_pos(range.get("start")?)?;
            let end = extract_lsp_pos(range.get("end")?)?;
            let index = LineIndex::build(&text);
            text = index.apply_range_edit(&text, start, end, new_text)?;
        } else {
            text = new_text.to_owned();
        }
    }
    Some(text)
}

fn extract_lsp_pos(val: &JsonValue) -> Option<Position> {
    let line = val.get_u32("line")?;
    let character = val.get_u32("character")?;
    Some(Position::from_lsp(line, character))
}

pub(super) fn extract_text_position(params: Option<&JsonValue>) -> Option<(&str, Position)> {
    let p = params?;
    let uri = p.get("textDocument")?.get_str("uri")?;
    let pos = extract_lsp_pos(p.get("position")?)?;
    Some((uri, pos))
}

fn pos_to_json(pos: Position) -> JsonValue {
    let (line, character) = pos.to_lsp();
    obj(vec![
        ("line", JsonValue::Int(i64::from(line))),
        ("character", JsonValue::Int(i64::from(character))),
    ])
}

pub(super) fn range_to_json(start: Position, end: Position) -> JsonValue {
    obj(vec![
        ("start", pos_to_json(start)),
        ("end", pos_to_json(end)),
    ])
}

pub(super) fn span_to_json(span: SymbolSpan) -> JsonValue {
    range_to_json(
        Position::new(span.line, span.col),
        Position::new(span.end_line, span.end_col),
    )
}

fn symbol_to_json(entry: &SymbolEntry) -> JsonValue {
    let range = span_to_json(entry.span);
    let children = entry.children.iter().map(symbol_to_json).collect();
    obj(vec![
        ("name", JsonValue::Str(entry.name.clone())),
        ("detail", JsonValue::Str(entry.signature.clone())),
        ("kind", JsonValue::Int(i64::from(entry.kind.lsp_code()))),
        ("range", range.clone()),
        ("selectionRange", range),
        ("children", JsonValue::Array(children)),
    ])
}

fn hover_to_json(info: &HoverInfo, span: SymbolSpan) -> JsonValue {
    obj(vec![
        (
            "contents",
            obj(vec![
                ("kind", JsonValue::Str("markdown".to_owned())),
                ("value", JsonValue::Str(info.markdown.clone())),
            ]),
        ),
        ("range", span_to_json(span)),
    ])
}

fn publish_diagnostics_json(uri: &str, diags: &[Diagnostic], doc: Option<&OpenDoc>) -> String {
    let items = diags
        .iter()
        .map(|d| {
            let range = match d.span.as_ref() {
                Some(s) => {
                    let start = Position::new(s.line, s.col);
                    let end = match doc {
                        Some(open_doc) if s.end > s.start => {
                            let end_u32 = u32::try_from(s.end).unwrap_or(u32::MAX);
                            open_doc.line_index.position_at(end_u32)
                        }
                        _ => start,
                    };
                    range_to_json(start, end)
                }
                None => {
                    let pos = Position::new(1, 1);
                    range_to_json(pos, pos)
                }
            };
            let sev = match d.severity {
                Severity::Error => 1,
                Severity::Warning => 2,
                Severity::Note => 3,
                Severity::Help => 4,
            };
            obj(vec![
                ("range", range),
                ("severity", JsonValue::Int(sev)),
                ("code", JsonValue::Str(d.code.clone())),
                ("source", JsonValue::Str("arc".to_owned())),
                ("message", JsonValue::Str(d.message.clone())),
            ])
        })
        .collect();
    obj(vec![
        ("jsonrpc", JsonValue::Str("2.0".to_owned())),
        (
            "method",
            JsonValue::Str("textDocument/publishDiagnostics".to_owned()),
        ),
        (
            "params",
            obj(vec![
                ("uri", JsonValue::Str(uri.to_owned())),
                ("diagnostics", JsonValue::Array(items)),
            ]),
        ),
    ])
    .to_json_string()
}

pub(super) fn ok_response(id: JsonValue, result: JsonValue) -> String {
    obj(vec![
        ("jsonrpc", JsonValue::Str("2.0".to_owned())),
        ("id", id),
        ("result", result),
    ])
    .to_json_string()
}

pub(super) fn error_response(id: JsonValue, code: i64, message: &str) -> String {
    obj(vec![
        ("jsonrpc", JsonValue::Str("2.0".to_owned())),
        ("id", id),
        (
            "error",
            obj(vec![
                ("code", JsonValue::Int(code)),
                ("message", JsonValue::Str(message.to_owned())),
            ]),
        ),
    ])
    .to_json_string()
}
