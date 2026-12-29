use std::io::Cursor;

use crate::lsp::error::{FrameError, JsonError};
use crate::lsp::framing::{decode_frame, encode_frame, read_exact_frame, read_frame};
use crate::lsp::json::{JsonValue, obj, parse_json};
use crate::lsp::semantic_scan::{collect_per_citations, is_in_cad_block, is_in_string};
use crate::lsp::server::LspServer;
use crate::lsp::tests::{TURBOPUMP_SRC, TURBOPUMP_URI, fail_test, find_line_col};
use crate::lsp::text::{LineIndex, Position};

#[test]
fn content_length_framing_and_jsonrpc_session_round_trip() {
    let req_init = obj(vec![
        ("jsonrpc", JsonValue::Str("2.0".to_owned())),
        ("id", JsonValue::Int(1)),
        ("method", JsonValue::Str("initialize".to_owned())),
        ("params", obj(Vec::new())),
    ])
    .to_json_string();

    let req_open = obj(vec![
        ("jsonrpc", JsonValue::Str("2.0".to_owned())),
        ("method", JsonValue::Str("textDocument/didOpen".to_owned())),
        (
            "params",
            obj(vec![(
                "textDocument",
                obj(vec![
                    ("uri", JsonValue::Str(TURBOPUMP_URI.to_owned())),
                    ("languageId", JsonValue::Str("arcl".to_owned())),
                    ("version", JsonValue::Int(1)),
                    ("text", JsonValue::Str(TURBOPUMP_SRC.to_owned())),
                ]),
            )]),
        ),
    ])
    .to_json_string();

    let req_sym = obj(vec![
        ("jsonrpc", JsonValue::Str("2.0".to_owned())),
        ("id", JsonValue::Int(2)),
        (
            "method",
            JsonValue::Str("textDocument/documentSymbol".to_owned()),
        ),
        (
            "params",
            obj(vec![(
                "textDocument",
                obj(vec![("uri", JsonValue::Str(TURBOPUMP_URI.to_owned()))]),
            )]),
        ),
    ])
    .to_json_string();

    let Some((hover_line, hover_col)) = find_line_col(TURBOPUMP_SRC, "Inducer(") else {
        fail_test("Inducer not found");
        return;
    };
    let req_hover = obj(vec![
        ("jsonrpc", JsonValue::Str("2.0".to_owned())),
        ("id", JsonValue::Int(3)),
        ("method", JsonValue::Str("textDocument/hover".to_owned())),
        (
            "params",
            obj(vec![
                (
                    "textDocument",
                    obj(vec![("uri", JsonValue::Str(TURBOPUMP_URI.to_owned()))]),
                ),
                (
                    "position",
                    obj(vec![
                        ("line", JsonValue::Int(i64::from(hover_line.saturating_sub(1)))),
                        (
                            "character",
                            JsonValue::Int(i64::from(hover_col.saturating_sub(1))),
                        ),
                    ]),
                ),
            ]),
        ),
    ])
    .to_json_string();

    let req_fmt = obj(vec![
        ("jsonrpc", JsonValue::Str("2.0".to_owned())),
        ("id", JsonValue::Int(4)),
        (
            "method",
            JsonValue::Str("textDocument/formatting".to_owned()),
        ),
        (
            "params",
            obj(vec![(
                "textDocument",
                obj(vec![("uri", JsonValue::Str(TURBOPUMP_URI.to_owned()))]),
            )]),
        ),
    ])
    .to_json_string();

    let req_change = obj(vec![
        ("jsonrpc", JsonValue::Str("2.0".to_owned())),
        ("method", JsonValue::Str("textDocument/didChange".to_owned())),
        (
            "params",
            obj(vec![
                (
                    "textDocument",
                    obj(vec![
                        ("uri", JsonValue::Str(TURBOPUMP_URI.to_owned())),
                        ("version", JsonValue::Int(2)),
                    ]),
                ),
                (
                    "contentChanges",
                    JsonValue::Array(vec![obj(vec![(
                        "text",
                        JsonValue::Str("pub part Broken( {".to_owned()),
                    )])]),
                ),
            ]),
        ),
    ])
    .to_json_string();

    let req_shutdown = obj(vec![
        ("jsonrpc", JsonValue::Str("2.0".to_owned())),
        ("id", JsonValue::Int(5)),
        ("method", JsonValue::Str("shutdown".to_owned())),
    ])
    .to_json_string();

    let req_exit = obj(vec![
        ("jsonrpc", JsonValue::Str("2.0".to_owned())),
        ("method", JsonValue::Str("exit".to_owned())),
    ])
    .to_json_string();

    let mut inbound = Vec::new();
    for msg in [
        req_init,
        req_open,
        req_sym,
        req_hover,
        req_fmt,
        req_change,
        req_shutdown,
        req_exit,
    ] {
        inbound.extend_from_slice(&encode_frame(&msg));
    }

    let mut reader = Cursor::new(inbound);
    let mut outbound = Vec::new();
    let mut server = LspServer::new();
    let served = server.serve(&mut reader, &mut outbound);
    assert!(served.is_ok());
    assert!(server.is_initialized());
    assert!(server.is_shutdown_requested());

    let mut out_cursor = Cursor::new(outbound);
    let mut replies = Vec::new();
    while let Ok(Some(payload)) = read_frame(&mut out_cursor) {
        if let Ok(parsed) = parse_json(&payload) {
            replies.push(parsed);
        }
    }
    assert_eq!(replies.len(), 7);

    let init_ver = replies
        .first()
        .and_then(|v| v.get("result"))
        .and_then(|r| r.get("serverInfo"))
        .and_then(|i| i.get_str("version"));
    assert_eq!(init_ver, Some("0.1.0"));

    let open_diag_count = replies
        .get(1)
        .and_then(|v| v.get("params"))
        .and_then(|p| p.get("diagnostics"))
        .and_then(JsonValue::as_array)
        .map(<[JsonValue]>::len);
    assert_eq!(open_diag_count, Some(0));

    let sym_count = replies
        .get(2)
        .and_then(|v| v.get("result"))
        .and_then(JsonValue::as_array)
        .map(<[JsonValue]>::len);
    assert!(sym_count.is_some_and(|n| n >= 10));

    let hover_md = replies
        .get(3)
        .and_then(|v| v.get("result"))
        .and_then(|r| r.get("contents"))
        .and_then(|c| c.get_str("value"));
    assert!(hover_md.is_some_and(|s| s.contains("part Inducer")));

    let change_diag_count = replies
        .get(5)
        .and_then(|v| v.get("params"))
        .and_then(|p| p.get("diagnostics"))
        .and_then(JsonValue::as_array)
        .map(<[JsonValue]>::len);
    assert!(change_diag_count.is_some_and(|n| n > 0));

    let bad = decode_frame(b"Content-Length: 10\r\n\r\n{}");
    assert!(matches!(bad, Err(FrameError::IncompleteBody { .. })));
    let dup = decode_frame(b"Content-Length: 2\r\nContent-Length: 2\r\n\r\n{}");
    assert!(matches!(dup, Err(FrameError::DuplicateContentLength)));
    let missing = decode_frame(b"Content-Type: application/json\r\n\r\n{}");
    assert!(matches!(missing, Err(FrameError::MissingContentLength)));
    let ok = decode_frame(&encode_frame("{\"ok\":true}"));
    assert!(ok.is_ok_and(|f| f.payload == "{\"ok\":true}"));
}

