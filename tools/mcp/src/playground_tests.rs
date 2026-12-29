use std::env;
use std::fs;
use std::path::PathBuf;
use std::process;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::error::INVALID_PARAMS;
use crate::json::JsonVal;
use crate::json_encode::encode_canonical;
use crate::json_parse::parse_json;
use crate::protocol::McpServer;

static TEST_DIR_SEQ: AtomicU64 = AtomicU64::new(0);

struct TempWorkspace {
    root: PathBuf,
}

impl TempWorkspace {
    fn new(label: &str) -> Self {
        let seq = TEST_DIR_SEQ.fetch_add(1, Ordering::Relaxed);
        let pid = process::id();
        let root = env::temp_dir().join(format!("arc_mcp_pg_{label}_{pid}_{seq}"));
        let created = fs::create_dir_all(&root);
        assert!(created.is_ok());
        Self { root }
    }
}

impl Drop for TempWorkspace {
    fn drop(&mut self) {
        if let Err(_err) = fs::remove_dir_all(&self.root) {}
    }
}

fn make_server(ws: &TempWorkspace) -> McpServer {
    let built = McpServer::with_builtins_in(ws.root.clone());
    assert!(built.is_ok());
    built.unwrap_or_default()
}

fn call_tool(server: &McpServer, id: i64, name: &str, args: JsonVal) -> JsonVal {
    let req = JsonVal::obj_from([
        ("id", JsonVal::Int(id)),
        ("jsonrpc", JsonVal::from("2.0")),
        ("method", JsonVal::from("tools/call")),
        (
            "params",
            JsonVal::obj_from([("arguments", args), ("name", JsonVal::from(name))]),
        ),
    ]);
    let encoded_res = encode_canonical(&req);
    assert!(encoded_res.is_ok());
    let encoded = encoded_res.unwrap_or_default();
    let resp_opt = server.handle_json(&encoded);
    assert!(resp_opt.is_some());
    let resp_str = resp_opt.unwrap_or_default();
    let parsed = parse_json(&resp_str);
    assert!(parsed.is_ok());
    parsed.unwrap_or(JsonVal::Null)
}

#[test]
fn playground_knob_creates_new_file_from_scratch() {
    let ws = TempWorkspace::new("create");
    let server = make_server(&ws);

    let resp = call_tool(
        &server,
        1,
        "arc_playground_knob",
        JsonVal::obj_from([
            ("file", JsonVal::from("turbopump/turbopump.arcl")),
            ("holds", JsonVal::from("casing|volute")),
            (
                "hot",
                JsonVal::obj_from([("blade_stress", JsonVal::from("impeller|blade"))]),
            ),
            ("id", JsonVal::from("lox_turbopump")),
            (
                "knob",
                JsonVal::obj_from([
                    ("at", JsonVal::Int(6000)),
                    ("from", JsonVal::Int(2000)),
                    ("input", JsonVal::from("rpm")),
                    ("name", JsonVal::from("Shaft Speed")),
                    ("step", JsonVal::Int(100)),
                    ("to", JsonVal::Int(12000)),
                    ("turns", JsonVal::Bool(true)),
                    ("unit", JsonVal::from("rpm")),
                ]),
            ),
            ("knobs_path", JsonVal::from("knobs/turbopump.json")),
            (
                "made",
                JsonVal::obj_from([("impeller", JsonVal::from("Inconel 718"))]),
            ),
            ("name", JsonVal::from("LOX Turbopump")),
            (
                "rule",
                JsonVal::obj_from([
                    ("at", JsonVal::Int(258)),
                    ("hot", JsonVal::from("impeller|blade")),
                    ("input", JsonVal::from("rpm")),
                    ("most", JsonVal::Int(750)),
                    ("name", JsonVal::from("blade_stress")),
                    ("power", JsonVal::Int(2)),
                    ("unit", JsonVal::from("MPa")),
                ]),
            ),
        ]),
    );

    let result = resp.get("result");
    assert_eq!(result.and_then(|r| r.get_bool("isError")), Some(false));
    let sc = result.and_then(|r| r.get("structuredContent"));
    assert_eq!(sc.and_then(|s| s.get_bool("ok")), Some(true));
    assert_eq!(
        sc.and_then(|s| s.get_str("path")),
        Some("knobs/turbopump.json")
    );
    assert_eq!(sc.and_then(|s| s.get_str("id")), Some("lox_turbopump"));
    assert_eq!(sc.and_then(|s| s.get_i64("knob_count")), Some(1));
    assert_eq!(sc.and_then(|s| s.get_i64("rule_count")), Some(1));

    let disk_text = fs::read_to_string(ws.root.join("knobs/turbopump.json"));
    assert!(disk_text.is_ok());
    let parsed_disk = parse_json(&disk_text.unwrap_or_default());
    assert!(parsed_disk.is_ok());
    let doc = parsed_disk.unwrap_or(JsonVal::Null);
    assert_eq!(doc.get_str("id"), Some("lox_turbopump"));
    assert_eq!(doc.get_str("holds"), Some("casing|volute"));
    assert_eq!(
        doc.get("made").and_then(|m| m.get_str("impeller")),
        Some("Inconel 718")
    );
    assert_eq!(doc.get_arr("knobs").map(<[JsonVal]>::len), Some(1));
    assert_eq!(doc.get_arr("rules").map(<[JsonVal]>::len), Some(1));
}

