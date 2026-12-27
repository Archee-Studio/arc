use std::collections::BTreeMap;
use std::path::Path;
use std::thread::JoinHandle;
use std::time::Duration;

use arc::host;
use lsp_server::{Connection, Message, Notification, Request, RequestId, Response};
use serde_json::{Value as Json, json};
use tempfile::TempDir;

const PATIENCE: Duration = Duration::from_secs(120);

pub(crate) struct Talk {
    client: Connection,
    server: Option<JoinHandle<()>>,
    folder: TempDir,
    texts: BTreeMap<String, String>,
    versions: BTreeMap<String, i64>,
    faults: Vec<(String, i64, Vec<Json>)>,
    next: i32,
}

impl Talk {
    pub(crate) fn new(files: &[(&str, &str)]) -> Self {
        let folder = tempfile::tempdir().unwrap();
        for (name, text) in files {
            std::fs::write(folder.path().join(name), text).unwrap();
        }
        let (server, client) = Connection::memory();
        let mut host = host();
        host.shelf = folder.path().join(".shelf/std");
        let server = std::thread::spawn(move || arc::lsp(&server, &host).unwrap());
        let mut talk = Self {
            client,
            server: Some(server),
            folder,
            texts: BTreeMap::new(),
            versions: BTreeMap::new(),
            faults: Vec::new(),
            next: 0,
        };
        let root = talk.uri("");
        let found = talk.call("initialize", json!({ "rootUri": root, "capabilities": {} }));
        assert_eq!(found["capabilities"]["hoverProvider"], true);
        talk.tell("initialized", json!({}));
        talk
    }

    fn uri(&self, name: &str) -> String {
        let path = self.folder.path().join(name);
        let path: &Path = &path;
        let path = path.to_str().unwrap().replace('\\', "/");
        let root = if path.starts_with('/') { "" } else { "/" };
        format!("file://{root}{}", path.trim_end_matches('/'))
    }

    fn tell(&self, method: &str, params: Json) {
        let note = Notification::new(method.to_owned(), params);
        self.client.sender.send(note.into()).unwrap();
    }

    fn send(&mut self, method: &str, params: Json) -> RequestId {
        self.next += 1;
        let id = RequestId::from(self.next);
        let request = Request::new(id.clone(), method.to_owned(), params);
        self.client.sender.send(request.into()).unwrap();
        id
    }

    fn next(&mut self) -> Option<Response> {
        match self.client.receiver.recv_timeout(PATIENCE).unwrap() {
            Message::Response(response) => Some(response),
            Message::Notification(note) => {
                let uri = note.params["uri"].as_str().unwrap().to_owned();
                let found = note.params["diagnostics"].as_array().unwrap().clone();
                let version = note.params["version"].as_i64().unwrap_or(0);
                self.faults.push((uri, version, found));
                None
            }
            Message::Request(_) => None,
        }
    }

    fn reply(&mut self, method: &str, params: Json) -> Response {
        let id = self.send(method, params);
        loop {
            if let Some(response) = self.next() {
                assert_eq!(response.id, id);
                return response;
            }
        }
    }

    fn call(&mut self, method: &str, params: Json) -> Json {
        let response = self.reply(method, params);
        let shown = serde_json::to_value(&response).unwrap();
        assert!(shown.get("error").is_none(), "{method}: {shown}");
        shown.get("result").cloned().unwrap_or(Json::Null)
    }

    pub(crate) fn faults(&mut self, name: &str) -> Vec<Json> {
        let uri = self.uri(name);
        loop {
            let version = self.versions[name];
            self.faults
                .retain(|(own, at, _)| *own != uri || *at == version);
            if let Some(at) = self.faults.iter().position(|(own, ..)| *own == uri) {
                return self.faults.remove(at).2;
            }
            assert!(self.next().is_none());
        }
    }

    pub(crate) fn open(&mut self, name: &str, text: &str) {
        self.texts.insert(name.to_owned(), text.to_owned());
        self.versions.insert(name.to_owned(), 1);
        let document =
            json!({ "uri": self.uri(name), "languageId": "arcl", "version": 1, "text": text });
        self.tell("textDocument/didOpen", json!({ "textDocument": document }));
    }

