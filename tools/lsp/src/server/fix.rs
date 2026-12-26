use arc_design::{Parsed, Rewrite, deprecated_cad_hint};
use arc_syntax::ExprKind;
use lsp_types::{CodeActionKind, CodeActionParams, Uri};
use serde_json::{Value as Json, json};

use super::Server;
use crate::{fault::cad_fields, store::is_std, text::Lines};

fn fixes_in(parsed: &Parsed, uri: &Uri, version: i32, params: &CodeActionParams) -> Json {
    if !parsed.reports.is_empty() {
        return json!([]);
    }
    let lines = Lines::new(&parsed.source.text);
    let mut fixes = Vec::new();
    for fields in cad_fields(parsed) {
        for field in fields {
            let from = &field.name.text;
            let Some((_, into, _, rewrite)) = deprecated_cad_hint(from) else {
                continue;
            };
            if !matches!(rewrite, Rewrite::RenameKey)
                && !matches!(
                    (rewrite, &field.value.kind),
                    (Rewrite::WrapListWithKind(_), ExprKind::Flag(false))
                )
            {
                continue;
            }
            let range = lines.range(field.name.span);
            let selection = params.range;
            let overlaps = if selection.start == selection.end {
                range.start <= selection.start && selection.start < range.end
            } else {
                range.start < selection.end && selection.start < range.end
            };
            if !overlaps
                || fields.iter().any(|other| {
                    other.name.text == into
                        || (other.name.text == *from && other.name.span != field.name.span)
                })
            {
                continue;
            }
            fixes.push(json!({
                "title": format!("Replace cad.{from} with cad.{into}"),
                "kind": CodeActionKind::QUICKFIX,
                "edit": { "documentChanges": [{
                    "textDocument": { "uri": uri, "version": version },
                    "edits": [{ "range": range, "newText": into }]
                }] }
            }));
        }
    }
    Json::Array(fixes)
}

impl Server<'_> {
    pub(super) fn fixes(&self, params: CodeActionParams) -> Json {
        if params
            .context
            .only
            .as_ref()
            .is_some_and(|kinds| !kinds.contains(&CodeActionKind::QUICKFIX))
        {
            return json!([]);
        }
        let uri = params.text_document.uri.clone();
        let Some(name) = self.store.name(&uri).filter(|name| !is_std(name)) else {
            return json!([]);
        };
        let (Some(parsed), Some(version)) = (self.store.open.get(&name), self.versions.get(&name))
        else {
            return json!([]);
        };
        fixes_in(parsed, &uri, *version, &params)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lsp_types::{
        CodeActionContext, PartialResultParams, Position, Range, TextDocumentIdentifier,
        WorkDoneProgressParams,
    };

    #[test]
    fn quickfix_skips_oil_true_and_offers_oil_false() {
        let src_true = "arc 0.2.0\npart p {\n  cad = { oil = true }\n}\n";
        let src_false = "arc 0.2.0\npart p {\n  cad = { oil = false }\n}\n";
        let uri: Uri = "file:///test.arcl"
            .parse()
            .unwrap_or_else(|_| unreachable!());
        let params = CodeActionParams {
            text_document: TextDocumentIdentifier { uri: uri.clone() },
            range: Range::new(Position::new(2, 10), Position::new(2, 12)),
            context: CodeActionContext::default(),
            work_done_progress_params: WorkDoneProgressParams::default(),
            partial_result_params: PartialResultParams::default(),
        };
        let parsed_true = Parsed::new("test.arcl", src_true);
        assert_eq!(fixes_in(&parsed_true, &uri, 1, &params), json!([]));

        let parsed_false = Parsed::new("test.arcl", src_false);
        assert_eq!(
            fixes_in(&parsed_false, &uri, 1, &params)
                .as_array()
                .map(Vec::len),
            Some(1)
        );
    }
}
