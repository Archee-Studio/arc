use std::fs;
use std::path::PathBuf;
use std::process;
use std::sync::atomic::{AtomicU64, Ordering};

use arc_cli::mcp::{INVALID_PARAMS, JsonVal, McpServer, encode_canonical, parse_json};

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

const VALID_PUMP: &str = r#"arcl 0.1.0

pub enum PumpStage {
    Inducer
    Impeller
}

pub port FluidPort {
    pressure: Pressure = 1 MPa
    flow: MassFlow = 10 kg/s
}

pub fn specific_head(pressure: Pressure, density: Density) -> Energy {
    let unused_helper: Ratio = 1.0
    pressure / density * 1 kg
}

pub type PositiveFlow = MassFlow where self > 0 kg/s

pub part LoxPump(
    flow: MassFlow = 42 kg/s given "cycle deck"
    head: Pressure = 28 MPa per "NASA-STD-5012B:2019#4.2"
) {
    port inlet: FluidPort
    let min_head: Pressure = 10 MPa
    invariant flow > 0 kg/s, "positive flow"
    invariant head >= min_head, "head floor"
}

part InternalHelper(x: Length = 1 mm) {
    invariant x > 0 mm, "positive"
}
"#;

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(tag: &str) -> Self {
        let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("arc-mcp-{tag}-{}-{seq}", process::id()));
        let created = fs::create_dir_all(&dir);
        assert!(created.is_ok());
        Self { path: dir }
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ignored = fs::remove_dir_all(&self.path);
    }
}

fn make_server_in(root: PathBuf) -> McpServer {
    let built = McpServer::with_builtins_in(root);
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
    let parsed = parse_json(&resp_opt.unwrap_or_default());
    assert!(parsed.is_ok());
    parsed.unwrap_or(JsonVal::Null)
}

#[test]
fn arc_check_valid_and_lint_warnings() {
    let tmp = TempDir::new("check");
    let server = make_server_in(tmp.path.clone());
    let resp = call_tool(
        &server,
        1,
        "arc_check",
        JsonVal::obj_from([("source", JsonVal::from(VALID_PUMP))]),
    );
    let result = resp.get("result");
    assert_eq!(result.and_then(|r| r.get_bool("isError")), Some(false));
    let sc = result.and_then(|r| r.get("structuredContent"));
    assert_eq!(sc.and_then(|s| s.get_bool("ok")), Some(true));
    assert_eq!(sc.and_then(|s| s.get_i64("error_count")), Some(0));
    let parts = sc.and_then(|s| s.get_arr("parts")).unwrap_or(&[]);
    assert!(parts.iter().any(|v| v.as_str() == Some("LoxPump")));
    let ports = sc.and_then(|s| s.get_arr("ports")).unwrap_or(&[]);
    assert!(ports.iter().any(|v| v.as_str() == Some("FluidPort")));
    assert!(ports.iter().any(|v| v.as_str() == Some("LoxPump.inlet")));
    assert!(sc.and_then(|s| s.get_i64("warning_count")).unwrap_or(0) >= 1);
}

#[test]
fn arc_check_reports_dim_and_parse_errors() {
    let tmp = TempDir::new("check-err");
    let server = make_server_in(tmp.path.clone());

    let dim_bad = r#"arcl 0.1.0

pub part BadDim(p: Pressure = 10 MPa, d: Length = 5 mm) {
    let wrong: Pressure = p + d
}
"#;
    let resp = call_tool(
        &server,
        2,
        "arc_check",
        JsonVal::obj_from([("source", JsonVal::from(dim_bad))]),
    );
    let result = resp.get("result");
    assert_eq!(result.and_then(|r| r.get_bool("isError")), Some(true));
    let sc = result.and_then(|r| r.get("structuredContent"));
    assert_eq!(sc.and_then(|s| s.get_bool("ok")), Some(false));
    assert_eq!(sc.and_then(|s| s.get_i64("error_count")), Some(1));
    let diags = sc.and_then(|s| s.get_arr("diagnostics")).unwrap_or(&[]);
    assert_eq!(
        diags.first().and_then(|d| d.get_str("code")),
        Some("E_CHECK_DIM")
    );
    assert_eq!(
        diags.first().and_then(|d| d.get_str("severity")),
        Some("error")
    );

    let parse_bad = "arcl 0.1.0\npub part {\n";
    let resp_parse = call_tool(
        &server,
        3,
        "arc_check",
        JsonVal::obj_from([("source", JsonVal::from(parse_bad))]),
    );
    let sc_parse = resp_parse
        .get("result")
        .and_then(|r| r.get("structuredContent"));
    assert_eq!(sc_parse.and_then(|s| s.get_bool("ok")), Some(false));
    let parse_diags = sc_parse.and_then(|s| s.get_arr("diagnostics")).unwrap_or(&[]);
    assert_eq!(
        parse_diags.first().and_then(|d| d.get_str("code")),
        Some("E_PARSE")
    );
}

