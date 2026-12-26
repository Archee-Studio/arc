mod complete;
mod fault;
mod hover;
mod jump;
mod names;
mod paint;
mod server;
mod spot;
mod store;
mod text;
mod view;

use std::path::{Path, PathBuf};

use arc_design::{Design, Hint};
use arc_solid::Body;
use lsp_server::Connection;
use lsp_types::{CompletionItemKind, Documentation};
use serde::Serialize;

use crate::text::Lines;
use crate::view::{View, Wide};

pub use server::{Lost, serve};
pub use store::{OverlayStore, SourceStore, is_std};

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CompletionEntry {
    pub label: String,
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub documentation: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub insert_text: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct HoverEntry {
    pub start: usize,
    pub end: usize,
    pub line: usize,
    pub col: usize,
    pub markdown: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Trouble {
    pub file: String,
    pub line: usize,
    pub message: String,
    pub fix: String,
    pub note: bool,
}

#[derive(Clone, Debug)]
pub struct Host {
    pub hints: &'static [Hint],
    pub deep: fn(&Design, &[Body]) -> Vec<Trouble>,
    pub shelf: PathBuf,
}

fn kind_name(kind: Option<CompletionItemKind>) -> String {
    match kind {
        Some(CompletionItemKind::FIELD) => "field",
        Some(CompletionItemKind::FUNCTION) => "function",
        Some(CompletionItemKind::KEYWORD) => "keyword",
        Some(CompletionItemKind::MODULE) => "module",
        Some(CompletionItemKind::PROPERTY) => "property",
        Some(CompletionItemKind::STRUCT) => "part",
        Some(CompletionItemKind::UNIT) => "unit",
        Some(CompletionItemKind::VALUE) => "value",
        Some(CompletionItemKind::VARIABLE) => "var",
        Some(CompletionItemKind::FILE) => "file",
        Some(CompletionItemKind::ENUM_MEMBER) => "member",
        _ => "item",
    }
    .to_owned()
}

fn doc_text(doc: Option<Documentation>) -> Option<String> {
    match doc {
        Some(Documentation::String(text)) => Some(text),
        Some(Documentation::MarkupContent(markup)) => Some(markup.value),
        None => None,
    }
}

fn open_view(host: &Host, file: &Path) -> Result<(OverlayStore, View, String), String> {
    let abs = std::fs::canonicalize(file).unwrap_or_else(|_| file.to_path_buf());
    let root = abs
        .parent()
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf);
    let name = abs
        .file_name()
        .map(|raw| raw.to_string_lossy().into_owned())
        .ok_or_else(|| format!("invalid file path `{}`", file.display()))?;
    let text = std::fs::read_to_string(&abs)
        .map_err(|err| format!("could not read `{}`: {err}", file.display()))?;
    let mut store = OverlayStore::new(root, host.shelf.clone());
    store.insert_open(name.clone(), text.clone());
    let view = View::new(&store, &name, host.hints, Wide::Open)
        .ok_or_else(|| format!("could not load view for `{}`", file.display()))?;
    Ok((store, view, text))
}

pub fn complete_at(
    host: &Host,
    file: &Path,
    line: u32,
    col: u32,
) -> Result<Vec<CompletionEntry>, String> {
    let (store, view, text) = open_view(host, file)?;
    let lines = Lines::new(&text);
    let pos = lsp_types::Position::new(line.saturating_sub(1), col.saturating_sub(1));
    let offset = lines.offset(pos);
    let items = complete::complete(&store, &view, host.hints, offset);
    Ok(items
        .into_iter()
        .map(|item| CompletionEntry {
            label: item.label,
            kind: kind_name(item.kind),
            detail: item.detail,
            documentation: doc_text(item.documentation),
            insert_text: item.insert_text,
        })
        .collect())
}

pub fn hover_at(
    host: &Host,
    file: &Path,
    line: u32,
    col: u32,
) -> Result<Option<HoverEntry>, String> {
    let (store, view, text) = open_view(host, file)?;
    let lines = Lines::new(&text);
    let pos = lsp_types::Position::new(line.saturating_sub(1), col.saturating_sub(1));
    let offset = lines.offset(pos);
    let Some((span, markdown)) = hover::hover(&store, &view, offset) else {
        return Ok(None);
    };
    let start_pos = lines.position(span.start);
    Ok(Some(HoverEntry {
        start: span.start,
        end: span.end,
        line: usize::try_from(start_pos.line).unwrap_or(0) + 1,
        col: usize::try_from(start_pos.character).unwrap_or(0) + 1,
        markdown,
    }))
}

pub fn run(host: &Host) -> Result<(), Lost> {
    let (connection, threads) = Connection::stdio();
    let served = serve(&connection, host);
    drop(connection);
    served?;
    threads.join().map_err(Lost::from)
}