    fn change(&mut self, name: &str, change: Json) {
        let version = self.versions[name] + 1;
        self.versions.insert(name.to_owned(), version);
        let document = json!({ "uri": self.uri(name), "version": version });
        let params = json!({ "textDocument": document, "contentChanges": [change] });
        self.tell("textDocument/didChange", params);
    }

    pub(crate) fn set(&mut self, name: &str, text: &str) {
        self.texts.insert(name.to_owned(), text.to_owned());
        self.change(name, json!({ "text": text }));
    }

    pub(crate) fn edit(&mut self, name: &str, from: &str, to: &str) {
        let start = self.place(name, from, 0);
        let end = self.place(name, from, from.len());
        let text = self.texts[name].replacen(from, to, 1);
        self.texts.insert(name.to_owned(), text);
        self.change(
            name,
            json!({ "range": { "start": start, "end": end }, "text": to }),
        );
    }

    pub(crate) fn save(&self, name: &str) {
        let document = json!({ "uri": self.uri(name) });
        self.tell("textDocument/didSave", json!({ "textDocument": document }));
    }

    fn place(&self, name: &str, needle: &str, more: usize) -> Json {
        let text = &self.texts[name];
        let at = text.find(needle).unwrap_or_else(|| panic!("no {needle}")) + more;
        let before = &text[..at];
        let start = before.rfind('\n').map_or(0, |at| at + 1);
        json!({
            "line": before.matches('\n').count(),
            "character": before[start..].encode_utf16().count(),
        })
    }

    pub(crate) fn after(&self, name: &str, needle: &str) -> Json {
        self.place(name, needle, needle.len())
    }

    fn with(&self, name: &str, position: Json, more: Json) -> Json {
        let mut params = more;
        params["textDocument"] = json!({ "uri": self.uri(name) });
        params["position"] = position;
        params
    }

    pub(crate) fn at(&mut self, method: &str, name: &str, position: Json, more: Json) -> Json {
        let params = self.with(name, position, more);
        self.call(method, params)
    }

    pub(crate) fn ask(&mut self, method: &str, name: &str, needle: &str, more: Json) -> Json {
        let position = self.place(name, needle, 0);
        self.at(method, name, position, more)
    }

    pub(crate) fn whole(&mut self, method: &str, name: &str) -> Json {
        let document = json!({ "uri": self.uri(name) });
        self.call(method, json!({ "textDocument": document }))
    }

    pub(crate) fn hover(&mut self, name: &str, needle: &str) -> String {
        let found = self.ask("textDocument/hover", name, needle, json!({}));
        found["contents"]["value"].as_str().unwrap_or("").to_owned()
    }

    pub(crate) fn refused(&mut self, name: &str, needle: &str, new: &str) -> String {
        let position = self.place(name, needle, 0);
        let params = self.with(name, position, json!({ "newName": new }));
        let response = self.reply("textDocument/rename", params);
        let shown = serde_json::to_value(&response).unwrap();
        shown["error"]["message"].as_str().unwrap().to_owned()
    }

    pub(crate) fn cancelled(&mut self, name: &str, count: usize) -> usize {
        let position = self.place(name, "stem", 0);
        let params = self.with(name, position, json!({}));
        let hover = |id: usize| json!({ "id": id, "method": "textDocument/hover", "params": params.clone() });
        let mut sent = Vec::new();
        for id in 0..count {
            let id = 1000 + id;
            sent.push(serde_json::from_value::<Request>(hover(id)).unwrap());
        }
        for request in &sent {
            self.client.sender.send(request.clone().into()).unwrap();
            self.tell("$/cancelRequest", json!({ "id": request.id }));
        }
        let mut answered = 0;
        while answered < count {
            answered += usize::from(self.next().is_some());
        }
        answered
    }
}

impl Drop for Talk {
    fn drop(&mut self) {
        if std::thread::panicking() {
            return;
        }
        self.call("shutdown", Json::Null);
        self.tell("exit", Json::Null);
        self.server.take().unwrap().join().unwrap();
    }
}