#[test]
fn arc_check_workspace_path_and_traversal_guard() {
    let tmp = TempDir::new("check-path");
    let file_path = tmp.path.join("pump.arcl");
    let written = fs::write(&file_path, VALID_PUMP);
    assert!(written.is_ok());
    let server = make_server_in(tmp.path.clone());

    let ok_resp = call_tool(
        &server,
        4,
        "arc_check",
        JsonVal::obj_from([("path", JsonVal::from("pump.arcl"))]),
    );
    let sc = ok_resp
        .get("result")
        .and_then(|r| r.get("structuredContent"));
    assert_eq!(sc.and_then(|s| s.get_bool("ok")), Some(true));

    let escape = call_tool(
        &server,
        5,
        "arc_check",
        JsonVal::obj_from([("path", JsonVal::from("../escape.arcl"))]),
    );
    assert_eq!(
        escape.get("error").and_then(|e| e.get_i64("code")),
        Some(INVALID_PARAMS)
    );

    let both = call_tool(
        &server,
        6,
        "arc_check",
        JsonVal::obj_from([
            ("path", JsonVal::from("pump.arcl")),
            ("source", JsonVal::from(VALID_PUMP)),
        ]),
    );
    assert_eq!(
        both.get("error").and_then(|e| e.get_i64("code")),
        Some(INVALID_PARAMS)
    );
}

#[test]
fn arc_verify_pass_and_param_override_failure() {
    let tmp = TempDir::new("verify");
    let file_path = tmp.path.join("vessel.arcl");
    let vessel = r#"arcl 0.1.0

pub part Vessel(pressure: Pressure = 10 MPa, wall: Length = 8 mm) {
    let radius: Length = 50 mm
    let sigma: Pressure = pressure * radius / wall
    invariant sigma <= 100 MPa, "hoop stress limit"
    invariant wall >= 4 mm, "min wall"
}
"#;
    assert!(fs::write(&file_path, vessel).is_ok());
    let server = make_server_in(tmp.path.clone());

    let pass_resp = call_tool(
        &server,
        10,
        "arc_verify",
        JsonVal::obj_from([("path", JsonVal::from("vessel.arcl"))]),
    );
    let pass_res = pass_resp.get("result");
    assert_eq!(pass_res.and_then(|r| r.get_bool("isError")), Some(false));
    let pass_sc = pass_res.and_then(|r| r.get("structuredContent"));
    assert_eq!(pass_sc.and_then(|s| s.get_bool("pass")), Some(true));
    assert_eq!(pass_sc.and_then(|s| s.get_str("part")), Some("Vessel"));
    assert_eq!(pass_sc.and_then(|s| s.get_i64("checked_count")), Some(2));
    assert_eq!(
        pass_sc.and_then(|s| s.get_arr("problems")).map(<[JsonVal]>::len),
        Some(0)
    );

    let fail_resp = call_tool(
        &server,
        11,
        "arc_verify",
        JsonVal::obj_from([
            (
                "params",
                JsonVal::obj_from([("pressure", JsonVal::Int(20)), ("wall", JsonVal::Int(3))]),
            ),
            ("source", JsonVal::from(vessel)),
        ]),
    );
    let fail_res = fail_resp.get("result");
    assert_eq!(fail_res.and_then(|r| r.get_bool("isError")), Some(true));
    let fail_sc = fail_res.and_then(|r| r.get("structuredContent"));
    assert_eq!(fail_sc.and_then(|s| s.get_bool("pass")), Some(false));
    assert_eq!(fail_sc.and_then(|s| s.get_i64("checked_count")), Some(2));
    let problems = fail_sc.and_then(|s| s.get_arr("problems")).unwrap_or(&[]);
    assert_eq!(problems.len(), 2);
    assert_eq!(
        problems.first().and_then(|p| p.get_str("cause")),
        Some("invariant_failed")
    );
    assert_eq!(
        problems.first().and_then(|p| p.get_str("message")),
        Some("hoop stress limit")
    );

    let bad_param = call_tool(
        &server,
        12,
        "arc_verify",
        JsonVal::obj_from([
            ("params", JsonVal::obj_from([("nope", JsonVal::Int(1))])),
            ("source", JsonVal::from(vessel)),
        ]),
    );
    assert_eq!(
        bad_param.get("error").and_then(|e| e.get_i64("code")),
        Some(INVALID_PARAMS)
    );

    let no_part = call_tool(
        &server,
        13,
        "arc_verify",
        JsonVal::obj_from([("source", JsonVal::from("arcl 0.1.0\npub unit bar = 100 kPa\n"))]),
    );
    let np_sc = no_part
        .get("result")
        .and_then(|r| r.get("structuredContent"));
    assert_eq!(np_sc.and_then(|s| s.get_bool("pass")), Some(false));
    let np_problems = np_sc.and_then(|s| s.get_arr("problems")).unwrap_or(&[]);
    assert_eq!(
        np_problems.first().and_then(|p| p.get_str("cause")),
        Some("no_part")
    );
}

