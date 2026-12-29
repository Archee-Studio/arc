use arc_cli::lsp::{
    CAD_HINTS, CompletionKind, JsonValue, LineIndex, LspServer, OriginTag, STD_MCAD_MODULES,
    STD_ROBOTICS_MODULES, parse_json,
};

fn find_line_col(src: &str, needle: &str) -> Option<(u32, u32)> {
    let byte_off = src.find(needle)?;
    let offset = u32::try_from(byte_off).ok()?;
    let pos = LineIndex::build(src).position_at(offset);
    Some((pos.line, pos.col))
}

#[test]
fn hover_on_per_norm_citation_returns_structured_card() {
    let src = r#"arcl 0.1.0
pub part Gear(
    sigma_lim: Pressure = 320 MPa per "ISO 6336-3:2019#5",
) {
    invariant sigma_lim > 0 MPa, "positive"
}
"#;
    let uri = "file:///gear.arcl";
    let mut server = LspServer::new();
    let open = server.docs_mut().open(uri, 1, src);
    assert_eq!(open.error_count, 0);

    let diags = server.docs().diagnostics(uri);
    assert!(matches!(diags, Ok(list) if list.is_empty()));

    let Some((line, col)) = find_line_col(src, "ISO 6336-3:2019#5") else {
        let missing = Some("citation not found");
        assert_eq!(missing, None);
        return;
    };
    let hover = server.hover_at(uri, line, col.saturating_add(4));
    assert!(matches!(
        hover,
        Ok(Some(ref info))
            if info.name == "ISO 6336-3:2019#5"
                && info.provenance.iter().any(|p| p.kind == OriginTag::Per)
                && info.markdown.contains("body: `ISO`")
                && info.markdown.contains("code: `6336-3`")
                && info.markdown.contains("edition: `2019`")
                && info.markdown.contains("clause: `5`")
                && info.markdown.contains("status: `dated`")
    ));

    let req = format!(
        r#"{{"jsonrpc":"2.0","id":7,"method":"textDocument/hover","params":{{"textDocument":{{"uri":"{uri}"}},"position":{{"line":{},"character":{}}}}}}}"#,
        line.saturating_sub(1),
        col.saturating_sub(1)
    );
    let reply = server.dispatch_message(&req);
    let parsed = reply.as_deref().and_then(|s| parse_json(s).ok());
    let md = parsed
        .as_ref()
        .and_then(|v| v.get("result"))
        .and_then(|r| r.get("contents"))
        .and_then(|c| c.get_str("value"));
    assert!(md.is_some_and(|s| s.contains("ISO 6336-3:2019#5") && s.contains("code: `6336-3`")));
}

#[test]
fn hover_on_per_keyword_and_multi_citations_works() {
    let src = r#"arcl 0.1.0
pub part Bolt(
    d: Length = 12 mm per "ISO 4014:2011#4",
    tol: Length = 0.05 mm per ["ISO 286-2:2010#Table-1", "ISO 6336-3:2019#5"],
) {
    invariant d > 0 mm && tol > 0 mm
}
"#;
    let uri = "file:///multi_per.arcl";
    let mut server = LspServer::new();
    let _ = server.docs_mut().open(uri, 1, src);

    let Some((p_line, p_col)) = find_line_col(src, "per \"ISO 4014") else {
        let missing = Some("per keyword not found");
        assert_eq!(missing, None);
        return;
    };
    let on_kw = server.hover_at(uri, p_line, p_col);
    assert!(matches!(
        on_kw,
        Ok(Some(ref info))
            if info.markdown.contains("body: `ISO`") && info.markdown.contains("code: `4014`")
    ));

    let Some((m_line, m_col)) = find_line_col(src, "ISO 6336-3:2019#5") else {
        let missing = Some("second citation not found");
        assert_eq!(missing, None);
        return;
    };
    let on_second = server.hover_at(uri, m_line, m_col.saturating_add(1));
    assert!(matches!(
        on_second,
        Ok(Some(ref info))
            if info.name == "ISO 6336-3:2019#5" && info.markdown.contains("clause: `5`")
    ));
}