#[test]
fn utf16_positions_hover_and_incremental_edits_with_crlf_and_eof() {
    let unicode_line = "let s = \"Đường kính ⌀20°±0.1μm 🚀\"; pub part Shaft() {}";
    let idx = crate::lsp::text::LineIndex::build(unicode_line);
    let Some(part_byte) = unicode_line.find("Shaft") else {
        fail_test("Shaft missing");
        return;
    };
    let expected_utf16_col = unicode_line
        .get(..part_byte)
        .map_or(0, |p| p.encode_utf16().count())
        .saturating_add(1);
    let pos = idx.position_at(u32::try_from(part_byte).unwrap_or(0));
    assert_eq!(pos.line, 1);
    assert_eq!(usize::try_from(pos.col).unwrap_or(0), expected_utf16_col);
    assert_eq!(
        idx.offset_at(1, pos.col),
        Some(u32::try_from(part_byte).unwrap_or(0))
    );
    let rocket_byte = unicode_line.find('🚀').unwrap_or(0);
    let rocket_pos = idx.position_at(u32::try_from(rocket_byte).unwrap_or(0));
    assert_eq!(
        idx.offset_at(1, rocket_pos.col.saturating_add(1)),
        Some(u32::try_from(rocket_byte).unwrap_or(0))
    );
    let prefix = idx.prefix_before(unicode_line, 1, pos.col);
    assert!(prefix.ends_with("pub part "));

    let src = "arcl 0.1.0\r\npub part Gear(d: Length = 20 mm given \"⌀20°±0.1μm\") { let x: Length = 1 mm }\r\n";
    let uri = "file:///unicode.arcl";
    let mut server = LspServer::new();
    let _ = server.docs_mut().open(uri, 1, src);
    let Some(x_byte) = src.find("x:") else {
        fail_test("x: missing");
        return;
    };
    let x_pos = server
        .docs()
        .get(uri)
        .map(|d| d.line_index.position_at(u32::try_from(x_byte).unwrap_or(0)));
    assert!(x_pos.is_some());
    if let Some(xp) = x_pos {
        let hover = server.hover_at(uri, xp.line, xp.col);
        assert!(matches!(hover, Ok(Some(info)) if info.name == "x"));
    }

    let doc_src = "a\r\nb";
    let crlf_uri = "file:///crlf.arcl";
    let _ = server.docs_mut().open(crlf_uri, 1, doc_src);
    let inc_change = obj(vec![
        ("jsonrpc", JsonValue::Str("2.0".to_owned())),
        ("method", JsonValue::Str("textDocument/didChange".to_owned())),
        (
            "params",
            obj(vec![
                (
                    "textDocument",
                    obj(vec![
                        ("uri", JsonValue::Str(crlf_uri.to_owned())),
                        ("version", JsonValue::Int(2)),
                    ]),
                ),
                (
                    "contentChanges",
                    JsonValue::Array(vec![
                        obj(vec![
                            (
                                "range",
                                obj(vec![
                                    ("start", obj(vec![("line", JsonValue::Int(0)), ("character", JsonValue::Int(1))])),
                                    ("end", obj(vec![("line", JsonValue::Int(1)), ("character", JsonValue::Int(0))])),
                                ]),
                            ),
                            ("text", JsonValue::Str(String::new())),
                        ]),
                        obj(vec![
                            (
                                "range",
                                obj(vec![
                                    ("start", obj(vec![("line", JsonValue::Int(1)), ("character", JsonValue::Int(0))])),
                                    ("end", obj(vec![("line", JsonValue::Int(1)), ("character", JsonValue::Int(0))])),
                                ]),
                            ),
                            ("text", JsonValue::Str("!".to_owned())),
                        ]),
                    ]),
                ),
            ]),
        ),
    ])
    .to_json_string();
    assert!(server.dispatch_message(&inc_change).is_none());
    assert_eq!(
        server.docs().get(crlf_uri).map(|d| d.text.as_str()),
        Some("ab!")
    );

    let bad_uri = "file:///diag_range.arcl";
    let bad_open = obj(vec![
        ("jsonrpc", JsonValue::Str("2.0".to_owned())),
        ("method", JsonValue::Str("textDocument/didOpen".to_owned())),
        (
            "params",
            obj(vec![(
                "textDocument",
                obj(vec![
                    ("uri", JsonValue::Str(bad_uri.to_owned())),
                    ("languageId", JsonValue::Str("arcl".to_owned())),
                    ("version", JsonValue::Int(1)),
                    ("text", JsonValue::Str("arcl 0.1.0\npub part B(x: Length = 1 mm per \"bad-ref\") {}\n".to_owned())),
                ]),
            )]),
        ),
    ])
    .to_json_string();
    let _ = server.dispatch_message(&bad_open);
    let notes = server.take_notifications();
    let diag_note = notes.last().and_then(|s| parse_json(s).ok());
    let first_range = diag_note
        .as_ref()
        .and_then(|v| v.get("params"))
        .and_then(|p| p.get("diagnostics"))
        .and_then(JsonValue::as_array)
        .and_then(|a| a.first())
        .and_then(|d| d.get("range"));
    let start_ch = first_range
        .and_then(|r| r.get("start"))
        .and_then(|p| p.get_i64("character"));
    let end_ch = first_range
        .and_then(|r| r.get("end"))
        .and_then(|p| p.get_i64("character"));
    assert!(matches!((start_ch, end_ch), (Some(s), Some(e)) if e > s));
}