#[test]
fn arc_sig_compacts_public_api_and_reads_repo_modules() {
    let tmp = TempDir::new("sig");
    let server = make_server_in(tmp.path.clone());
    let resp = call_tool(
        &server,
        20,
        "arc_sig",
        JsonVal::obj_from([("source", JsonVal::from(VALID_PUMP))]),
    );
    let sc = resp
        .get("result")
        .and_then(|r| r.get("structuredContent"));
    assert_eq!(sc.and_then(|s| s.get_bool("ok")), Some(true));
    assert_eq!(sc.and_then(|s| s.get_i64("pub_count")), Some(5));
    let sig = sc.and_then(|s| s.get_str("signature")).unwrap_or("");
    assert!(sig.contains("pub enum PumpStage { Inducer, Impeller }"));
    assert!(sig.contains("pub port FluidPort { pressure: Pressure [MPa], flow: MassFlow [kg/s] }"));
    assert!(sig.contains("pub fn specific_head(pressure: Pressure, density: Density) -> Energy"));
    assert!(sig.contains("pub type PositiveFlow = MassFlow"));
    assert!(sig.contains("pub part LoxPump(flow: MassFlow [kg/s], head: Pressure [MPa] per \"NASA-STD 5012B:2019#4.2\") { port inlet: FluidPort }"));
    assert!(!sig.contains("InternalHelper"));
    assert!(!sig.contains("unused_helper"));
    let raw_bytes = sc.and_then(|s| s.get_i64("raw_bytes")).unwrap_or(0);
    let sig_bytes = sc.and_then(|s| s.get_i64("sig_bytes")).unwrap_or(i64::MAX);
    assert!(sig_bytes < raw_bytes);
    let norm_refs = sc.and_then(|s| s.get_arr("norm_refs")).unwrap_or(&[]);
    assert!(
        norm_refs
            .iter()
            .any(|v| v.as_str() == Some("NASA-STD 5012B:2019#4.2"))
    );

    let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..");
    let repo_server = make_server_in(repo_root);
    let std_resp = call_tool(
        &repo_server,
        21,
        "arc_sig",
        JsonVal::obj_from([("path", JsonVal::from("std/core/ports.arcl"))]),
    );
    let std_sc = std_resp
        .get("result")
        .and_then(|r| r.get("structuredContent"));
    assert_eq!(std_sc.and_then(|s| s.get_bool("ok")), Some(true));
    assert!(std_sc.and_then(|s| s.get_i64("pub_count")).unwrap_or(0) >= 10);
    let std_raw = std_sc.and_then(|s| s.get_i64("raw_bytes")).unwrap_or(0);
    let std_sig = std_sc.and_then(|s| s.get_i64("sig_bytes")).unwrap_or(i64::MAX);
    assert!(std_sig < std_raw);

    let norm_resp = call_tool(
        &repo_server,
        22,
        "arc_sig",
        JsonVal::obj_from([("path", JsonVal::from("std/norms/iso/bearings.arcl"))]),
    );
    let norm_sc = norm_resp
        .get("result")
        .and_then(|r| r.get("structuredContent"));
    assert_eq!(norm_sc.and_then(|s| s.get_bool("ok")), Some(true));
    let norm_text = norm_sc.and_then(|s| s.get_str("signature")).unwrap_or("");
    assert!(norm_text.contains("pub spec IsoBearingsSpec"));
    assert!(norm_text.contains("in 50 kN..200 kN"));
    let iso_refs = norm_sc.and_then(|s| s.get_arr("norm_refs")).unwrap_or(&[]);
    assert!(iso_refs.iter().any(|v| v.as_str() == Some("ISO 281:2007#5.2")));

    let bad_sig = call_tool(
        &server,
        23,
        "arc_sig",
        JsonVal::obj_from([("source", JsonVal::from("arcl 0.1.0\npub fn {\n"))]),
    );
    assert_eq!(
        bad_sig.get("result").and_then(|r| r.get_bool("isError")),
        Some(true)
    );
}

