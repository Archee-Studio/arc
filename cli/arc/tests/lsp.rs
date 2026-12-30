#![expect(clippy::panic_in_result_fn, reason = "integration tests use assert macros with Result")]

use std::io::Cursor;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use arc_cli::lsp::{
    FrameError, JsonError, JsonValue, LineIndex, LspServer, Position, decode_frame, encode_frame,
    parse_json, path_of, read_exact_frame, read_frame, uri_of,
};
use arc_cli::run_cli;
use arc_sys::fs::NativeFs;

const SHAFT: &str = include_str!("data/shaft.arcl");
const HUB: &str = include_str!("data/hub.arcl");

type Outcome = Result<(), String>;

fn data() -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data"))
        .canonicalize()
        .unwrap_or_default()
}

fn quoted(text: &str) -> String {
    JsonValue::Str(text.to_owned()).to_json_string()
}

struct Editor {
    server: LspServer,
}

impl Editor {
    fn new() -> Self {
        Self { server: LspServer::new(data()) }
    }

    fn uri(file: &str) -> String {
        uri_of(&data().join(file))
    }

    fn tell(&mut self, method: &str, params: &str) -> Vec<JsonValue> {
        let raw = format!(r#"{{"jsonrpc":"2.0","method":"{method}","params":{params}}}"#);
        let _ = self.server.dispatch_message(&raw);
        let notes = self.server.take_notifications();
        notes.iter().filter_map(|one| parse_json(one).ok()).collect()
    }

    fn ask(&mut self, method: &str, params: &str) -> Result<JsonValue, String> {
        let raw = format!(r#"{{"jsonrpc":"2.0","id":1,"method":"{method}","params":{params}}}"#);
        let reply = self.server.dispatch_message(&raw).ok_or("no reply")?;
        let parsed = parse_json(&reply).map_err(|err| err.to_string())?;
        parsed.get("result").cloned().ok_or(reply)
    }

    fn open(&mut self, file: &str, text: &str) -> Vec<(i64, i64, String)> {
        let doc = format!(
            r#"{{"textDocument":{{"uri":"{}","languageId":"arcl","version":1,"text":{}}}}}"#,
            Self::uri(file),
            quoted(text)
        );
        said(&self.tell("textDocument/didOpen", &doc))
    }

    fn change(&mut self, file: &str, version: i64, text: &str) -> Vec<(i64, i64, String)> {
        let doc = format!(
            r#"{{"textDocument":{{"uri":"{}","version":{version}}},"contentChanges":[{{"text":{}}}]}}"#,
            Self::uri(file),
            quoted(text)
        );
        said(&self.tell("textDocument/didChange", &doc))
    }
}

fn said(notes: &[JsonValue]) -> Vec<(i64, i64, String)> {
    let params = notes.last().and_then(|note| note.get("params"));
    let list = params.and_then(|one| one.get("diagnostics")).and_then(JsonValue::as_array);
    let read = |one: &JsonValue| {
        let start = one.get("range")?.get("start")?;
        let code = one.get_str("code")?;
        let message = one.get_str("message")?;
        Some((start.get_i64("line")?, start.get_i64("character")?, format!("[{code}]: {message}")))
    };
    list.unwrap_or_default().iter().filter_map(read).collect()
}

fn errors(all: Vec<(i64, i64, String)>) -> Vec<(i64, i64, String)> {
    all.into_iter().filter(|(.., text)| !text.starts_with("[ARC-L")).collect()
}

#[test]
fn the_editor_says_what_check_says() -> Outcome {
    let broken = [
        SHAFT.replace("end_chamfer: 1.5 mm", "end_chamfr: 1.5 mm"),
        SHAFT.replace("length: 60 mm", "length: 60 kg"),
        SHAFT.replace("{cylinder}", "{cylindr}"),
        SHAFT.replace("join journal, nose", "join journal, nosse"),
        SHAFT.replace("join journal, nose", "join = = 3"),
        HUB.replace("shaft.{Shaft}", "shaft.{Shaftt}"),
        HUB.replace("shaft.{Shaft}", "axle.{Shaft}"),
    ];
    let folder = std::env::temp_dir().join(format!("arc-lsp-{}", std::process::id()));
    std::fs::create_dir_all(&folder).map_err(|err| err.to_string())?;
    let folder = folder.canonicalize().map_err(|err| err.to_string())?;
    let write = |name: &str, text: &str| std::fs::write(folder.join(name), text).map_err(|err| err.to_string());
    write("shaft.arcl", SHAFT)?;
    let mut editor = Editor { server: LspServer::new(folder.clone()) };
    let mut fs = NativeFs::new(folder.clone()).map_err(|err| err.to_string())?;
    let uri = uri_of(&folder.join("part.arcl"));
    for text in &broken {
        write("part.arcl", text)?;
        let doc = format!(r#"{{"textDocument":{{"uri":"{uri}","version":1,"text":{}}}}}"#, quoted(text));
        let shown = errors(said(&editor.tell("textDocument/didOpen", &doc)));
        assert!(!shown.is_empty(), "{text}");
        let printed = run_cli(&["check".to_owned(), "part.arcl".to_owned()], &mut fs).stderr;
        let mut lines: Vec<&str> = printed.lines().collect();
        let mut wanted: Vec<String> = shown
            .iter()
            .map(|(line, col, text)| format!("part.arcl:{}:{}: error{text}", line.saturating_add(1), col.saturating_add(1)))
            .collect();
        lines.sort_unstable();
        wanted.sort_unstable();
        assert_eq!(wanted, lines);
    }
    std::fs::remove_dir_all(&folder).map_err(|err| err.to_string())
}

#[test]
fn an_error_goes_when_the_text_is_right_again() {
    let mut editor = Editor::new();
    assert_eq!(errors(editor.open("shaft.arcl", SHAFT)), Vec::new());
    let wrong = SHAFT.replace("60 mm", "60 kg");
    assert_eq!(errors(editor.change("shaft.arcl", 2, &wrong)).len(), 1);
    assert_eq!(errors(editor.change("shaft.arcl", 3, SHAFT)), Vec::new());
}

#[test]
fn a_file_is_checked_against_the_open_text_of_the_files_it_uses() {
    let mut editor = Editor::new();
    let _ = editor.open("shaft.arcl", &SHAFT.replace("part Shaft(", "part Axle("));
    let shown = errors(editor.open("hub.arcl", HUB));
    assert!(shown.iter().any(|(.., text)| text.contains("`shaft` has no `Shaft`")), "{shown:?}");
    let _ = editor.change("shaft.arcl", 2, SHAFT);
    let saved = format!(r#"{{"textDocument":{{"uri":"{}"}}}}"#, Editor::uri("shaft.arcl"));
    let notes = editor.tell("textDocument/didSave", &saved);
    assert_eq!(notes.len(), 2);
    assert!(notes.iter().all(|note| errors(said(core::slice::from_ref(note))).is_empty()));
}

#[test]
fn a_file_of_500_lines_is_checked_within_the_limit() {
    let (head, body) = SHAFT.split_once('\n').unwrap_or_default();
    let mut text = head.to_owned();
    for at in 0..50 {
        let named = body.replace("Shaft", &format!("Shaft{at}"));
        text.push_str(&named.replace("shear(", &format!("shear{at}(")));
    }
    assert!(text.lines().count() >= 500, "{}", text.lines().count());
    let mut editor = Editor::new();
    assert_eq!(errors(editor.open("shaft.arcl", &text)), Vec::new());
    let limit = Duration::from_millis(if cfg!(debug_assertions) { 500 } else { 50 });
    let best = (2..12)
        .map(|version| {
            let begin = Instant::now();
            let _ = editor.change("shaft.arcl", version, &format!("{text}\n"));
            begin.elapsed()
        })
        .min();
    assert!(best.is_some_and(|took| took < limit), "{best:?}");
}

#[test]
fn a_session_answers_in_order_and_ends() -> Outcome {
    let uri = Editor::uri("shaft.arcl");
    let messages = [
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#.to_owned(),
        format!(
            r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":"{uri}","version":1,"text":{}}}}}}}"#,
            quoted(SHAFT)
        ),
        format!(r#"{{"jsonrpc":"2.0","id":2,"method":"textDocument/documentSymbol","params":{{"textDocument":{{"uri":"{uri}"}}}}}}"#),
        format!(r#"{{"jsonrpc":"2.0","id":3,"method":"textDocument/formatting","params":{{"textDocument":{{"uri":"{uri}"}}}}}}"#),
        r#"{"jsonrpc":"2.0","id":4,"method":"shutdown"}"#.to_owned(),
        r#"{"jsonrpc":"2.0","method":"exit"}"#.to_owned(),
    ];
    let inbound: Vec<u8> = messages.iter().flat_map(|one| encode_frame(one)).collect();
    let mut outbound = Vec::new();
    let mut server = LspServer::new(data());
    server.serve(&mut Cursor::new(inbound), &mut outbound).map_err(|err| err.to_string())?;
    assert!(server.is_initialized() && server.is_shutdown_requested());
    let mut reader = Cursor::new(outbound);
    let mut replies = Vec::new();
    while let Ok(Some(frame)) = read_frame(&mut reader) {
        replies.push(parse_json(&frame).map_err(|err| err.to_string())?);
    }
    let ids: Vec<Option<i64>> = replies.iter().map(|one| one.get_i64("id")).collect();
    assert_eq!(ids, [Some(1), None, Some(2), Some(3), Some(4)]);
    let result = |at: usize| replies.get(at).and_then(|one| one.get("result")).and_then(JsonValue::as_array);
    let names: Vec<&str> = result(2).unwrap_or_default().iter().filter_map(|one| one.get_str("name")).collect();
    assert_eq!(names, ["Shaft", "shear"]);
    assert_eq!(result(3).map(<[JsonValue]>::len), Some(0));
    Ok(())
}

#[test]
fn a_place_is_the_same_as_an_address_and_as_a_path() {
    let path = PathBuf::from("/machines/hộp số 2/shaft.arcl");
    let uri = uri_of(&path);
    assert!(uri.is_ascii() && !uri.contains(' '), "{uri}");
    assert_eq!(path_of(&uri), Some(path));
}

#[test]
fn a_bad_frame_or_message_is_refused() {
    let frame = |raw: &[u8]| decode_frame(raw).map(|one| one.payload);
    assert!(matches!(frame(b"Content-Length: 10\r\n\r\n{}"), Err(FrameError::IncompleteBody { .. })));
    assert!(matches!(
        frame(b"Content-Length: 2\r\nContent-Length: 2\r\n\r\n{}"),
        Err(FrameError::DuplicateContentLength)
    ));
    assert!(matches!(frame(b"Content-Type: x\r\n\r\n{}"), Err(FrameError::MissingContentLength)));
    assert!(matches!(frame(b"Content-Length: 99999999\r\n\r\n"), Err(FrameError::InvalidContentLength { .. })));
    let mut long = vec![b'X'; 70 * 1024];
    long.extend_from_slice(b": 1\r\n\r\n");
    assert!(matches!(read_frame(&mut Cursor::new(long.clone())), Err(FrameError::InvalidHeaderLine)));
    assert!(matches!(read_exact_frame(&mut Cursor::new(long)), Err(FrameError::InvalidHeaderLine)));
    let mut server = LspServer::new(data());
    for raw in ["[1,2,3]", r#"{"jsonrpc":"2.0","id":true,"method":"shutdown"}"#] {
        let reply = server.dispatch_message(raw).unwrap_or_default();
        assert!(reply.contains("-32600"), "{reply}");
    }
}

#[test]
fn numbers_and_letters_of_json_are_read_strictly() {
    for bad in ["01", "-01", "00", "00.5", "1e9999", "-1e9999"] {
        assert!(matches!(parse_json(bad), Err(JsonError::InvalidNumber { .. })), "{bad}");
    }
    assert_eq!(parse_json("-0"), Ok(JsonValue::Int(0)));
    assert_eq!(parse_json("-0.25"), Ok(JsonValue::Float(-0.25)));
    assert_eq!(parse_json(r#""\uD83D\uDE80""#), Ok(JsonValue::Str("🚀".to_owned())));
    assert!(parse_json(r#""\uDE80""#).is_err());
}

#[test]
fn a_column_counts_as_the_editor_counts() -> Outcome {
    let line = "let s = \"Đường kính ⌀20° 🚀\"; let wall = 2 mm";
    let index = LineIndex::build(line);
    let byte = line.find("wall").ok_or("no wall")?;
    let start = u32::try_from(byte).map_err(|err| err.to_string())?;
    let at = index.position_at(start);
    let units = line.get(..byte).map_or(0, |head| head.encode_utf16().count());
    assert_eq!(usize::try_from(at.col), Ok(units.saturating_add(1)));
    assert_eq!(index.offset_at(1, at.col), Some(start));
    let edit = |text: &str, from: (u32, u32), to: (u32, u32), new: &str| {
        let (from, to) = (Position::new(from.0, from.1), Position::new(to.0, to.1));
        LineIndex::build(text).apply_range_edit(text, from, to, new)
    };
    assert_eq!(edit("a\r\nb", (1, 2), (2, 1), "-").as_deref(), Some("a-b"));
    assert_eq!(edit("", (1, 1), (1, 1), "abc").as_deref(), Some("abc"));
    assert_eq!(edit("abc", (1, 3), (1, 1), "x"), None);
    Ok(())
}

fn spot(file: &str, text: &str, needle: &str) -> Result<String, String> {
    let (head, rest) = needle.split_once('|').ok_or("the needle marks the cursor with |")?;
    let byte = text.find(&format!("{head}{rest}")).ok_or("needle not found")?.saturating_add(head.len());
    let at = LineIndex::build(text).position_at(u32::try_from(byte).map_err(|err| err.to_string())?);
    let (line, character) = at.to_lsp();
    Ok(format!(
        r#""textDocument":{{"uri":"{}"}},"position":{{"line":{line},"character":{character}}}"#,
        Editor::uri(file)
    ))
}

fn offered(text: &str, needle: &str) -> Result<Vec<String>, String> {
    let mut editor = Editor::new();
    let _ = editor.open("part.arcl", text);
    let list = editor.ask("textDocument/completion", &format!("{{{}}}", spot("part.arcl", text, needle)?))?;
    let all = list.as_array().unwrap_or_default();
    Ok(all.iter().filter_map(|one| one.get_str("label")).map(str::to_owned).collect())
}

#[test]
fn completion_offers_what_fits_at_the_cursor() -> Outcome {
    let text = |body: &str| {
        format!("use std.mcad.shape.{{cylinder}}\nuse std.mcad.fasteners.bolt.{{bolt}}\nuse shaft.{{Shaft}}\n\npub part Pin(d: Length = 8 mm) {{\n    body = cylinder(d: d, length: 9 mm)\n    {body}\n}}\n")
    };
    let cases = [
        ("tip = cylinder(d: 3 mm, |)", vec!["length", "start_chamfer"], vec!["d", "join"]),
        ("tip = Shaft(|", vec!["seat", "hub_seat"], vec!["join"]),
        ("tip = Shaft(hub|", vec!["hub_seat"], vec!["seat"]),
        ("tip = bolt(size: |", vec![".M8"], vec!["length"]),
        ("join tip on body.|", vec!["start", "end", "side", "length"], vec!["join"]),
        ("join tip in body.end {\n        centred = true\n        |\n    }", vec!["at", "r", "count"], vec!["centred", "body"]),
        ("axle = Shaft()\n    require axle.|", vec!["seat", "nose"], vec!["bore"]),
        ("wide = |", vec!["body", "d", "cylinder", "Shaft", "if"], vec!["length"]),
    ];
    for (body, has, lacks) in cases {
        let marked = text(body);
        let labels = offered(&marked.replace('|', ""), body)?;
        for one in has {
            assert!(labels.iter().any(|label| label == one), "{body}: no `{one}` in {labels:?}");
        }
        for one in lacks {
            assert!(!labels.iter().any(|label| label == one), "{body}: `{one}` in {labels:?}");
        }
    }
    assert!(offered("use std.mcad.\n", "use std.mcad.|")?.contains(&"shape".to_owned()));
    assert!(offered("use std.mcad.shape.{cyl", "use std.mcad.shape.{cyl|")?.contains(&"cylinder".to_owned()));
    assert!(offered("use \n", "use |")?.contains(&"shaft".to_owned()));
    Ok(())
}

#[test]
fn hover_tells_inputs_and_citations() -> Outcome {
    let mut editor = Editor::new();
    let text = HUB.replace("40 mm)", "40 mm per \"ISO 286-2:2010#4.1\")");
    let _ = editor.open("hub.arcl", &text);
    for (needle, wanted) in [
        ("let shaft = Sh|aft", "- `hub_seat: Length = 40 mm`"),
        ("bo|re: bore", "bore: Length"),
        ("shaft.hub_s|eat", "hub_seat: Length = 40 mm"),
        ("ISO 286|-2", "edition: 2010"),
    ] {
        let found = editor.ask("textDocument/hover", &format!("{{{}}}", spot("hub.arcl", &text, needle)?))?;
        let told = found.get("contents").and_then(|one| one.get_str("value")).unwrap_or_default();
        assert!(told.contains(wanted), "{needle}: {told}");
    }
    Ok(())
}

fn placed(one: &JsonValue) -> Option<(String, i64, i64)> {
    let start = one.get("range")?.get("start")?;
    let file = one.get_str("uri")?.rsplit('/').next()?.to_owned();
    Some((file, start.get_i64("line")?.saturating_add(1), start.get_i64("character")?.saturating_add(1)))
}

#[test]
fn a_name_is_followed_to_its_declaration_and_to_every_use() -> Outcome {
    let mut editor = Editor::new();
    let _ = editor.open("hub.arcl", HUB);
    let go = editor.ask("textDocument/definition", &format!("{{{}}}", spot("hub.arcl", HUB, "let shaft = Sh|aft")?))?;
    assert_eq!(placed(&go), Some(("shaft.arcl".to_owned(), 4, 10)));
    let go = editor.ask("textDocument/definition", &format!("{{{}}}", spot("hub.arcl", HUB, "shaft.hub_s|eat")?))?;
    assert_eq!(placed(&go), Some(("shaft.arcl".to_owned(), 4, 38)));

    let find = |editor: &mut Editor, needle: &str| -> Result<Vec<String>, String> {
        let context = r#""context":{"includeDeclaration":true}"#;
        let found = editor.ask("textDocument/references", &format!("{{{},{context}}}", spot("hub.arcl", HUB, needle)?))?;
        let all = found.as_array().unwrap_or_default().iter().filter_map(placed);
        Ok(all.map(|(file, line, _)| format!("{file}:{line}")).collect())
    };
    assert_eq!(find(&mut editor, "let shaft = Sh|aft")?, ["hub.arcl:1", "hub.arcl:11", "shaft.arcl:4"]);
    assert_eq!(find(&mut editor, "shaft.hub_s|eat")?, ["hub.arcl:13", "shaft.arcl:4", "shaft.arcl:6"]);
    assert_eq!(find(&mut editor, "let sh|aft")?, ["hub.arcl:11", "hub.arcl:13"]);
    assert_eq!(find(&mut editor, "hub.bo|re")?, ["hub.arcl:6", "hub.arcl:7", "hub.arcl:13"]);

    let rename = |new: &str| Ok::<_, String>(format!("{{{},\"newName\":\"{new}\"}}", spot("hub.arcl", HUB, "shaft.hub_s|eat")?));
    let edits = editor.ask("textDocument/rename", &rename("nose_d")?)?.to_json_string();
    assert_eq!(edits.matches("\"nose_d\"").count(), 3, "{edits}");
    assert!(editor.ask("textDocument/rename", &rename("join")?).is_err());
    let std = format!("{{{},\"newName\":\"pipe\"}}", spot("hub.arcl", HUB, "tu|be(")?);
    assert!(editor.ask("textDocument/rename", &std).is_err());
    Ok(())
}
