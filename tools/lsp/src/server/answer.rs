use std::collections::HashMap;

use arc_syntax::{Span, format};
use lsp_types::{Location, Position, TextEdit, Uri};
use serde::Deserialize;
use serde_json::{Value as Json, json};

use super::Server;
use crate::jump::{self, Uses};
use crate::names::Role;
use crate::text::{Lines, slice};
use crate::{complete, hover, paint};

const UNKNOWN: i32 = -32601;
const INVALID: i32 = -32602;
const FAILED: i32 = -32803;

type Answer = Result<Json, (i32, String)>;

#[derive(Deserialize)]
struct Document {
    uri: Uri,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Whole {
    text_document: Document,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Place {
    text_document: Document,
    position: Position,
    new_name: Option<String>,
    context: Option<Context>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Context {
    include_declaration: Option<bool>,
}

#[derive(Deserialize)]
struct Query {
    query: String,
}

fn read<T: serde::de::DeserializeOwned>(params: Json) -> Result<T, (i32, String)> {
    serde_json::from_value(params).map_err(|error| (INVALID, error.to_string()))
}

impl Server<'_> {
    fn spots(&self, file: &str, spans: &[Span]) -> Option<(Uri, Vec<lsp_types::Range>)> {
        let parsed = self.store.parsed(file)?;
        let lines = Lines::new(&parsed.source.text);
        let ranges = spans.iter().map(|span| lines.range(*span)).collect();
        Some((self.store.uri(file)?, ranges))
    }

    fn located(&self, uses: &Uses, roles: &[Role]) -> Vec<Location> {
        let mut out = Vec::new();
        for (file, found) in uses {
            let kept = found.iter().filter(|(_, role)| roles.contains(role));
            let spans: Vec<Span> = kept.map(|(span, _)| *span).collect();
            if let Some((uri, ranges)) = self.spots(file, &spans) {
                out.extend(
                    ranges
                        .into_iter()
                        .map(|range| Location::new(uri.clone(), range)),
                );
            }
        }
        out
    }

    fn tidy(&mut self, uri: &Uri) -> Json {
        let Some(view) = self.view(uri).filter(|view| view.parsed.reports.is_empty()) else {
            return Json::Null;
        };
        let source = &view.parsed.source;
        let neat = format(source);
        if neat == source.text {
            return json!([]);
        }
        let whole = Span {
            start: 0,
            end: source.text.len(),
        };
        json!([TextEdit::new(
            Lines::from_starts(&source.text, &view.line_starts).range(whole),
            neat
        )])
    }

    fn placed(&mut self, method: &str, place: &Place) -> Answer {
        let Some(view) = self.view(&place.text_document.uri) else {
            return Ok(Json::Null);
        };
        let text = &view.parsed.source.text;
        let lines = Lines::from_starts(text, &view.line_starts);
        let offset = lines.offset(place.position);
        let hints = self.host.hints;
        let failed = |message: String| (FAILED, message);
        Ok(match method {
            "textDocument/hover" => {
                let found = hover::hover(&self.store, &view, offset);
                found.map_or(Json::Null, |(span, text)| {
                    json!({
                        "contents": { "kind": "markdown", "value": text.trim_end() },
                        "range": lines.range(span),
                    })
                })
            }
            "textDocument/completion" => {
                json!(complete::complete(&self.store, &view, hints, offset))
            }
            "textDocument/definition" => {
                let found = jump::definition(&self.store, &view, offset);
                let spot = found.and_then(|(_, (file, span))| {
                    let (uri, ranges) = self.spots(&file, &[span])?;
                    Some(Location::new(uri, ranges.first().copied()?))
                });
                json!(spot)
            }
            "textDocument/references" => {
                let context = place.context.as_ref();
                let made = context.and_then(|context| context.include_declaration);
                let roles: &[Role] = if made.unwrap_or(true) {
                    &[Role::Used, Role::Made]
                } else {
                    &[Role::Used]
                };
                let uses = jump::uses(&self.store, hints, &view, offset);
                json!(uses.map(|uses| self.located(&uses, roles)))
            }
            "textDocument/prepareRename" => {
                let (span, _) = jump::movable(&view, offset).map_err(failed)?;
                json!({ "range": lines.range(span), "placeholder": slice(text, span) })
            }
            _ => {
                let name = place.new_name.as_deref().unwrap_or("");
                let uses = jump::rename(&self.store, hints, &view, offset, name);
                let mut changes: HashMap<String, Vec<TextEdit>> = HashMap::new();
                for (file, found) in uses.map_err(failed)? {
                    let spans: Vec<Span> = found.into_iter().map(|(span, _)| span).collect();
                    if let Some((uri, ranges)) = self.spots(&file, &spans) {
                        let edits = ranges.into_iter();
                        let edits = edits.map(|range| TextEdit::new(range, name.to_owned()));
                        changes.insert(uri.as_str().to_owned(), edits.collect());
                    }
                }
                json!({ "changes": changes })
            }
        })
    }

    pub(super) fn answer(&mut self, method: &str, params: Json) -> Answer {
        match method {
            "shutdown" => Ok(Json::Null),
            "textDocument/hover"
            | "textDocument/completion"
            | "textDocument/definition"
            | "textDocument/references"
            | "textDocument/prepareRename"
            | "textDocument/rename" => self.placed(method, &read(params)?),
            "textDocument/documentSymbol" => {
                let whole: Whole = read(params)?;
                let view = self.view(&whole.text_document.uri);
                Ok(json!(view.map(|view| paint::outline(&self.store, &view))))
            }
            "textDocument/semanticTokens/full" => {
                let whole: Whole = read(params)?;
                let view = self.view(&whole.text_document.uri);
                Ok(json!(
                    view.map(|view| json!({ "data": paint::paint(&view) }))
                ))
            }
            "textDocument/codeAction" => Ok(self.fixes(read(params)?)),
            "textDocument/formatting" => {
                let whole: Whole = read(params)?;
                Ok(self.tidy(&whole.text_document.uri))
            }
            "workspace/symbol" => {
                let query: Query = read(params)?;
                Ok(json!(paint::parts(&self.store, &query.query)))
            }
            _ => Err((UNKNOWN, format!("`{method}` is not served"))),
        }
    }
}
