mod answer;
mod fix;

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::PathBuf;
use std::rc::Rc;

use arc_design::{Design, Parsed, PartMemo};
use arc_solid::Body;
use crossbeam_channel::{Receiver, Sender, select, unbounded};
use lsp_server::{Connection, Message, Notification, Request, RequestId, Response};
use lsp_types::{
    Diagnostic, DidChangeTextDocumentParams, DidCloseTextDocumentParams, DidOpenTextDocumentParams,
    DidSaveTextDocumentParams, PublishDiagnosticsParams, Uri,
};
use serde_json::{Value as Json, json};

use crate::fault::{self, Faults};
use crate::store::{Store, path_of};
use crate::text::Lines;
use crate::view::{View, Wide, ruled};
use crate::{Host, Trouble, paint};

const CANCELLED: i32 = -32800;

#[derive(Debug)]
pub struct Lost(String);

impl std::fmt::Display for Lost {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "the editor went away: {}", self.0)
    }
}

impl std::error::Error for Lost {}

macro_rules! lost {
    ($($from:ty),* $(,)?) => {
        $(impl From<$from> for Lost {
            fn from(error: $from) -> Self {
                Self(error.to_string())
            }
        })*
    };
}

lost!(
    std::io::Error,
    serde_json::Error,
    lsp_server::ProtocolError,
    crossbeam_channel::RecvError,
    crossbeam_channel::SendError<Message>,
);

struct Job {
    name: String,
    ticket: u64,
    design: Design,
    bodies: Vec<Body>,
}

type Done = (String, u64, Vec<Trouble>);
type Told = (Option<i32>, Vec<Diagnostic>);

struct Server<'c> {
    connection: &'c Connection,
    host: &'c Host,
    store: Store,
    views: BTreeMap<String, Rc<View>>,
    sent: BTreeMap<String, Told>,
    versions: BTreeMap<String, i32>,
    deep: BTreeMap<String, Vec<Trouble>>,
    tickets: BTreeMap<String, u64>,
    memo: PartMemo,
    solids: Option<Design>,
    jobs: Sender<Job>,
    dirty: BTreeSet<String>,
    closed: BTreeSet<String>,
    dirty_all: bool,
}

fn abilities() -> Json {
    json!({
        "capabilities": {
            "positionEncoding": "utf-16",
            "textDocumentSync": { "openClose": true, "change": 2, "save": true },
            "hoverProvider": true,
            "codeActionProvider": { "codeActionKinds": ["quickfix"] },
            "definitionProvider": true,
            "referencesProvider": true,
            "renameProvider": { "prepareProvider": true },
            "completionProvider": { "triggerCharacters": [".", "\"", "/", ":"] },
            "documentSymbolProvider": true,
            "workspaceSymbolProvider": true,
            "documentFormattingProvider": true,
            "semanticTokensProvider": {
                "legend": { "tokenTypes": paint::COLOURS, "tokenModifiers": ["declaration"] },
                "full": true,
            },
        },
        "serverInfo": { "name": "arc", "version": arc_syntax::VERSION },
    })
}

fn folder(params: &Json) -> Option<PathBuf> {
    let first = params.pointer("/workspaceFolders/0/uri");
    let uri = first.or_else(|| params.get("rootUri"))?.as_str()?;
    path_of(&uri.parse::<Uri>().ok()?)
}

fn worker(jobs: &Receiver<Job>, done: &Sender<Done>, deep: fn(&Design, &[Body]) -> Vec<Trouble>) {
    while let Ok(mut job) = jobs.recv() {
        let mut waiting: BTreeMap<String, Job> = BTreeMap::new();
        for next in jobs.try_iter() {
            waiting.insert(next.name.clone(), next);
        }
        loop {
            if !waiting.contains_key(&job.name) {
                let troubles = deep(&job.design, &job.bodies);
                if done.send((job.name, job.ticket, troubles)).is_err() {
                    return;
                }
            }
            let Some((_, next)) = waiting.pop_first() else {
                break;
            };
            job = next;
        }
    }
}

fn read<T: serde::de::DeserializeOwned>(note: Notification) -> Option<T> {
    serde_json::from_value(note.params).ok()
}