#[test]
fn rpc_rejects_non_object_invalid_id_and_oversized_frame() {
    let mut server = LspServer::new();
    let arr_reply = server.dispatch_message("[1,2,3]");
    let arr_parsed = arr_reply.as_deref().and_then(|s| parse_json(s).ok());
    assert_eq!(
        arr_parsed
            .as_ref()
            .and_then(|v| v.get("error"))
            .and_then(|e| e.get_i64("code")),
        Some(-32600)
    );

    let bad_id = server.dispatch_message(r#"{"jsonrpc":"2.0","id":true,"method":"shutdown"}"#);
    let bad_id_parsed = bad_id.as_deref().and_then(|s| parse_json(s).ok());
    assert_eq!(
        bad_id_parsed
            .as_ref()
            .and_then(|v| v.get("error"))
            .and_then(|e| e.get_i64("code")),
        Some(-32600)
    );
    assert_eq!(
        bad_id_parsed.as_ref().and_then(|v| v.get("id")),
        Some(&JsonValue::Null)
    );

    let huge = decode_frame(b"Content-Length: 99999999\r\n\r\n");
    assert!(matches!(huge, Err(FrameError::InvalidContentLength { .. })));

    let mut huge_header = vec![b'X'; 70 * 1024];
    huge_header.extend_from_slice(b": 1\r\n\r\n");
    let mut cur1 = Cursor::new(huge_header.clone());
    assert!(matches!(
        read_frame(&mut cur1),
        Err(FrameError::InvalidHeaderLine)
    ));
    let mut cur2 = Cursor::new(huge_header);
    assert!(matches!(
        read_exact_frame(&mut cur2),
        Err(FrameError::InvalidHeaderLine)
    ));
}

#[test]
fn json_number_and_unicode_escape_edge_cases() {
    for bad in ["01", "-01", "00", "00.5", "1e9999", "-1e9999"] {
        assert!(matches!(parse_json(bad), Err(JsonError::InvalidNumber { .. })));
    }
    assert_eq!(parse_json("0"), Ok(JsonValue::Int(0)));
    assert_eq!(parse_json("-0"), Ok(JsonValue::Int(0)));
    assert_eq!(parse_json("0.5"), Ok(JsonValue::Float(0.5)));
    assert_eq!(parse_json("-0.25"), Ok(JsonValue::Float(-0.25)));
    assert_eq!(
        parse_json(r#""\uD83D\uDE80""#),
        Ok(JsonValue::Str("🚀".to_owned()))
    );
    assert!(parse_json(r#""\uDE80""#).is_err());
    assert!(parse_json(r#""\uD83D""#).is_err());
}

#[test]
fn apply_range_edit_and_raw_string_scan_edge_cases() {
    let empty_idx = LineIndex::build("");
    assert_eq!(
        empty_idx.apply_range_edit("", Position::new(1, 1), Position::new(1, 1), "abc"),
        Some("abc".to_owned())
    );
    let abc_idx = LineIndex::build("abc");
    assert_eq!(
        abc_idx.apply_range_edit("abc", Position::new(1, 3), Position::new(1, 1), "x"),
        None
    );
    let crlf_idx = LineIndex::build("a\r\nb");
    assert_eq!(
        crlf_idx.apply_range_edit("a\r\nb", Position::new(1, 2), Position::new(2, 1), "-"),
        Some("a-b".to_owned())
    );
    let idx2 = LineIndex::build("a\r\nb\r\nc");
    assert_eq!(
        idx2.apply_range_edit("a\r\nb\r\nc", Position::new(2, 2), Position::new(1, 1), "x"),
        None
    );

    let src = "let p = r\"a\\\" ; let s = \"\\🚀\"; let c = Cad { chamfer: 1 mm } ; let x = 1 per \"ISO 286-2:2010#4.1\"";
    let cits = collect_per_citations(src);
    assert_eq!(cits.len(), 1);
    assert_eq!(
        cits.first().map(|c| c.raw.as_str()),
        Some("ISO 286-2:2010#4.1")
    );
    if let Some(a_pos) = src.find("a\\") {
        assert!(is_in_string(src, a_pos));
    } else {
        fail_test("raw string marker missing");
    }
    if let Some(ch_pos) = src.find("chamfer") {
        assert!(!is_in_string(src, ch_pos));
        assert!(is_in_cad_block(src, ch_pos));
    } else {
        fail_test("chamfer missing");
    }
    if let Some(x_pos) = src.find("let x") {
        assert!(!is_in_string(src, x_pos));
        assert!(!is_in_cad_block(src, x_pos));
    } else {
        fail_test("let x missing");
    }
}

#[test]
fn rename_rewrites_every_use_in_the_open_file() {
    let mut server = LspServer::new();
    let open = r#"{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":"file:///r.arcl","version":1,"text":"arcl 0.1.0\npub part P() {\n    let wall = 2 mm\n    let skin = wall * 2\n}\n"}}}"#;
    let _opened = server.dispatch_message(open);
    let rename = r#"{"jsonrpc":"2.0","id":7,"method":"textDocument/rename","params":{"textDocument":{"uri":"file:///r.arcl"},"position":{"line":2,"character":9},"newName":"web"}}"#;
    let reply = server.dispatch_message(rename).unwrap_or_default();
    assert!(reply.contains("let web = 2 mm"), "{reply}");
    assert!(reply.contains("let skin = web * 2"), "{reply}");
}
