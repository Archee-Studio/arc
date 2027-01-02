#![expect(clippy::panic_in_result_fn, reason = "integration tests use assert macros with Result")]

use std::path::PathBuf;

use arc_cli::mcp::{
    INVALID_PARAMS, INVALID_REQUEST, JsonVal, METHOD_NOT_FOUND, McpServer, PARSE_ERROR,
    encode_canonical, parse_json,
};
use arc_cli::run_cli;
use arc_sys::fs::{Fs, NativeFs};

type Outcome = Result<(), String>;

struct Bench {
    folder: PathBuf,
    server: McpServer,
}

impl Bench {
    fn new(name: &str) -> Result<Self, String> {
        let folder = std::env::temp_dir().join(format!("arc-mcp-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&folder).map_err(|err| err.to_string())?;
        let bench = Self {
            server: McpServer::with_builtins_in(folder.clone()).map_err(|err| err.to_string())?,
            folder,
        };
        bench.write("shaft.arcl", include_str!("data/shaft.arcl"))?;
        bench.write("hub.arcl", include_str!("data/hub.arcl"))?;
        Ok(bench)
    }

    fn write(&self, file: &str, text: &str) -> Outcome {
        std::fs::write(self.folder.join(file), text).map_err(|err| err.to_string())
    }

    fn call(&self, tool: &str, given: &str) -> Result<JsonVal, String> {
        let raw = format!(
            r#"{{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{{"name":"{tool}","arguments":{given}}}}}"#
        );
        let reply = self.server.handle_json(&raw).ok_or("no reply")?;
        let parsed = parse_json(&reply).map_err(|err| err.to_string())?;
        parsed.get("result").cloned().ok_or(reply)
    }

    fn command(&self, words: &[&str]) -> Result<String, String> {
        let mut fs = NativeFs::new(&self.folder).map_err(|err| err.to_string())?;
        let words: Vec<String> = words.iter().map(|one| (*one).to_owned()).collect();
        Ok(run_cli(&words, &mut fs).stdout)
    }
}

impl Drop for Bench {
    fn drop(&mut self) {
        let _removed = std::fs::remove_dir_all(&self.folder);
    }
}

fn text(result: &JsonVal) -> &str {
    let first = result.get_arr("content").and_then(<[JsonVal]>::first);
    first.and_then(|one| one.get_str("text")).unwrap_or_default()
}

#[test]
fn a_tool_answers_as_its_command_does() -> Outcome {
    let bench = Bench::new("same")?;
    bench.write("bad.arcl", &include_str!("data/shaft.arcl").replace("d: seat", "dia: seat"))?;
    let cases = [
        ("check", r#"{"path":["hub.arcl"]}"#, vec!["check", "hub.arcl", "--json"], false),
        ("check", r#"{"path":["bad.arcl"]}"#, vec!["check", "bad.arcl", "--json"], true),
        ("test", r#"{"path":["hub.arcl"],"seed":7}"#, vec!["test", "hub.arcl", "--seed", "7", "--json"], false),
        ("show", r#"{"name":"cylinder"}"#, vec!["show", "cylinder", "--json"], false),
        ("find", r#"{"path":["hub.arcl"],"kind":"part"}"#, vec!["--json", "find", "--kind=part", "--", "hub.arcl"], false),
    ];
    for (tool, given, words, fails) in cases {
        let result = bench.call(tool, given)?;
        assert_eq!(text(&result), bench.command(&words)?, "{tool}");
        assert_eq!(result.get_bool("isError"), Some(fails), "{tool}");
        assert_eq!(result.get("structuredContent").and_then(|one| one.get_bool("ok")), Some(!fails), "{tool}");
    }
    let shown = bench.call("show", r#"{"name":"cylinder"}"#)?;
    assert!(text(&shown).contains("start_chamfer: Length = 0 mm"), "{}", text(&shown));
    Ok(())
}

#[test]
fn a_build_returns_the_picture() -> Outcome {
    let bench = Bench::new("picture")?;
    let result = bench.call("build", r#"{"path":["shaft.arcl"],"out-dir":"out"}"#)?;
    assert_eq!(result.get_bool("isError"), Some(false), "{}", text(&result));
    let picture = result.get_arr("content").and_then(|all| all.get(1));
    assert_eq!(picture.and_then(|one| one.get_str("mimeType")), Some("image/png"));
    let data = picture.and_then(|one| one.get_str("data")).unwrap_or_default();
    assert!(data.starts_with("iVBORw0KGgo"));
    let fs = NativeFs::new(&bench.folder).map_err(|err| err.to_string())?;
    let bytes = fs.read("out/shaft.png").map_err(|err| err.to_string())?;
    assert_eq!(data.len(), bytes.len().div_ceil(3).saturating_mul(4));
    Ok(())
}

#[test]
fn check_with_fix_alone_formats_the_file() -> Outcome {
    let bench = Bench::new("fix")?;
    let messy = include_str!("data/shaft.arcl").replace("    journal", "  journal");
    bench.write("shaft.arcl", &messy)?;
    let given = |dry: bool| format!(r#"{{"path":["shaft.arcl"],"fix":true,"dry-run":{dry}}}"#);
    let read = || std::fs::read_to_string(bench.folder.join("shaft.arcl")).map_err(|err| err.to_string());
    let _ = bench.call("check", &given(true))?;
    assert_eq!(read()?, messy);
    let _ = bench.call("check", &given(false))?;
    assert_eq!(read()?, include_str!("data/shaft.arcl"));
    Ok(())
}

#[test]
fn the_list_names_each_tool_and_its_inputs() -> Outcome {
    let server = McpServer::with_builtins().map_err(|err| err.to_string())?;
    let raw = r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#;
    let reply = parse_json(&server.handle_json(raw).unwrap_or_default()).map_err(|err| err.to_string())?;
    let tools = reply.get("result").and_then(|one| one.get_arr("tools")).unwrap_or_default();
    for name in ["show", "find", "check", "edit", "build", "diff", "run", "test"] {
        let tool = tools.iter().find(|one| one.get_str("name") == Some(name)).ok_or(name)?;
        let inputs = tool.get("inputSchema").and_then(|one| one.get("properties")).and_then(JsonVal::as_obj);
        assert!(inputs.is_some_and(|all| all.values().all(|one| one.get_str("description").is_some())));
    }
    Ok(())
}

#[test]
fn a_bad_message_gets_the_code_of_its_fault() {
    let server = McpServer::with_builtins().unwrap_or_default();
    let cases = [
        ("{not json", PARSE_ERROR),
        (r#"{"jsonrpc":"2.0","method":"ping","method":"tools/list","id":8}"#, PARSE_ERROR),
        (r#"{"jsonrpc":"1.0","id":2,"method":"ping"}"#, INVALID_REQUEST),
        ("[1,2,3]", INVALID_REQUEST),
        (r#"{"jsonrpc":"2.0","id":true,"method":"ping"}"#, INVALID_REQUEST),
        (r#"{"jsonrpc":"2.0","id":3,"method":"arc/bogus"}"#, METHOD_NOT_FOUND),
        (r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"arc_missing"}}"#, INVALID_PARAMS),
        (r#"{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{}}"#, INVALID_PARAMS),
        (r#"{"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"check","arguments":[]}}"#, INVALID_PARAMS),
        (r#"{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"check","arguments":{"file":"a"}}}"#, INVALID_PARAMS),
        (r#"{"jsonrpc":"2.0","id":8,"method":"tools/call","params":{"name":"check","arguments":{"fix":"yes"}}}"#, INVALID_PARAMS),
    ];
    for (raw, code) in cases {
        let reply = parse_json(&server.handle_json(raw).unwrap_or_default()).unwrap_or(JsonVal::Null);
        assert_eq!(reply.get("error").and_then(|one| one.get_i64("code")), Some(code), "{raw}");
    }
    assert!(server.handle_json(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#).is_none());
}

#[test]
fn json_is_written_in_one_form() {
    let parsed = parse_json(r#"{"z":1,"a":"line\n\t\"ok\"\u0007\uD83D\uDE80","n":-0.0,"f":3.5}"#);
    let written = parsed.and_then(|one| encode_canonical(&one));
    assert_eq!(written, Ok(r#"{"a":"line\n\t\"ok\"\u0007🚀","f":3.5,"n":0,"z":1}"#.to_owned()));
    assert!(parse_json(&("[".repeat(70) + &"]".repeat(70))).is_err());
}