#[test]
fn arc_verify_catches_seat_conflict_and_passes_when_linked() {
    let tmp = TempDir::new("verify-seat");
    let server = make_server_in(tmp.path.clone());
    let src = r#"arcl 0.1.0

pub part Gearbox(housing_width: Length = 260 mm, shaft_span: Length = 260 mm) {
    let housing = Housing(housing_width)
    let shaft = Shaft(shaft_span)
    let bearing_left = BearingLeft()
    let shaft_span_check = SpanCheck {
        name: "shaft II",
        member_a: ["housing", "bore_left"],
        member_b: ["housing", "bore_right"],
        actual_span: shaft_span,
        tolerance: 0.001 mm
    }
}

part Housing(w: Length) {
    width = w
    anchored_offset = 0 mm
    datums = Datums {
        bore_left: -w / 2,
        bore_right: w / 2
    }
}

part Shaft(span: Length) {
    width = span
    anchored_offset = 0 mm
    datums = Datums {
        shoulder_left: -span / 2,
        shoulder_right: span / 2
    }
}

part BearingLeft() {
    width = 20 mm
    seat_spec = Seat {
        kind: "in_bore_against_shoulder",
        bore_host: "housing",
        bore_datum: "bore_left",
        shoulder_host: "shaft",
        shoulder_datum: "shoulder_left",
        axial_clearance: 0 mm
    }
}
"#;
    let bad = call_tool(
        &server,
        30,
        "arc_verify",
        JsonVal::obj_from([
            ("params", JsonVal::obj_from([("housing_width", JsonVal::Int(286))])),
            ("source", JsonVal::from(src)),
        ]),
    );
    let bad_res = bad.get("result");
    assert_eq!(bad_res.and_then(|r| r.get_bool("isError")), Some(true));
    let bad_sc = bad_res.and_then(|r| r.get("structuredContent"));
    assert_eq!(bad_sc.and_then(|s| s.get_bool("pass")), Some(false));
    let probs = bad_sc.and_then(|s| s.get_arr("problems")).unwrap_or(&[]);
    assert_eq!(probs.len(), 1);
    assert_eq!(probs.first().and_then(|p| p.get_str("cause")), Some("seat"));
    assert_eq!(
        probs.first().and_then(|p| p.get_str("message")),
        Some("shaft II is 26.0 mm too short for housing bore span (required 286.0 mm, actual 260.0 mm)")
    );

    let ok = call_tool(
        &server,
        31,
        "arc_verify",
        JsonVal::obj_from([
            (
                "params",
                JsonVal::obj_from([
                    ("housing_width", JsonVal::Int(286)),
                    ("shaft_span", JsonVal::Int(286)),
                ]),
            ),
            ("source", JsonVal::from(src)),
        ]),
    );
    let ok_res = ok.get("result");
    assert_eq!(ok_res.and_then(|r| r.get_bool("isError")), Some(false));
    let ok_sc = ok_res.and_then(|r| r.get("structuredContent"));
    assert_eq!(ok_sc.and_then(|s| s.get_bool("pass")), Some(true));
    assert_eq!(
        ok_sc.and_then(|s| s.get_arr("problems")).map(<[JsonVal]>::len),
        Some(0)
    );
}