#[test]
fn playground_knob_upserts_second_slider_and_preserves_existing() {
    let ws = TempWorkspace::new("upsert");
    let server = make_server(&ws);

    let first = call_tool(
        &server,
        10,
        "arc_playground_knob",
        JsonVal::obj_from([
            ("id", JsonVal::from("delta_robot")),
            (
                "hot",
                JsonVal::obj_from([("arm_load", JsonVal::from("upper_arm"))]),
            ),
            (
                "knob",
                JsonVal::obj_from([
                    ("at", JsonVal::Int(120)),
                    ("from", JsonVal::Int(60)),
                    ("input", JsonVal::from("arm_len")),
                    ("name", JsonVal::from("Arm Length")),
                    ("to", JsonVal::Int(240)),
                    ("unit", JsonVal::from("mm")),
                ]),
            ),
            ("knobs_path", JsonVal::from("delta.knobs.json")),
            (
                "made",
                JsonVal::obj_from([("base", JsonVal::from("AL 6061-T6"))]),
            ),
            ("name", JsonVal::from("Delta Robot")),
        ]),
    );
    assert_eq!(
        first
            .get("result")
            .and_then(|r| r.get("structuredContent"))
            .and_then(|s| s.get_i64("knob_count")),
        Some(1)
    );

    let second = call_tool(
        &server,
        11,
        "arc_playground_knob",
        JsonVal::obj_from([
            ("id", JsonVal::from("delta_robot")),
            (
                "knob",
                JsonVal::obj_from([
                    ("at", JsonVal::Float(1.5)),
                    ("from", JsonVal::Float(0.2)),
                    ("input", JsonVal::from("payload")),
                    ("name", JsonVal::from("Payload Mass")),
                    ("step", JsonVal::Float(0.1)),
                    ("to", JsonVal::Float(5.0)),
                    ("unit", JsonVal::from("kg")),
                ]),
            ),
            ("knobs_path", JsonVal::from("delta.knobs.json")),
            (
                "made",
                JsonVal::obj_from([("effector", JsonVal::from("Ti-6Al-4V"))]),
            ),
            ("name", JsonVal::from("Delta Robot")),
        ]),
    );
    let sc2 = second
        .get("result")
        .and_then(|r| r.get("structuredContent"));
    assert_eq!(sc2.and_then(|s| s.get_i64("knob_count")), Some(2));

    let update_first = call_tool(
        &server,
        12,
        "arc_playground_knob",
        JsonVal::obj_from([
            ("id", JsonVal::from("delta_robot")),
            (
                "knob",
                JsonVal::obj_from([
                    ("at", JsonVal::Int(150)),
                    ("from", JsonVal::Int(60)),
                    ("input", JsonVal::from("arm_len")),
                    ("name", JsonVal::from("Arm Length")),
                    ("to", JsonVal::Int(260)),
                    ("unit", JsonVal::from("mm")),
                ]),
            ),
            ("knobs_path", JsonVal::from("delta.knobs.json")),
            ("name", JsonVal::from("Delta Robot")),
        ]),
    );
    let sc3 = update_first
        .get("result")
        .and_then(|r| r.get("structuredContent"));
    assert_eq!(sc3.and_then(|s| s.get_i64("knob_count")), Some(2));

    let raw_disk = fs::read_to_string(ws.root.join("delta.knobs.json")).unwrap_or_default();
    let doc = parse_json(&raw_disk).unwrap_or(JsonVal::Null);
    let knobs = doc.get_arr("knobs").unwrap_or(&[]);
    assert_eq!(knobs.len(), 2);
    assert_eq!(knobs.first().and_then(|k| k.get_str("input")), Some("arm_len"));
    assert_eq!(knobs.first().and_then(|k| k.get_i64("at")), Some(150));
    assert_eq!(knobs.get(1).and_then(|k| k.get_str("input")), Some("payload"));
    assert_eq!(
        doc.get("hot").and_then(|m| m.get_str("arm_load")),
        Some("upper_arm")
    );
    assert_eq!(
        doc.get("made").and_then(|m| m.get_str("base")),
        Some("AL 6061-T6")
    );
    assert_eq!(
        doc.get("made").and_then(|m| m.get_str("effector")),
        Some("Ti-6Al-4V")
    );

    let listed = call_tool(&server, 13, "arc_playground_list", JsonVal::empty_obj());
    let list_sc = listed
        .get("result")
        .and_then(|r| r.get("structuredContent"));
    assert_eq!(list_sc.and_then(|s| s.get_bool("ok")), Some(true));
    assert_eq!(list_sc.and_then(|s| s.get_i64("count")), Some(1));
    let files = list_sc.and_then(|s| s.get_arr("files")).unwrap_or(&[]);
    assert_eq!(files.len(), 1);
    assert_eq!(
        files.first().and_then(|f| f.get_str("id")),
        Some("delta_robot")
    );
    let inputs: Vec<&str> = files
        .first()
        .and_then(|f| f.get_arr("inputs"))
        .unwrap_or(&[])
        .iter()
        .filter_map(JsonVal::as_str)
        .collect();
    assert_eq!(inputs, vec!["arm_len", "payload"]);
}