impl Server<'_> {
    fn view(&mut self, uri: &Uri) -> Option<Rc<View>> {
        let name = self.store.name(uri)?;
        self.named(&name)
    }

    fn named(&mut self, name: &str) -> Option<Rc<View>> {
        if let Some(view) = self.views.get(name) {
            return Some(Rc::clone(view));
        }
        let view = Rc::new(View::new_with_memo(
            &self.store,
            name,
            self.host.hints,
            Wide::Open,
            &mut self.memo,
        )?);
        if self.store.open.contains_key(name) {
            self.views.insert(name.to_owned(), Rc::clone(&view));
        }
        Some(view)
    }

    fn forget(&mut self, name: &str) {
        let mut queue = VecDeque::new();
        let mut affected = BTreeSet::new();
        queue.push_back(name.to_owned());
        affected.insert(name.to_owned());
        while let Some(target) = queue.pop_front() {
            for (own, view) in &self.views {
                if !affected.contains(own) && (ruled(own) || view.asked.contains(&target)) {
                    affected.insert(own.clone());
                    queue.push_back(own.clone());
                }
            }
        }
        for own in &affected {
            self.views.remove(own);
            self.deep.remove(own);
            *self.tickets.entry(own.clone()).or_default() += 1;
            if self.store.open.contains_key(own) && !crate::store::is_std(own) {
                self.dirty.insert(own.clone());
            }
        }
    }

    fn change(&mut self, params: DidChangeTextDocumentParams) {
        let Some(name) = self.store.name(&params.text_document.uri) else {
            return;
        };
        let Some(open) = self.store.open.get(&name) else {
            return;
        };
        let mut text = open.source.text.clone();
        for change in params.content_changes {
            match change.range {
                None => text = change.text,
                Some(range) => {
                    let lines = Lines::new(&text);
                    let (from, to) = (lines.offset(range.start), lines.offset(range.end));
                    text.replace_range(from..to.max(from), &change.text);
                }
            }
        }
        self.store
            .open
            .insert(name.clone(), Parsed::new(&name, text));
        self.versions
            .insert(name.clone(), params.text_document.version);
        self.forget(&name);
    }

    fn save(&mut self, name: &str) {
        let Some(view) = self.named(name) else { return };
        if let Some((design, bodies)) = &view.survey.design {
            let job = Job {
                name: name.to_owned(),
                ticket: self.tickets.get(name).copied().unwrap_or_default(),
                design: design.clone(),
                bodies: bodies.clone(),
            };
            drop(self.jobs.send(job));
        }
    }

    fn note(&mut self, note: Notification) {
        match note.method.as_str() {
            "textDocument/didOpen" => {
                let Some(params) = read::<DidOpenTextDocumentParams>(note) else {
                    return;
                };
                let document = params.text_document;
                if let Some(name) = self.store.name(&document.uri) {
                    let parsed = Parsed::new(&name, document.text);
                    self.store.open.insert(name.clone(), parsed);
                    self.versions.insert(name.clone(), document.version);
                    self.forget(&name);
                }
            }
            "textDocument/didChange" => {
                if let Some(params) = read(note) {
                    self.change(params);
                }
            }
            "textDocument/didClose" => {
                let Some(params) = read::<DidCloseTextDocumentParams>(note) else {
                    return;
                };
                if let Some(name) = self.store.name(&params.text_document.uri) {
                    self.store.open.remove(&name);
                    self.versions.remove(&name);
                    self.dirty.remove(&name);
                    self.closed.insert(name.clone());
                    self.forget(&name);
                }
            }
            "textDocument/didSave" => {
                let Some(params) = read::<DidSaveTextDocumentParams>(note) else {
                    return;
                };
                if let Some(name) = self.store.name(&params.text_document.uri) {
                    self.save(&name);
                }
            }
            "workspace/didChangeWatchedFiles" => {
                self.views.clear();
                let tracked: Vec<String> = self
                    .tickets
                    .keys()
                    .chain(self.deep.keys())
                    .cloned()
                    .collect();
                for own in tracked {
                    *self.tickets.entry(own).or_default() += 1;
                }
                self.deep.clear();
                self.dirty_all = true;
            }
            _ => {}
        }
    }

    fn faults(&mut self, targets: &BTreeSet<String>) -> Faults {
        let has_rule = targets.iter().any(|name| ruled(name));
        let open_targets: Vec<String> = targets
            .iter()
            .filter(|name| !crate::store::is_std(name) && self.store.open.contains_key(*name))
            .cloned()
            .collect();
        let views: Vec<(String, Rc<View>)> = open_targets
            .into_iter()
            .filter_map(|name| Some((name.clone(), self.named(&name)?)))
            .collect();
        let extra_designs: Vec<Rc<View>> = if has_rule {
            let names: Vec<String> = self
                .store
                .open
                .keys()
                .filter(|name| {
                    !crate::store::is_std(name) && !ruled(name) && !targets.contains(*name)
                })
                .cloned()
                .collect();
            names
                .into_iter()
                .filter_map(|name| self.named(&name))
                .collect()
        } else {
            Vec::new()
        };
        let designs: Vec<&Design> = views
            .iter()
            .map(|(_, view)| view)
            .chain(extra_designs.iter())
            .filter_map(|view| view.survey.design.as_ref())
            .map(|(design, _)| design)
            .collect();
        let mut out = Faults::new();
        for (name, view) in &views {
            out.entry(name.clone()).or_default();
            if ruled(name) {
                fault::rules(view, &designs, self.solids.as_ref(), &mut out);
            } else {
                fault::design(&self.store, view, self.host.hints, &mut out);
            }
        }
        for name in targets {
            if let Some(troubles) = self.deep.get(name) {
                fault::deep(&self.store, troubles, &mut out);
            }
        }
        out.retain(|name, _| !crate::store::is_std(name));
        out
    }

    fn publish(&mut self) -> Result<(), Lost> {
        let targets: BTreeSet<String> = if self.dirty_all {
            self.dirty_all = false;
            self.dirty.clear();
            self.store
                .open
                .keys()
                .filter(|name| !crate::store::is_std(name))
                .cloned()
                .collect()
        } else {
            std::mem::take(&mut self.dirty)
        };
        let closed = std::mem::take(&mut self.closed);
        let faults = self.faults(&targets);
        let mut news = Vec::new();
        for (name, diags) in faults {
            let version = self.versions.get(&name).copied();
            let told = (version, diags);
            if self.sent.get(&name) != Some(&told) {
                news.push((name.clone(), told.clone()));
                self.sent.insert(name, told);
            }
        }
        for name in closed {
            if self.sent.remove(&name).is_some() {
                news.push((name, (None, Vec::new())));
            }
        }
        for name in self
            .sent
            .keys()
            .filter(|name| !self.store.open.contains_key(*name))
            .cloned()
            .collect::<Vec<_>>()
        {
            self.sent.remove(&name);
            news.push((name, (None, Vec::new())));
        }
        for (name, (version, faults)) in news {
            let Some(uri) = self.store.uri(&name) else {
                continue;
            };
            let params = PublishDiagnosticsParams::new(uri, faults, version);
            let method = "textDocument/publishDiagnostics".to_owned();
            let note = Notification::new(method, params);
            self.connection.sender.send(note.into())?;
        }
        Ok(())
    }

    fn ask(&mut self, request: Request) -> Response {
        let Request { id, method, params } = request;
        match self.answer(&method, params) {
            Ok(found) => Response::new_ok(id, found),
            Err((code, message)) => Response::new_err(id, code, message),
        }
    }
}

