use arc_cli::mcp::{
    INVALID_PARAMS, INVALID_REQUEST, JsonVal, MCP_PROTOCOL_VERSION, METHOD_NOT_FOUND, McpError,
    McpServer, PARSE_ERROR, SERVER_NAME, SERVER_VERSION, ToolDef, ToolOutput, decode_line_frame,
    decode_wire_frame, encode_canonical, encode_line_frame, encode_wire_frame, parse_json,
};

const TURBOPUMP_SRC: &str = r#"arcl 0.1.0

pub part LoxTurbopump(flow: MassFlow = 42 kg/s given "spec") {
    let head: Pressure = 28 MPa per "NASA-STD-5012B:2019#4.2"
    invariant flow > 0 kg/s && head > 0 MPa, "ok"
}
"#;
const TOWER_SRC: &str = r#"arcl 0.1.0

pub part LaunchServiceTower(axial: Force = 680 kN given "spec") {
    let lam: f64 = 43.3 per "TCVN 5575:2012#7.4.1"
    invariant axial > 0 kN && lam > 0, "ok"
}
"#;
const FLIGHT_PCB_SRC: &str = r#"arcl 0.1.0

pub part FlightControllerPcb(v_in: Voltage = 28 V given "spec") {
    let clr: Length = 0.65 mm per "IPC-2221B:2012#Table-6-1"
    invariant v_in > 0 V && clr >= 0.1 mm, "ok"
}
"#;

fn make_server() -> McpServer {
    let built = McpServer::with_builtins();
    assert!(built.is_ok());
    built.unwrap_or_default()
}

fn call_expect_response(server: &McpServer, raw: &str) -> JsonVal {
    let resp_opt = server.handle_json(raw);
    assert!(resp_opt.is_some());
    let resp_str = resp_opt.unwrap_or_default();
    let parsed = parse_json(&resp_str);
    assert!(parsed.is_ok());
    parsed.unwrap_or(JsonVal::Null)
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
    call_expect_response(server, &encoded)
}