#[test]
fn playground_knob_rejects_invalid_bounds_and_path_traversal() {
    let ws = TempWorkspace::new("reject");
    let server = make_server(&ws);

    let out_of_range = call_tool(
        &server,
        20,
        "arc_playground_knob",
        JsonVal::obj_from([
            ("id", JsonVal::from("pump")),
            (
                "knob",
                JsonVal::obj_from([
                    ("at", JsonVal::Int(15000)),
                    ("from", JsonVal::Int(2000)),
                    ("input", JsonVal::from("rpm")),
                    ("name", JsonVal::from("RPM")),
                    ("to", JsonVal::Int(12000)),
                    ("unit", JsonVal::from("rpm")),
                ]),
            ),
            ("knobs_path", JsonVal::from("pump.knobs.json")),
            ("name", JsonVal::from("Pump")),
        ]),
    );
    assert_eq!(
        out_of_range.get("error").and_then(|e| e.get_i64("code")),
        Some(INVALID_PARAMS)
    );

    let inverted_eq = call_tool(
        &server,
        21,
        "arc_playground_knob",
        JsonVal::obj_from([
            ("id", JsonVal::from("pump")),
            (
                "knob",
                JsonVal::obj_from([
                    ("at", JsonVal::Int(6000)),
                    ("from", JsonVal::Int(6000)),
                    ("input", JsonVal::from("rpm")),
                    ("name", JsonVal::from("RPM")),
                    ("to", JsonVal::Int(6000)),
                    ("unit", JsonVal::from("rpm")),
                ]),
            ),
            ("knobs_path", JsonVal::from("pump.knobs.json")),
            ("name", JsonVal::from("Pump")),
        ]),
    );
    assert_eq!(
        inverted_eq.get("error").and_then(|e| e.get_i64("code")),
        Some(INVALID_PARAMS)
    );

    let inverted_gt = call_tool(
        &server,
        22,
        "arc_playground_knob",
        JsonVal::obj_from([
            ("id", JsonVal::from("pump")),
            (
                "knob",
                JsonVal::obj_from([
                    ("at", JsonVal::Int(6000)),
                    ("from", JsonVal::Int(9000)),
                    ("input", JsonVal::from("rpm")),
                    ("name", JsonVal::from("RPM")),
                    ("to", JsonVal::Int(3000)),
                    ("unit", JsonVal::from("rpm")),
                ]),
            ),
            ("knobs_path", JsonVal::from("pump.knobs.json")),
            ("name", JsonVal::from("Pump")),
        ]),
    );
    assert_eq!(
        inverted_gt.get("error").and_then(|e| e.get_i64("code")),
        Some(INVALID_PARAMS)
    );

    let traversal = call_tool(
        &server,
        23,
        "arc_playground_knob",
        JsonVal::obj_from([
            ("id", JsonVal::from("escape")),
            (
                "knob",
                JsonVal::obj_from([
                    ("at", JsonVal::Int(5)),
                    ("from", JsonVal::Int(1)),
                    ("input", JsonVal::from("x")),
                    ("name", JsonVal::from("X")),
                    ("to", JsonVal::Int(10)),
                    ("unit", JsonVal::from("mm")),
                ]),
            ),
            ("knobs_path", JsonVal::from("../escape.json")),
            ("name", JsonVal::from("Escape")),
        ]),
    );
    assert_eq!(
        traversal.get("error").and_then(|e| e.get_i64("code")),
        Some(INVALID_PARAMS)
    );
    assert!(!ws.root.join("../escape.json").exists());

    let abs_escape = call_tool(
        &server,
        24,
        "arc_playground_knob",
        JsonVal::obj_from([
            ("id", JsonVal::from("abs")),
            (
                "knob",
                JsonVal::obj_from([
                    ("at", JsonVal::Int(5)),
                    ("from", JsonVal::Int(1)),
                    ("input", JsonVal::from("x")),
                    ("name", JsonVal::from("X")),
                    ("to", JsonVal::Int(10)),
                    ("unit", JsonVal::from("mm")),
                ]),
            ),
            ("knobs_path", JsonVal::from("/tmp/abs_escape.json")),
            ("name", JsonVal::from("Abs")),
        ]),
    );
    assert_eq!(
        abs_escape.get("error").and_then(|e| e.get_i64("code")),
        Some(INVALID_PARAMS)
    );

    let bad_list_dir = call_tool(
        &server,
        25,
        "arc_playground_list",
        JsonVal::obj_from([("dir", JsonVal::from("../.."))]),
    );
    assert_eq!(
        bad_list_dir.get("error").and_then(|e| e.get_i64("code")),
        Some(INVALID_PARAMS)
    );
}