#[test]
fn invalid_per_norm_ref_emits_diagnostic_and_error_hover() {
    let src = r#"arcl 0.1.0
pub part Bad(x: Length = 1 mm per "not-a-valid-norm") {
    invariant x > 0 mm
}
"#;
    let uri = "file:///bad_per.arcl";
    let mut server = LspServer::new();
    let open_msg = format!(
        r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":"{uri}","languageId":"arcl","version":1,"text":"arcl 0.1.0\npub part Bad(x: Length = 1 mm per \"not-a-valid-norm\") {{\n    invariant x > 0 mm\n}}\n"}}}}}}"#
    );
    let _ = server.dispatch_message(&open_msg);
    let notes = server.take_notifications();
    assert_eq!(notes.len(), 1);
    let diag_json = notes.first().and_then(|s| parse_json(s).ok());
    let first_diag = diag_json
        .as_ref()
        .and_then(|v| v.get("params"))
        .and_then(|p| p.get("diagnostics"))
        .and_then(JsonValue::as_array)
        .and_then(<[JsonValue]>::first);
    assert_eq!(first_diag.and_then(|d| d.get_str("code")), Some("W0201"));
    assert_eq!(first_diag.and_then(|d| d.get_i64("severity")), Some(2));

    let Some((line, col)) = find_line_col(src, "not-a-valid-norm") else {
        let missing = Some("bad norm not found");
        assert_eq!(missing, None);
        return;
    };
    let hover = server.hover_at(uri, line, col.saturating_add(2));
    assert!(matches!(
        hover,
        Ok(Some(ref info)) if info.markdown.contains("invalid normative reference")
    ));
}

#[test]
fn hover_on_cad_hints_returns_iso_drafting_docs_only_inside_cad() {
    let src = r#"arcl 0.1.0
pub part GearBearing() {
    cad = Cad {
        whole: true,
        slant: 16.2 deg,
        rolling: "taper",
        slope: 12 deg,
        sheet: Sheet {
            scale: "1:2",
            standard: "TCVN",
        },
    }
}
pub part Other() {
    let whole: Bool = true
}
"#;
    let uri = "file:///cad_hover.arcl";
    let mut server = LspServer::new();
    let _ = server.docs_mut().open(uri, 1, src);

    for (key, expected_std) in [
        ("whole", "ISO 128-40"),
        ("slant", "ISO 2203"),
        ("rolling", "ISO 8826"),
        ("slope", "ISO 8826"),
        ("scale", "ISO 5455"),
        ("standard", "ISO 128-40"),
    ] {
        let Some((line, col)) = find_line_col(src, key) else {
            let missing = Some(key);
            assert_eq!(missing, None);
            return;
        };
        let hover = server.hover_at(uri, line, col.saturating_add(1));
        assert!(
            matches!(
                hover,
                Ok(Some(ref info))
                    if info.name == key
                        && info.markdown.contains("cad")
                        && info.markdown.contains(expected_std)
            ),
            "expected {expected_std} hover for {key}, got {hover:?}"
        );
    }

    let Some((out_line, out_col)) = find_line_col(src, "let whole: Bool") else {
        let missing = Some("outside whole not found");
        assert_eq!(missing, None);
        return;
    };
    let outside = server.hover_at(uri, out_line, out_col.saturating_add(5));
    assert!(!matches!(
        outside,
        Ok(Some(ref info)) if info.markdown.contains("`cad` drafting hint")
    ));
}

