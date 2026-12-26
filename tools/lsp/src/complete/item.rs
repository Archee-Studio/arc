use arc_design::{Parsed, deprecation_message};
use arc_syntax::Span;
use lsp_types::{
    CompletionItem, CompletionItemKind as Sort, CompletionItemTag, CompletionTextEdit, TextEdit,
};

use crate::text::Lines;

pub(super) struct Offer {
    pub(super) label: String,
    pub(super) sort: Sort,
    pub(super) detail: String,
    pub(super) note: String,
    pub(super) insert: Option<String>,
    pub(super) import: Option<String>,
}

pub(super) fn offer(label: &str, sort: Sort, detail: impl Into<String>) -> Offer {
    Offer {
        label: label.to_owned(),
        sort,
        detail: detail.into(),
        note: String::new(),
        insert: None,
        import: None,
    }
}

impl Offer {
    pub(super) fn note(self, note: &str) -> Self {
        Self {
            note: note.to_owned(),
            ..self
        }
    }

    pub(super) fn insert(self, text: String) -> Self {
        Self {
            insert: Some(text),
            ..self
        }
    }
}

fn import_anchor(parsed: &Parsed, lines: &Lines<'_>) -> (lsp_types::Range, &'static str) {
    let text = &parsed.source.text;
    let end = |from: usize| {
        let rest = text.get(from..).unwrap_or("");
        from + rest.find('\n').unwrap_or(rest.len())
    };
    let last = parsed.file.uses.last();
    let (at, gap) = last.map_or((end(0), "\n\n"), |last| (end(last.span.end), "\n"));
    let spot = lines.position(at);
    (lsp_types::Range::new(spot, spot), gap)
}

#[derive(Clone, Copy)]
pub(super) enum Scope {
    Cad,
    Other,
}

pub(super) fn finish(
    parsed: &Parsed,
    lines: &Lines<'_>,
    typed: Span,
    offset: usize,
    scope: Scope,
    offers: Vec<Offer>,
) -> Vec<CompletionItem> {
    let range = lines.range(Span {
        start: typed.start,
        end: offset.max(typed.start),
    });
    let in_cad = matches!(scope, Scope::Cad);
    let anchor = offers
        .iter()
        .any(|offer| offer.import.is_some())
        .then(|| import_anchor(parsed, lines));
    offers
        .into_iter()
        .map(|offer| {
            let new = offer.insert.unwrap_or_else(|| offer.label.clone());
            let import = offer
                .import
                .zip(anchor)
                .map(|(file, (spot, gap))| TextEdit::new(spot, format!("{gap}use {file}")));
            let dep = in_cad.then(|| deprecation_message(&offer.label)).flatten();
            let note = match (&dep, offer.note.is_empty()) {
                (Some(msg), true) => msg.clone(),
                (Some(msg), false) => format!("{msg}\n{}", offer.note),
                (None, _) => offer.note,
            };
            CompletionItem {
                filter_text: Some(offer.label.clone()),
                sort_text: import.as_ref().map(|_| format!("~{}", offer.label)),
                label: offer.label,
                kind: Some(offer.sort),
                detail: (!offer.detail.is_empty()).then_some(offer.detail),
                documentation: (!note.is_empty()).then_some(lsp_types::Documentation::String(note)),
                tags: dep.as_ref().map(|_| vec![CompletionItemTag::DEPRECATED]),
                deprecated: dep.as_ref().map(|_| true),
                text_edit: Some(CompletionTextEdit::Edit(TextEdit::new(range, new))),
                additional_text_edits: import.map(|edit| vec![edit]),
                ..CompletionItem::default()
            }
        })
        .collect()
}