#[test]
fn initialize_ping_and_notification() {
    let server = make_server();

    let init_resp = call_expect_response(
        &server,
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05"}}"#,
    );
    let result = init_resp.get("result");
    assert_eq!(
        result.and_then(|r| r.get_str("protocolVersion")),
        Some(MCP_PROTOCOL_VERSION)
    );
    let info = result.and_then(|r| r.get("serverInfo"));
    assert_eq!(info.and_then(|i| i.get_str("name")), Some(SERVER_NAME));
    assert_eq!(
        info.and_then(|i| i.get_str("version")),
        Some(SERVER_VERSION)
    );

    let ping_resp = call_expect_response(&server, r#"{"jsonrpc":"2.0","id":"p-1","method":"ping"}"#);
    assert_eq!(ping_resp.get_str("id"), Some("p-1"));
    assert_eq!(ping_resp.get("result"), Some(&JsonVal::empty_obj()));

    let notif = server.handle_json(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#);
    assert!(notif.is_none());
}

#[test]
fn tools_list_is_canonical_and_sorted() {
    let server = make_server();
    let raw = r#"{"method":"tools/list","id":2,"jsonrpc":"2.0"}"#;
    let first = server.handle_json(raw);
    let second = server.handle_json(raw);
    assert_eq!(first, second);

    let resp = call_expect_response(&server, raw);
    let tools = resp
        .get("result")
        .and_then(|r| r.get_arr("tools"))
        .unwrap_or(&[]);
    let names: Vec<&str> = tools
        .iter()
        .filter_map(|t| t.get_str("name"))
        .collect();
    assert_eq!(
        names,
        vec![
            "arc_catalog",
            "arc_check",
            "arc_fmt",
            "arc_norm_ref",
            "arc_parse",
            "arc_playground_knob",
            "arc_playground_list",
            "arc_sig",
            "arc_skill",
            "arc_verify",
            "arc_workload"
        ]
    );
}

#[test]
fn arc_parse_turbopump_tower_and_pcb() {
    let server = make_server();
    for (id, file, src, expected_part) in [
        (10, "turbopump.arcl", TURBOPUMP_SRC, "LoxTurbopump"),
        (11, "tower.arcl", TOWER_SRC, "LaunchServiceTower"),
        (12, "flight_pcb.arcl", FLIGHT_PCB_SRC, "FlightControllerPcb"),
    ] {
        let resp = call_tool(
            &server,
            id,
            "arc_parse",
            JsonVal::obj_from([("file", JsonVal::from(file)), ("source", JsonVal::from(src))]),
        );
        let result = resp.get("result");
        assert_eq!(result.and_then(|r| r.get_bool("isError")), Some(false));
        let sc = result.and_then(|r| r.get("structuredContent"));
        assert_eq!(sc.and_then(|s| s.get_bool("ok")), Some(true));
        assert_eq!(sc.and_then(|s| s.get_str("header")), Some("0.1.0"));
        let hash = sc.and_then(|s| s.get_str("green_hash")).unwrap_or("");
        assert_eq!(hash.len(), 16);
        let items = sc.and_then(|s| s.get_arr("items")).unwrap_or(&[]);
        assert!(items.iter().any(|item| {
            item.get_str("kind") == Some("part") && item.get_str("name") == Some(expected_part)
        }));
    }

    let unit_src = "arcl 0.1.0\n\npub unit bar = 100 kPa\nunit internal_gap = 1 mm\n";
    let unit_resp = call_tool(
        &server,
        13,
        "arc_parse",
        JsonVal::obj_from([("source", JsonVal::from(unit_src))]),
    );
    let unit_items = unit_resp
        .get("result")
        .and_then(|r| r.get("structuredContent"))
        .and_then(|s| s.get_arr("items"))
        .unwrap_or(&[]);
    assert_eq!(unit_items.len(), 2);
    assert_eq!(unit_items.first().and_then(|i| i.get_str("kind")), Some("unit"));
    assert_eq!(unit_items.first().and_then(|i| i.get_str("name")), Some("bar"));
    assert_eq!(unit_items.first().and_then(|i| i.get_bool("is_pub")), Some(true));
    assert_eq!(unit_items.get(1).and_then(|i| i.get_bool("is_pub")), Some(false));
}

#[test]
fn arc_parse_reports_span_accurate_diagnostic() {
    let server = make_server();
    let broken = "arcl 0.1.0\n\npub part BadTurbopump(\n    flow: MassFlow = \n) {\n}\n";
    let resp = call_tool(
        &server,
        20,
        "arc_parse",
        JsonVal::obj_from([
            ("file", JsonVal::from("bad_pump.arcl")),
            ("source", JsonVal::from(broken)),
        ]),
    );
    let result = resp.get("result");
    assert_eq!(result.and_then(|r| r.get_bool("isError")), Some(true));
    let sc = result.and_then(|r| r.get("structuredContent"));
    assert_eq!(sc.and_then(|s| s.get_bool("ok")), Some(false));
    let errors = sc.and_then(|s| s.get_arr("errors")).unwrap_or(&[]);
    assert!(!errors.is_empty());
    let first = errors.first();
    assert_eq!(first.and_then(|e| e.get_str("code")), Some("E_PARSE"));
    assert_eq!(first.and_then(|e| e.get_str("severity")), Some("error"));
    let span = first.and_then(|e| e.get("span"));
    assert_eq!(span.and_then(|s| s.get_str("file")), Some("bad_pump.arcl"));
    assert!(span.and_then(|s| s.get_i64("line")).unwrap_or(0) >= 4);
}

#[test]
fn arc_fmt_preserves_green_hash_and_is_idempotent() {
    let server = make_server();
    let messy = "arcl 0.1.0\n\npub   part  InducerStub(  flow: MassFlow = 42 kg/s   given \"cycle deck\" )  {\n   let   p: Pressure=2.1 MPa\n}\n";
    let parse_before = call_tool(
        &server,
        30,
        "arc_parse",
        JsonVal::obj_from([("source", JsonVal::from(messy))]),
    );
    let hash_before = parse_before
        .get("result")
        .and_then(|r| r.get("structuredContent"))
        .and_then(|s| s.get_str("green_hash"))
        .unwrap_or("")
        .to_owned();

    let fmt_resp = call_tool(
        &server,
        31,
        "arc_fmt",
        JsonVal::obj_from([("source", JsonVal::from(messy))]),
    );
    let sc = fmt_resp
        .get("result")
        .and_then(|r| r.get("structuredContent"));
    assert_eq!(sc.and_then(|s| s.get_bool("ok")), Some(true));
    assert_eq!(sc.and_then(|s| s.get_bool("changed")), Some(true));
    let formatted = sc.and_then(|s| s.get_str("formatted")).unwrap_or("");

    let fmt_again = call_tool(
        &server,
        32,
        "arc_fmt",
        JsonVal::obj_from([("source", JsonVal::from(formatted))]),
    );
    let sc_again = fmt_again
        .get("result")
        .and_then(|r| r.get("structuredContent"));
    assert_eq!(sc_again.and_then(|s| s.get_bool("changed")), Some(false));
    let hash_after = sc_again.and_then(|s| s.get_str("green_hash")).unwrap_or("");
    assert_eq!(hash_before, hash_after);

    let bad_fmt = call_tool(
        &server,
        33,
        "arc_fmt",
        JsonVal::obj_from([("source", JsonVal::from("arcl 0.1.0\npub part {\n"))]),
    );
    assert_eq!(
        bad_fmt.get("result").and_then(|r| r.get_bool("isError")),
        Some(true)
    );
}

#[test]
fn arc_norm_ref_covers_global_standards() {
    let server = make_server();
    let cases = [
        ("ISO 286-2:2010#Table-1", "ISO 286-2:2010#Table-1", true),
        ("TCVN 5575:2012#7.4.1", "TCVN 5575:2012#7.4.1", true),
        ("IPC-2221B#6.2", "IPC 2221B#6.2", false),
        ("IEC 60664-1:2020#5.2", "IEC 60664-1:2020#5.2", true),
        ("ASME BPVC-VIII-1:2023#UG-27", "ASME BPVC-VIII-1:2023#UG-27", true),
        ("NASA-STD-5012B:2019#4.2", "NASA-STD 5012B:2019#4.2", true),
        ("GB/T 1800.2:2020#4.1", "GB/T 1800.2:2020#4.1", true),
        ("EN 1993-1-1:2005#6.3.1.2", "EN 1993-1-1:2005#6.3.1.2", true),
    ];
    for (idx, (raw, canonical, dated)) in cases.iter().enumerate() {
        let id = i64::try_from(idx).unwrap_or(0).saturating_add(40);
        let resp = call_tool(
            &server,
            id,
            "arc_norm_ref",
            JsonVal::obj_from([("ref", JsonVal::from(*raw))]),
        );
        let result = resp.get("result");
        assert_eq!(result.and_then(|r| r.get_bool("isError")), Some(false));
        let sc = result.and_then(|r| r.get("structuredContent"));
        assert_eq!(sc.and_then(|s| s.get_str("canonical")), Some(*canonical));
        assert_eq!(sc.and_then(|s| s.get_bool("dated")), Some(*dated));
    }

    let invalid = call_tool(
        &server,
        99,
        "arc_norm_ref",
        JsonVal::obj_from([("ref", JsonVal::from("   "))]),
    );
    assert_eq!(
        invalid.get("result").and_then(|r| r.get_bool("isError")),
        Some(true)
    );
}

#[test]
fn json_rpc_error_codes() {
    let server = make_server();

    let parse_err = call_expect_response(&server, "{not json");
    assert_eq!(
        parse_err.get("error").and_then(|e| e.get_i64("code")),
        Some(PARSE_ERROR)
    );

    let trailing_err = call_expect_response(&server, r#"{"jsonrpc":"2.0","id":1,"method":"ping"} trailing"#);
    assert_eq!(
        trailing_err.get("error").and_then(|e| e.get_i64("code")),
        Some(PARSE_ERROR)
    );

    let bad_req = call_expect_response(&server, r#"{"jsonrpc":"1.0","id":2,"method":"ping"}"#);
    assert_eq!(
        bad_req.get("error").and_then(|e| e.get_i64("code")),
        Some(INVALID_REQUEST)
    );

    let bad_root = call_expect_response(&server, "[1,2,3]");
    assert_eq!(
        bad_root.get("error").and_then(|e| e.get_i64("code")),
        Some(INVALID_REQUEST)
    );

    let bad_id = call_expect_response(&server, r#"{"jsonrpc":"2.0","id":true,"method":"ping"}"#);
    assert_eq!(
        bad_id.get("error").and_then(|e| e.get_i64("code")),
        Some(INVALID_REQUEST)
    );

    let unknown_method = call_expect_response(&server, r#"{"jsonrpc":"2.0","id":3,"method":"arc/bogus"}"#);
    assert_eq!(
        unknown_method.get("error").and_then(|e| e.get_i64("code")),
        Some(METHOD_NOT_FOUND)
    );

    let unknown_tool = call_expect_response(
        &server,
        r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"arc_missing","arguments":{}}}"#,
    );
    assert_eq!(
        unknown_tool.get("error").and_then(|e| e.get_i64("code")),
        Some(INVALID_PARAMS)
    );

    let missing_name = call_expect_response(
        &server,
        r#"{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"arguments":{}}}"#,
    );
    assert_eq!(
        missing_name.get("error").and_then(|e| e.get_i64("code")),
        Some(INVALID_PARAMS)
    );

    let bad_args_type = call_expect_response(
        &server,
        r#"{"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"arc_parse","arguments":[]}}"#,
    );
    assert_eq!(
        bad_args_type.get("error").and_then(|e| e.get_i64("code")),
        Some(INVALID_PARAMS)
    );

    let missing_source = call_expect_response(
        &server,
        r#"{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"arc_parse","arguments":{}}}"#,
    );
    assert_eq!(
        missing_source.get("error").and_then(|e| e.get_i64("code")),
        Some(INVALID_PARAMS)
    );

    let dup_key = call_expect_response(
        &server,
        r#"{"jsonrpc":"2.0","method":"ping","method":"tools/list","id":8}"#,
    );
    assert_eq!(
        dup_key.get("error").and_then(|e| e.get_i64("code")),
        Some(PARSE_ERROR)
    );

    let extra_arg = call_expect_response(
        &server,
        r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"arc_norm_ref","arguments":{"ref":"IPC-2221B","extra":1}}}"#,
    );
    assert_eq!(
        extra_arg.get("error").and_then(|e| e.get_i64("code")),
        Some(INVALID_PARAMS)
    );

    let bad_file_type = call_expect_response(
        &server,
        r#"{"jsonrpc":"2.0","id":10,"method":"tools/call","params":{"name":"arc_parse","arguments":{"source":"arcl 0.1.0","file":123}}}"#,
    );
    assert_eq!(
        bad_file_type.get("error").and_then(|e| e.get_i64("code")),
        Some(INVALID_PARAMS)
    );
}

#[test]
fn json_codec_escapes_surrogates_and_depth_guard() {
    let val = parse_json(r#"{"z":1,"a":"line\n\t\"ok\"\u0007\uD83D\uDE80","n":-0.0,"f":3.5}"#);
    assert!(val.is_ok());
    if let Ok(parsed) = val {
        let encoded = encode_canonical(&parsed);
        assert_eq!(
            encoded,
            Ok(r#"{"a":"line\n\t\"ok\"\u0007🚀","f":3.5,"n":0,"z":1}"#.to_owned())
        );
    }
    assert!(parse_json("01").is_err());
    assert!(parse_json(r#""\x""#).is_err());
    assert!(parse_json(r#""\uD800""#).is_err());
    let deep = "[".repeat(70) + &"]".repeat(70);
    assert!(parse_json(&deep).is_err());
}

#[test]
fn framing_and_duplicate_tool_guard() {
    let payload = r#"{"id":1,"jsonrpc":"2.0","method":"ping"}"#;
    let wire = encode_wire_frame(payload);
    assert!(wire.is_ok());
    if let Ok(bytes) = wire {
        assert_eq!(decode_wire_frame(&bytes), Ok(payload.to_owned()));
        let mut with_tail = bytes;
        with_tail.push(0xAA);
        assert!(decode_wire_frame(&with_tail).is_err());
    }

    let line = encode_line_frame(payload);
    assert_eq!(line, Ok(format!("{payload}\n")));
    assert_eq!(decode_line_frame(&format!("{payload}\r\n")), payload);
    assert!(encode_line_frame("a\nb").is_err());

    let mut server = make_server();
    fn noop(_args: &std::collections::BTreeMap<String, JsonVal>) -> Result<ToolOutput, arc_cli::mcp::RpcError> {
        ToolOutput::ok(JsonVal::empty_obj())
    }
    let dup = server.register_tool(
        ToolDef {
            name: "arc_parse".to_owned(),
            description: "dup".to_owned(),
            input_schema: JsonVal::empty_obj(),
        },
        noop,
    );
    assert_eq!(dup, Err(McpError::DuplicateTool("arc_parse".to_owned())));
}
