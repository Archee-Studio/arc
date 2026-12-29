use arc_compiler::lint::{RewriteError, rename_ident_tokens};
use arc_compiler::syntax::{TokenKind, lex};

use crate::lsp::doc::OpenDoc;
use crate::lsp::json::{JsonValue, obj};
use crate::lsp::server::{LspServer, error_response, extract_text_position, ok_response, range_to_json};
use crate::lsp::text::Position;

fn rename_at(doc: &OpenDoc, pos: Position, new_name: &str) -> Result<Option<String>, RewriteError> {
    let offset = doc.line_index.offset_at_clamped(pos.line, pos.col);
    let old = lex(&doc.text).into_iter().find(|tok| {
        let start = usize::try_from(tok.span.start).unwrap_or(usize::MAX);
        let end = usize::try_from(tok.span.end).unwrap_or(0);
        tok.kind == TokenKind::Ident && start <= offset && offset <= end
    });
    let Some(old) = old.map(|tok| tok.span.slice(&doc.text)) else {
        return Ok(None);
    };
    Ok(Some(rename_ident_tokens(&doc.text, old, new_name)?.rewritten))
}

impl LspServer {
    pub(super) fn handle_rename(&self, req_id: JsonValue, params: Option<&JsonValue>) -> String {
        let Some((uri, pos)) = extract_text_position(params) else {
            return error_response(req_id, -32602, "missing textDocument.uri or position");
        };
        let Some(new_name) = params.and_then(|p| p.get_str("newName")) else {
            return error_response(req_id, -32602, "missing newName");
        };
        let doc = match self.open_doc(uri) {
            Ok(doc) => doc,
            Err(err) => return error_response(req_id, -32001, &err.to_string()),
        };
        match rename_at(doc, pos, new_name) {
            Ok(Some(text)) => {
                let edit = obj(vec![
                    ("range", range_to_json(Position::new(1, 1), doc.line_index.end_position())),
                    ("newText", JsonValue::Str(text)),
                ]);
                ok_response(req_id, obj(vec![("changes", obj(vec![(uri, JsonValue::Array(vec![edit]))]))]))
            }
            Ok(None) => ok_response(req_id, JsonValue::Null),
            Err(err) => error_response(req_id, -32602, &err.to_string()),
        }
    }
}
