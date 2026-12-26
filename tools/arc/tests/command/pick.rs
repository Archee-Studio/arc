use std::fs;
use std::process::Command;

use serde_json::Value;

fn run_arc(args: &[&str]) -> (i32, String, String) {
    let done = Command::new(env!("CARGO_BIN_EXE_arc"))
        .args(args)
        .output()
        .unwrap();
    (
        done.status.code().unwrap_or(2),
        String::from_utf8(done.stdout).unwrap(),
        String::from_utf8(done.stderr).unwrap(),
    )
}

#[test]
fn arc_pick_hits_arcl_and_dxf_with_norm_and_json_cap() {
    let dir = crate::place::own(module_path!()).join("pick_cmd");
    fs::create_dir_all(&dir).unwrap();
    let arcl = dir.join("block.arcl");
    fs::write(
        &arcl,
        "arc 0.1.0\npart block_p {\n  body = block { length = 80 mm, width = 40 mm, height = 20 mm }\n}\n",
    )
    .unwrap();

    let (code, json_out, err) = run_arc(&[
        "pick",
        arcl.to_str().unwrap(),
        "--at",
        "0.5,0.5",
        "--norm",
        "--nearest",
        "--limit",
        "3",
        "--json",
    ]);
    assert_eq!(code, 0, "{json_out}{err}");
    assert!(json_out.len() <= 2048, "len={}", json_out.len());
    let parsed: Value = serde_json::from_str(&json_out).unwrap();
    assert_eq!(parsed["norm"], true);
    assert!(parsed["hits"].as_array().is_some_and(|h| !h.is_empty()));
    let at_x = parsed["at_mm"][0].as_f64().unwrap();
    let at_y = parsed["at_mm"][1].as_f64().unwrap();
    assert!(at_x > 0.0 && at_y > 0.0);

    let (code, text_out, err) = run_arc(&[
        "pick",
        arcl.to_str().unwrap(),
        "--at",
        &format!("{at_x},{at_y}"),
        "--radius",
        "250",
    ]);
    assert_eq!(code, 0, "{text_out}{err}");
    assert!(text_out.len() <= 2048, "len={}", text_out.len());
    assert!(text_out.contains("pick ("), "{text_out}");

    let (code, miss_out, err) = run_arc(&[
        "pick",
        arcl.to_str().unwrap(),
        "--at",
        "9999,9999",
        "--radius",
        "5",
        "--json",
    ]);
    assert_eq!(code, 0, "{miss_out}{err}");
    let missed: Value = serde_json::from_str(&miss_out).unwrap();
    assert_eq!(missed["total_in_radius"], 0);
    assert_eq!(missed["hits"].as_array().map(Vec::len), Some(0));

    let dxf = dir.join("block.dxf");
    let (code, render_out, err) = run_arc(&[
        "render",
        arcl.to_str().unwrap(),
        "--to",
        "dxf",
        "-o",
        dxf.to_str().unwrap(),
    ]);
    assert_eq!(code, 0, "{render_out}{err}");
    assert!(dxf.is_file());

    let (code, dxf_json, err) = run_arc(&[
        "pick",
        dxf.to_str().unwrap(),
        "--at",
        "0.5,0.5",
        "--norm",
        "--nearest",
        "--json",
    ]);
    assert_eq!(code, 0, "{dxf_json}{err}");
    assert!(dxf_json.len() <= 2048, "len={}", dxf_json.len());
    let dxf_parsed: Value = serde_json::from_str(&dxf_json).unwrap();
    assert!(dxf_parsed["hits"].as_array().is_some_and(|h| !h.is_empty()));
}