#[cfg(unix)]
#[test]
fn playground_rejects_symlink_escape_and_dangling_symlink() {
    let ws = TempWorkspace::new("symlink-ws");
    let outside = TempWorkspace::new("symlink-outside");
    let outside_knob = outside.root.join("secret.knobs.json");
    let outside_missing = outside.root.join("missing.knobs.json");
    assert!(fs::write(&outside_knob, r#"{"id":"secret","name":"Secret","knobs":[],"rules":[]}"#).is_ok());

    let link_knob = ws.root.join("escape.knobs.json");
    assert!(std::os::unix::fs::symlink(&outside_knob, &link_knob).is_ok());
    let dangling_link = ws.root.join("dangling.knobs.json");
    assert!(std::os::unix::fs::symlink(&outside_missing, &dangling_link).is_ok());

    let server = make_server(&ws);
    let listed = call_tool(&server, 30, "arc_playground_list", JsonVal::empty_obj());
    let list_sc = listed
        .get("result")
        .and_then(|r| r.get("structuredContent"));
    assert_eq!(list_sc.and_then(|s| s.get_i64("count")), Some(0));

    let write_dangling = call_tool(
        &server,
        31,
        "arc_playground_knob",
        JsonVal::obj_from([
            ("id", JsonVal::from("escape")),
            (
                "knob",
                JsonVal::obj_from([
                    ("at", JsonVal::Int(5)),
                    ("from", JsonVal::Int(1)),
                    ("input", JsonVal::from("x")),
                    ("name", JsonVal::from("X")),
                    ("to", JsonVal::Int(10)),
                    ("unit", JsonVal::from("mm")),
                ]),
            ),
            ("knobs_path", JsonVal::from("dangling.knobs.json")),
            ("name", JsonVal::from("Escape")),
        ]),
    );
    assert_eq!(
        write_dangling.get("error").and_then(|e| e.get_i64("code")),
        Some(INVALID_PARAMS)
    );
    assert!(!outside_missing.exists());
}