fn dropped(queue: &VecDeque<Message>) -> Vec<RequestId> {
    let notes = queue.iter().filter_map(|message| match message {
        Message::Notification(note) if note.method == "$/cancelRequest" => {
            serde_json::from_value(note.params.get("id")?.clone()).ok()
        }
        _ => None,
    });
    notes.collect()
}

fn watch(params: &Json) -> Option<Request> {
    let able = params.pointer("/capabilities/workspace/didChangeWatchedFiles/dynamicRegistration");
    (able == Some(&Json::Bool(true))).then(|| {
        let registrations = json!({ "registrations": [{
            "id": "files",
            "method": "workspace/didChangeWatchedFiles",
            "registerOptions": { "watchers": [{ "globPattern": "**/*.{arcl,arql}" }] },
        }] });
        Request::new(
            RequestId::from("files".to_owned()),
            "client/registerCapability".to_owned(),
            registrations,
        )
    })
}

pub fn serve(connection: &Connection, host: &Host) -> Result<(), Lost> {
    let (id, params) = connection.initialize_start()?;
    connection.initialize_finish(id, abilities())?;
    if let Some(request) = watch(&params) {
        connection.sender.send(request.into())?;
    }
    let root = folder(&params).or_else(|| std::env::current_dir().ok());
    let (jobs, waiting) = unbounded();
    let (done, results) = unbounded();
    let deep = host.deep;
    std::thread::spawn(move || worker(&waiting, &done, deep));
    let mut server = Server {
        connection,
        host,
        store: Store::new(root.unwrap_or_default(), host.shelf.clone()),
        views: BTreeMap::new(),
        sent: BTreeMap::new(),
        versions: BTreeMap::new(),
        deep: BTreeMap::new(),
        tickets: BTreeMap::new(),
        memo: PartMemo::new(),
        solids: fault::solids(),
        jobs,
        dirty: BTreeSet::new(),
        closed: BTreeSet::new(),
        dirty_all: false,
    };
    let mut queue: VecDeque<Message> = VecDeque::new();
    loop {
        queue.extend(connection.receiver.try_iter());
        let Some(message) = queue.pop_front() else {
            if server.dirty_all || !server.dirty.is_empty() || !server.closed.is_empty() {
                server.publish()?;
                continue;
            }
            select! {
                recv(connection.receiver) -> message => queue.push_back(message?),
                recv(results) -> found => {
                    let (name, ticket, troubles) = found?;
                    if server.tickets.get(&name).copied().unwrap_or_default() == ticket {
                        server.deep.insert(name.clone(), troubles);
                        server.dirty.insert(name);
                    }
                }
            }
            continue;
        };
        match message {
            Message::Request(request) => {
                let response = if dropped(&queue).contains(&request.id) {
                    Response::new_err(request.id, CANCELLED, "cancelled".to_owned())
                } else {
                    server.ask(request)
                };
                connection.sender.send(response.into())?;
            }
            Message::Notification(note) if note.method == "exit" => return Ok(()),
            Message::Notification(note) => server.note(note),
            Message::Response(_) => {}
        }
    }
}
