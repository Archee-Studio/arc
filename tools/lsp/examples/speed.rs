use std::collections::BTreeSet;
use std::error::Error;
use std::io::{BufReader, Write as _};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::time::{Duration, Instant};

use lsp_server::{Message, Notification, Request, RequestId};
use serde_json::{Value as Json, json};

type Done<T> = Result<T, Box<dyn Error>>;

struct Client {
    child: Child,
    to: ChildStdin,
    from: BufReader<ChildStdout>,
    uri: String,
    text: String,
    next: i32,
    version: i64,
    clean: usize,
}

impl Client {
    fn start(arc: &str, path: &str) -> Done<Self> {
        let mut child = Command::new(arc)
            .arg("lsp")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let to = child.stdin.take().ok_or("no stdin")?;
        let from = BufReader::new(child.stdout.take().ok_or("no stdout")?);
        let (folder, _) = path.rsplit_once('/').ok_or("give a full path")?;
        let mut client = Self {
            child,
            to,
            from,
            uri: format!("file://{path}"),
            text: std::fs::read_to_string(path)?,
            next: 0,
            version: 0,
            clean: 0,
        };
        let root = json!({ "rootUri": format!("file://{folder}"), "capabilities": {} });
        client.ask("initialize", root)?;
        client.tell("initialized", json!({}))?;
        let document =
            json!({ "uri": client.uri, "languageId": "arcl", "version": 0, "text": client.text });
        client.tell("textDocument/didOpen", json!({ "textDocument": document }))?;
        client.clean = client.told()?;
        Ok(client)
    }

    fn tell(&mut self, method: &str, params: Json) -> Done<()> {
        let note = Notification::new(method.to_owned(), params);
        Ok(Message::from(note).write(&mut self.to)?)
    }

    fn read(&mut self) -> Done<Message> {
        Message::read(&mut self.from)?.ok_or_else(|| "the server stopped".into())
    }

    fn told(&mut self) -> Done<usize> {
        loop {
            if let Message::Notification(note) = self.read()? {
                let found = note.params.get("diagnostics").and_then(Json::as_array);
                let version = note.params.get("version").and_then(Json::as_i64);
                if version == Some(self.version) {
                    return Ok(found.map_or(0, Vec::len));
                }
            }
        }
    }

    fn ask(&mut self, method: &str, params: Json) -> Done<Json> {
        self.next += 1;
        let id = RequestId::from(self.next);
        let request = Request::new(id.clone(), method.to_owned(), params);
        Message::from(request).write(&mut self.to)?;
        loop {
            if let Message::Response(response) = self.read()?
                && response.id == id
            {
                let shown = serde_json::to_value(response)?;
                return Ok(shown.get("result").cloned().unwrap_or(Json::Null));
            }
        }
    }

    fn place(&self, at: usize) -> Json {
        let before = self.text.get(..at).unwrap_or("");
        let line = before.rsplit('\n').next().unwrap_or("");
        json!({ "line": before.matches('\n').count(), "character": line.encode_utf16().count() })
    }

    fn at(&self, at: usize) -> Json {
        json!({ "textDocument": { "uri": self.uri }, "position": self.place(at) })
    }

    fn edit(&mut self, from: usize, to: usize, new: &str) -> Done<()> {
        self.version += 1;
        let range = json!({ "start": self.place(from), "end": self.place(to) });
        self.text.replace_range(from..to, new);
        let params = json!({
            "textDocument": { "uri": self.uri, "version": self.version },
            "contentChanges": [{ "range": range, "text": new }],
        });
        self.tell("textDocument/didChange", params)
    }
}

fn spots(text: &str) -> Vec<usize> {
    let mut out = Vec::new();
    let mut start = 0;
    for line in text.split_inclusive('\n') {
        let mut quoted = false;
        let code = !line.starts_with("use") && !line.starts_with("arc");
        let mut last = ' ';
        for (at, c) in line.char_indices() {
            quoted ^= c == '"';
            if code && !quoted && c == '.' && last.is_ascii_alphabetic() {
                let name = line.get(at + 1..).unwrap_or("");
                let size = name
                    .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                    .unwrap_or(name.len());
                out.push(start + at + 1 + size);
            }
            last = c;
        }
        start += line.len();
    }
    out
}

