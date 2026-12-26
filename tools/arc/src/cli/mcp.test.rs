use super::*;

#[test]
fn mcp_initialize_and_tools_list() {
    let init =
        handle_message(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#).unwrap();
    let init_val: Value = serde_json::from_str(&init).unwrap();
    assert_eq!(init_val["result"]["protocolVersion"], "2024-11-05");
    assert_eq!(init_val["result"]["serverInfo"]["name"], "arc");

    assert!(handle_message(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#).is_none());

    let list = handle_message(r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#).unwrap();
    let list_val: Value = serde_json::from_str(&list).unwrap();
    let names: Vec<&str> = list_val["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|t| t["name"].as_str())
        .collect();
    for expected in [
        "arc_check",
        "arc_verify",
        "arc_fmt",
        "arc_read",
        "arc_sig",
        "arc_explain",
        "arc_scan_lift",
        "arc_scan_probe",
        "arc_scan_intent",
        "arc_scan_fai",
        "arc_scan_clean",
        "arc_scan_segment",
        "arc_scan_loft",
        "arc_scan_datum",
    ] {
        assert!(names.contains(&expected), "missing tool {expected}");
    }
}

#[test]
fn mcp_tool_call_explain_and_errors() {
    let req = json!({
        "jsonrpc": "2.0",
        "id": 3,
        "method": "tools/call",
        "params": {
            "name": "arc_explain",
            "arguments": { "list": true }
        }
    });
    let resp = handle_message(&req.to_string()).unwrap();
    let val: Value = serde_json::from_str(&resp).unwrap();
    assert_eq!(val["result"]["isError"], Value::Bool(false));
    let text = val["result"]["content"][0]["text"].as_str().unwrap();
    assert!(text.contains("E01"));

    let bad = handle_message(r#"{"jsonrpc":"2.0","id":4,"method":"unknown"}"#).unwrap();
    let bad_val: Value = serde_json::from_str(&bad).unwrap();
    assert_eq!(bad_val["error"]["code"], json!(-32601));

    let parse_err = handle_message("{not json").unwrap();
    let parse_val: Value = serde_json::from_str(&parse_err).unwrap();
    assert_eq!(parse_val["error"]["code"], json!(-32700));
}

#[test]
fn mcp_tool_call_check_roundtrip() {
    let dir = std::env::temp_dir().join(format!("arc_mcp_test_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("part.arcl");
    std::fs::write(
        &file,
        "arc 0.1.0\n\npart part {\n  d = 12 mm\n  body = cylinder { d = d, length = 20 mm }\n  check d > 5 mm\n}\n",
    )
    .unwrap();
    let req = json!({
        "jsonrpc": "2.0",
        "id": 5,
        "method": "tools/call",
        "params": {
            "name": "arc_check",
            "arguments": { "file": file.to_string_lossy(), "json": true }
        }
    });
    let resp = handle_message(&req.to_string()).unwrap();
    let val: Value = serde_json::from_str(&resp).unwrap();
    assert_eq!(val["result"]["isError"], Value::Bool(false));
    let payload: Value =
        serde_json::from_str(val["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(payload["pass"], Value::Bool(true));
    drop(std::fs::remove_dir_all(&dir));
}

#[test]
fn mcp_arc_fmt_fix_true_writes_without_explicit_check_false() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("messy.arcl");
    std::fs::write(
        &file,
        "arc 0.1.0\npart p {\n  hole = cylinder { d = 8 mm, length = 10 mm, cut = true }\n}\n",
    )
    .unwrap();
    let req = json!({
        "jsonrpc": "2.0",
        "id": 6,
        "method": "tools/call",
        "params": {
            "name": "arc_fmt",
            "arguments": { "file": file.to_string_lossy(), "fix": true }
        }
    });
    let resp = handle_message(&req.to_string()).unwrap();
    let val: Value = serde_json::from_str(&resp).unwrap();
    assert_eq!(val["result"]["isError"], Value::Bool(false), "{val}");
    let after = std::fs::read_to_string(&file).unwrap();
    assert!(after.contains("cut hole = cylinder"), "{after}");
}

#[test]
fn mcp_arc_scan_intent_and_fai_roundtrip() {
    let dir = tempfile::tempdir().unwrap();
    let stl_path = dir.path().join("pin.stl");
    let segs = 24_u16;
    let segs_f = f32::from(segs);
    let r = 10.0_f32;
    let len = 40.0_f32;
    let mut tris = Vec::with_capacity(usize::from(segs) * 4);
    for i in 0..segs {
        let a0 = std::f32::consts::TAU * f32::from(i) / segs_f;
        let a1 = std::f32::consts::TAU * f32::from((i + 1) % segs) / segs_f;
        let p00 = [0.0_f32, r * a0.cos(), r * a0.sin()];
        let p01 = [0.0_f32, r * a1.cos(), r * a1.sin()];
        let p10 = [len, r * a0.cos(), r * a0.sin()];
        let p11 = [len, r * a1.cos(), r * a1.sin()];
        tris.push([p00, p01, p11]);
        tris.push([p00, p11, p10]);
        tris.push([[0.0_f32, 0.0, 0.0], p01, p00]);
        tris.push([[len, 0.0, 0.0], p10, p11]);
    }
    let mut bytes = Vec::with_capacity(84 + tris.len() * 50);
    bytes.extend_from_slice(&[0_u8; 80]);
    let tri_count = u32::try_from(tris.len()).unwrap();
    bytes.extend_from_slice(&tri_count.to_le_bytes());
    for tri in tris {
        for _ in 0..3 {
            bytes.extend_from_slice(&0.0_f32.to_le_bytes());
        }
        for pt in tri {
            for c in pt {
                bytes.extend_from_slice(&c.to_le_bytes());
            }
        }
        bytes.extend_from_slice(&0_u16.to_le_bytes());
    }
    std::fs::write(&stl_path, bytes).unwrap();

    let intent_req = json!({
        "jsonrpc": "2.0",
        "id": 10,
        "method": "tools/call",
        "params": {
            "name": "arc_scan_intent",
            "arguments": { "file": stl_path.to_string_lossy(), "json": true }
        }
    });
    let intent_resp = handle_message(&intent_req.to_string()).unwrap();
    let intent_val: Value = serde_json::from_str(&intent_resp).unwrap();
    assert_eq!(
        intent_val["result"]["isError"],
        Value::Bool(false),
        "{intent_val}"
    );
    let intent_payload: Value =
        serde_json::from_str(intent_val["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(intent_payload["kind"], "turned");

    let fai_req = json!({
        "jsonrpc": "2.0",
        "id": 11,
        "method": "tools/call",
        "params": {
            "name": "arc_scan_fai",
            "arguments": {
                "scan": stl_path.to_string_lossy(),
                "nominal": stl_path.to_string_lossy(),
                "tol": 0.25,
                "json": true
            }
        }
    });
    let fai_resp = handle_message(&fai_req.to_string()).unwrap();
    let fai_val: Value = serde_json::from_str(&fai_resp).unwrap();
    assert_eq!(
        fai_val["result"]["isError"],
        Value::Bool(false),
        "{fai_val}"
    );
    let fai_payload: Value =
        serde_json::from_str(fai_val["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(fai_payload["overall_pass"], Value::Bool(true));
}

#[test]
fn mcp_arc_scan_wave5_tools_roundtrip() {
    let dir = tempfile::tempdir().unwrap();
    let stl_path = dir.path().join("block.stl");
    let assy_path = dir.path().join("pair.stl");
    let box_tris = |cx: f32, cy: f32, cz: f32, dx: f32, dy: f32, dz: f32| {
        let [hx, hy, hz] = [dx * 0.5, dy * 0.5, dz * 0.5];
        let p000 = [cx - hx, cy - hy, cz - hz];
        let p100 = [cx + hx, cy - hy, cz - hz];
        let p110 = [cx + hx, cy + hy, cz - hz];
        let p010 = [cx - hx, cy + hy, cz - hz];
        let p001 = [cx - hx, cy - hy, cz + hz];
        let p101 = [cx + hx, cy - hy, cz + hz];
        let p111 = [cx + hx, cy + hy, cz + hz];
        let p011 = [cx - hx, cy + hy, cz + hz];
        vec![
            [p000, p010, p110],
            [p000, p110, p100],
            [p001, p101, p111],
            [p001, p111, p011],
            [p000, p100, p101],
            [p000, p101, p001],
            [p100, p110, p111],
            [p100, p111, p101],
            [p110, p010, p011],
            [p110, p011, p111],
            [p010, p000, p001],
            [p010, p001, p011],
        ]
    };
    let encode = |tris: &[[[f32; 3]; 3]]| {
        let mut bytes = Vec::with_capacity(84 + tris.len() * 50);
        bytes.extend_from_slice(&[0_u8; 80]);
        let tri_count = u32::try_from(tris.len()).unwrap();
        bytes.extend_from_slice(&tri_count.to_le_bytes());
        for tri in tris {
            for _ in 0..3 {
                bytes.extend_from_slice(&0.0_f32.to_le_bytes());
            }
            for pt in tri {
                for c in pt {
                    bytes.extend_from_slice(&c.to_le_bytes());
                }
            }
            bytes.extend_from_slice(&0_u16.to_le_bytes());
        }
        bytes
    };
    let single = box_tris(0.0, 0.0, 10.0, 40.0, 30.0, 20.0);
    std::fs::write(&stl_path, encode(&single)).unwrap();
    let mut pair = box_tris(0.0, 0.0, 5.0, 40.0, 40.0, 10.0);
    pair.extend(box_tris(0.0, 0.0, 15.0, 20.0, 20.0, 10.0));
    std::fs::write(&assy_path, encode(&pair)).unwrap();

    let call = |id: u64, name: &str, arguments: Value| {
        let req = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": "tools/call",
            "params": { "name": name, "arguments": arguments }
        });
        let resp = handle_message(&req.to_string()).unwrap();
        let val: Value = serde_json::from_str(&resp).unwrap();
        assert_eq!(
            val["result"]["isError"],
            Value::Bool(false),
            "{name}: {val}"
        );
        serde_json::from_str::<Value>(val["result"]["content"][0]["text"].as_str().unwrap())
            .unwrap()
    };

    let clean_out = dir.path().join("clean.stl");
    let clean = call(
        12,
        "arc_scan_clean",
        json!({
            "file": stl_path.to_string_lossy(),
            "voxel": 0.5,
            "smooth": 2,
            "fill_holes": true,
            "out": clean_out.to_string_lossy()
        }),
    );
    assert!(clean["report"]["output_tris"].as_u64().unwrap_or(0) > 0);
    assert!(clean_out.is_file());

    let seg = call(
        13,
        "arc_scan_segment",
        json!({ "file": assy_path.to_string_lossy(), "tol": 0.5 }),
    );
    assert!(seg["parts"].as_array().unwrap().len() >= 2);

    let loft = call(
        14,
        "arc_scan_loft",
        json!({ "file": stl_path.to_string_lossy(), "stations": 6, "tol": 0.25 }),
    );
    assert!(loft["stations"].as_array().unwrap().len() >= 4);

    let datum = call(
        15,
        "arc_scan_datum",
        json!({ "file": stl_path.to_string_lossy() }),
    );
    assert_eq!(datum["primary_a"]["label"].as_str(), Some("A"));
    assert_eq!(datum["secondary_b"]["label"].as_str(), Some("B"));
    assert_eq!(datum["tertiary_c"]["label"].as_str(), Some("C"));
}
