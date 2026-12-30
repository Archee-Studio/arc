use std::collections::BTreeMap;

use crate::lsp::json::{JsonValue, obj};
use crate::lsp::server::{LspServer, error_response, extract_text_position, ok_response, span_to_json};
use crate::lsp::uri_of;
use crate::lsp::uses::{Use, is_name, target_at, uses};

fn places(all: &[Use]) -> Vec<JsonValue> {
    let place = |one: &Use| obj(vec![("uri", JsonValue::Str(uri_of(&one.file))), ("range", span_to_json(one.span))]);
    all.iter().map(place).collect()
}

impl LspServer {
    pub(super) fn handle_references(&self, req_id: JsonValue, params: Option<&JsonValue>) -> String {
        let Some((uri, pos)) = extract_text_position(params) else {
            return error_response(req_id, -32602, "missing textDocument.uri or position");
        };
        let doc = match self.open_doc(uri) {
            Ok(doc) => doc,
            Err(err) => return error_response(req_id, -32001, &err.to_string()),
        };
        let context = params.and_then(|one| one.get("context")).and_then(|one| one.get("includeDeclaration"));
        let whole = !matches!(context, Some(JsonValue::Bool(false)));
        let desk = self.docs().desk(doc);
        let target = target_at(&desk, doc, doc.line_index.offset_at_clamped(pos.line, pos.col));
        let mut found = target.map_or_else(Vec::new, |target| uses(&desk, doc, &target));
        found.retain(|one| whole || !one.declares);
        ok_response(req_id, JsonValue::Array(places(&found)))
    }

    pub(super) fn handle_rename(&self, req_id: JsonValue, params: Option<&JsonValue>) -> String {
        let Some((uri, pos)) = extract_text_position(params) else {
            return error_response(req_id, -32602, "missing textDocument.uri or position");
        };
        let Some(name) = params.and_then(|p| p.get_str("newName")) else {
            return error_response(req_id, -32602, "missing newName");
        };
        if !is_name(name) {
            return error_response(req_id, -32602, &format!("`{name}` cannot be a name"));
        }
        let doc = match self.open_doc(uri) {
            Ok(doc) => doc,
            Err(err) => return error_response(req_id, -32001, &err.to_string()),
        };
        let desk = self.docs().desk(doc);
        let Some(target) = target_at(&desk, doc, doc.line_index.offset_at_clamped(pos.line, pos.col)) else {
            return ok_response(req_id, JsonValue::Null);
        };
        let found = uses(&desk, doc, &target);
        if !found.iter().any(|one| one.declares) {
            return error_response(req_id, -32602, "this name comes from outside the open folder");
        }
        let mut edits: BTreeMap<String, Vec<JsonValue>> = BTreeMap::new();
        for one in &found {
            let edit = obj(vec![("range", span_to_json(one.span)), ("newText", JsonValue::Str(name.to_owned()))]);
            edits.entry(uri_of(&one.file)).or_default().push(edit);
        }
        let changes = edits.iter().map(|(uri, all)| (uri.as_str(), JsonValue::Array(all.clone()))).collect();
        ok_response(req_id, obj(vec![("changes", obj(changes))]))
    }
}