fn shown(name: &str, mut times: Vec<Duration>) -> Done<()> {
    times.sort();
    let at = |part: usize| {
        let index = (times.len() * part).div_ceil(100).max(1) - 1;
        times
            .get(index)
            .map_or(0.0, |time| time.as_secs_f64() * 1e3)
    };
    let (middle, high, most) = (at(50), at(95), at(100));
    let count = times.len();
    writeln!(
        std::io::stdout(),
        "  {name:<12} p50 {middle:7.2}  p95 {high:7.2}  max {most:7.2} ms  ({count} samples)"
    )?;
    Ok(())
}

fn measure(arc: &str, path: &str, rounds: usize) -> Done<()> {
    let mut client = Client::start(arc, path)?;
    let spots = spots(&client.text);
    if spots.is_empty() {
        return Err(format!("{path} reads no value of another thing").into());
    }
    writeln!(std::io::stdout(), "{path}: {} bytes", client.text.len())?;
    let mut missed = BTreeSet::new();
    let mut errors = Vec::new();
    let mut hovers = Vec::new();
    let mut completions = Vec::new();
    let mut others = [Vec::new(), Vec::new(), Vec::new()];
    for at in spots.iter().copied().cycle().take(rounds) {
        let name = client.text.get(..at).unwrap_or("");
        let dot = name.rfind('.').map_or(at, |dot| dot + 1);
        let word = client.text.get(dot..at).unwrap_or("").to_owned();

        let start = Instant::now();
        client.edit(at, at, "q")?;
        let found = client.told()?;
        errors.push(start.elapsed());
        if found <= client.clean {
            missed.insert(at);
        }

        let start = Instant::now();
        client.edit(at, at + 1, "")?;
        client.told()?;
        errors.push(start.elapsed());

        let start = Instant::now();
        client.edit(dot, at, "")?;
        let params = client.at(dot);
        let found = client.ask("textDocument/completion", params)?;
        completions.push(start.elapsed());
        if found.as_array().is_none_or(Vec::is_empty) {
            return Err("nothing to complete after a dot".into());
        }

        let start = Instant::now();
        client.edit(dot, dot, &word)?;
        let params = client.at(dot);
        let found = client.ask("textDocument/hover", params)?;
        hovers.push(start.elapsed());
        if found.is_null() {
            writeln!(std::io::stdout(), "  nothing to say about `{word}`")?;
        }

        let whole = json!({ "textDocument": { "uri": client.uri } });
        let place = client.at(dot);
        let asks = [
            ("textDocument/definition", place),
            ("textDocument/semanticTokens/full", whole.clone()),
            ("textDocument/documentSymbol", whole),
        ];
        for (times, (method, params)) in others.iter_mut().zip(asks) {
            let start = Instant::now();
            client.ask(method, params)?;
            times.push(start.elapsed());
        }
    }
    for at in &missed {
        let before = client.text.get(..*at).unwrap_or("");
        let line = before.rsplit('\n').next().unwrap_or("").trim_start();
        writeln!(
            std::io::stdout(),
            "  no error for a misspelt name, line {}: {line}",
            before.matches('\n').count() + 1
        )?;
    }
    shown("errors", errors)?;
    shown("completion", completions)?;
    shown("hover", hovers)?;
    let [jumps, colours, outlines] = others;
    shown("jump", jumps)?;
    shown("colours", colours)?;
    shown("outline", outlines)?;
    client.ask("shutdown", Json::Null)?;
    client.tell("exit", Json::Null)?;
    client.child.wait()?;
    Ok(())
}

fn main() -> Done<()> {
    let mut args = std::env::args().skip(1);
    let arc = args.next().ok_or("speed ARC FILE...")?;
    for path in args {
        measure(&arc, &path, 200)?;
    }
    Ok(())
}