#[test]
fn completion_for_std_parts_robots_and_cad_hints_is_sorted() {
    let src = concat!(
        "arcl 0.1.0\n",
        "use std/\n",
        "use std/mcad/\n",
        "use std/mcad/b\n",
        "use std/robotics/\n",
        "use std/paper/\n",
        "pub part X() {\n",
        "    cad = Cad {\n",
        "        \n",
        "        sl\n",
        "    }\n",
        "}\n",
    );
    let uri = "file:///std_complete.arcl";
    let mut server = LspServer::new();
    let _ = server.docs_mut().open(uri, 1, src);

    let root_items = server.complete_at(uri, 2, 9);
    assert!(matches!(
        root_items,
        Ok(ref list)
            if list.iter().map(|i| i.label.as_str()).collect::<Vec<_>>() == vec!["mcad", "paper", "robotics"]
                && list.iter().all(|i| i.kind == CompletionKind::Module)
    ));

    let expected_parts = vec![
        "bearing",
        "belt",
        "bolt",
        "chain",
        "coupling",
        "flange",
        "gear",
        "hole",
        "locknut",
        "nut",
        "pin",
        "retaining_ring",
        "rolling",
        "seal",
        "shape",
        "spline",
        "spring",
        "washer",
        "worm",
    ];
    let parts_items = server.complete_at(uri, 3, 14);
    assert!(matches!(
        parts_items,
        Ok(ref list)
            if list.iter().map(|i| i.label.as_str()).collect::<Vec<_>>() == expected_parts
                && list.len() == STD_MCAD_MODULES.len()
    ));

    let filtered_parts = server.complete_at(uri, 4, 15);
    assert!(matches!(
        filtered_parts,
        Ok(ref list)
            if list.iter().map(|i| i.label.as_str()).collect::<Vec<_>>() == vec!["bearing", "belt", "bolt"]
    ));

    let expected_robots = vec![
        "actuator",
        "ballscrew",
        "bldc",
        "cycloidal",
        "harmonic",
        "linear_rail",
        "tendon",
        "wrist_flange",
    ];
    let robots_items = server.complete_at(uri, 5, 18);
    assert!(matches!(
        robots_items,
        Ok(ref list)
            if list.iter().map(|i| i.label.as_str()).collect::<Vec<_>>() == expected_robots
                && list.len() == STD_ROBOTICS_MODULES.len()
    ));

    let paper_items = server.complete_at(uri, 6, 15);
    assert!(matches!(
        paper_items,
        Ok(ref list) if list.iter().map(|i| i.label.as_str()).collect::<Vec<_>>() == vec!["sheet"]
    ));

    let req = format!(
        r#"{{"jsonrpc":"2.0","id":11,"method":"textDocument/completion","params":{{"textDocument":{{"uri":"{uri}"}},"position":{{"line":2,"character":13}}}}}}"#
    );
    let reply = server.dispatch_message(&req);
    let parsed = reply.as_deref().and_then(|s| parse_json(s).ok());
    let labels: Vec<&str> = parsed
        .as_ref()
        .and_then(|v| v.get("result"))
        .and_then(JsonValue::as_array)
        .map(|arr| arr.iter().filter_map(|i| i.get_str("label")).collect())
        .unwrap_or_default();
    assert_eq!(labels, expected_parts);

    let cad_all = server.complete_at(uri, 9, 9);
    assert!(matches!(
        cad_all,
        Ok(ref list) if list.len() == CAD_HINTS.len()
            && list.windows(2).all(|w| match (w.first(), w.get(1)) {
                (Some(a), Some(b)) => a.label <= b.label,
                _ => true,
            })
    ));

    let cad_sl = server.complete_at(uri, 10, 11);
    assert!(matches!(
        cad_sl,
        Ok(ref list)
            if list.iter().map(|i| i.label.as_str()).collect::<Vec<_>>() == vec!["slant", "slope"]
    ));
}

#[test]
fn definition_resolves_local_symbol_and_open_std_module() {
    let bolt_uri = "file:///repo/std/mcad/bolt.arcl";
    let asm_uri = "file:///repo/asm.arcl";
    let asm_src = concat!(
        "arcl 0.1.0\n",
        "use std/mcad/bolt\n",
        "pub part Flange() { let wall: Length = 4 mm }\n",
        "pub part Top() { let f = Flange() }\n",
    );
    let mut server = LspServer::new();
    let _ = server.docs_mut().open(bolt_uri, 1, "arcl 0.1.0\n");
    let _ = server.docs_mut().open(asm_uri, 1, asm_src);

    let std_def = server.definition_at(asm_uri, 2, 16);
    assert!(matches!(
        std_def,
        Ok(Some(ref loc)) if loc.uri == bolt_uri
    ));

    let Some((line, col)) = find_line_col(asm_src, "Flange()") else {
        let missing = Some("Flange call not found");
        assert_eq!(missing, None);
        return;
    };
    let req = format!(
        r#"{{"jsonrpc":"2.0","id":19,"method":"textDocument/definition","params":{{"textDocument":{{"uri":"{asm_uri}"}},"position":{{"line":{},"character":{}}}}}}}"#,
        line.saturating_sub(1),
        col.saturating_sub(1)
    );
    let reply = server.dispatch_message(&req);
    let parsed = reply.as_deref().and_then(|s| parse_json(s).ok());
    let target_uri = parsed
        .as_ref()
        .and_then(|v| v.get("result"))
        .and_then(|r| r.get_str("uri"));
    let target_line = parsed
        .as_ref()
        .and_then(|v| v.get("result"))
        .and_then(|r| r.get("range"))
        .and_then(|r| r.get("start"))
        .and_then(|s| s.get_i64("line"));
    assert_eq!(target_uri, Some(asm_uri));
    assert_eq!(target_line, Some(2));
}
