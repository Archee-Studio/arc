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
fn arc_sig_maps_directory_and_filters() {
    let dir = crate::place::own(module_path!()).join("dx_sig");
    let sub = dir.join("sub");
    fs::create_dir_all(&sub).unwrap();
    fs::write(
        dir.join("base.arcl"),
        "arc 0.1.0\npart base {\n  in w = 50 mm\n  body = block { length = w, width = 30 mm, height = 10 mm }\n  check w >= 20 mm\n}\n",
    )
    .unwrap();
    fs::write(
        sub.join("peg.arcl"),
        "arc 0.1.0\npart peg {\n  in d = 10 mm\n  body = cylinder { d = d, length = 20 mm }\n  join body on body\n}\n",
    )
    .unwrap();

    let (code, out, err) = run_arc(&["sig", dir.to_str().unwrap()]);
    assert_eq!(code, 0, "{err}");
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 2, "{out}");
    assert!(lines[0].contains("base.arcl::base(w = 50 mm) -> [body] | 1 checks | 0 joins"));
    assert!(lines[1].contains("sub/peg.arcl::peg(d = 10 mm) -> [body] | 0 checks | 1 joins"));

    let (code, filtered, err) = run_arc(&["sig", dir.to_str().unwrap(), "--filter", "peg"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(filtered.lines().count(), 1, "{filtered}");

    let (code, json_out, err) = run_arc(&["sig", dir.to_str().unwrap(), "--json"]);
    assert_eq!(code, 0, "{err}");
    let parsed: Value = serde_json::from_str(&json_out).unwrap();
    assert_eq!(parsed.as_array().map(Vec::len), Some(2));
}

#[test]
fn arc_verify_brief_and_audit_work_in_text_and_json() {
    let dir = crate::place::own(module_path!()).join("dx_brief_audit");
    fs::create_dir_all(&dir).unwrap();
    let design = dir.join("block.arcl");
    fs::write(
        &design,
        "arc 0.1.0\npart block_p {\n  in span = 40 mm given \"brief\"\n  in wall = 10 mm\n  body = block { length = span, width = 30 mm, height = wall }\n  check span >= 35 mm\n  check wall >= 5 mm\n}\n",
    )
    .unwrap();

    let (code, out, err) = run_arc(&["verify", design.to_str().unwrap(), "--brief"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.lines().count() <= 18, "{out}");
    assert!(out.contains("PASS | checks 2/2 | clashes 0"), "{out}");

    let (code, json_out, err) = run_arc(&["verify", design.to_str().unwrap(), "--brief", "--json"]);
    assert_eq!(code, 0, "{json_out}{err}");
    let brief: Value = serde_json::from_str(&json_out).unwrap();
    assert_eq!(brief["status"], "PASS");
    assert_eq!(brief["checks_passed"], 2);
    assert_eq!(brief["checks_total"], 2);

    let (code, audit_out, err) = run_arc(&["verify", design.to_str().unwrap(), "--audit"]);
    assert_eq!(code, 0, "{audit_out}{err}");
    assert!(audit_out.contains("provenance_pct"), "{audit_out}");
    assert!(audit_out.contains("50.0%"), "{audit_out}");
    assert!(audit_out.contains("check_density"), "{audit_out}");

    let (code, audit_json, err) =
        run_arc(&["verify", design.to_str().unwrap(), "--audit", "--json"]);
    assert_eq!(code, 0, "{audit_json}{err}");
    let audit: Value = serde_json::from_str(&audit_json).unwrap();
    assert_eq!(audit["inputs_total"], 2);
    assert_eq!(audit["provenance_tagged"], 1);
    assert_eq!(audit["checks_total"], 2);
    assert_eq!(audit["magic_length_literals"], 3);
}

#[test]
fn arc_fmt_check_and_width_roundtrip() {
    let dir = crate::place::own(module_path!()).join("dx_fmt");
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("plate.arcl");
    fs::write(
        &file,
        "arc 0.1.0\n\npart plate {\n  body = block { length = 200 mm, width = 150 mm, height = 25 mm, chamfer = 2 mm, material = \"steel\" }\n}\n",
    )
    .unwrap();

    let (code, out, err) = run_arc(&["fmt", "--check", "--width", "60", file.to_str().unwrap()]);
    assert_eq!(code, 1, "expected drift exit 1: out={out} err={err}");
    assert!(out.contains("plate.arcl"), "{out}");

    let (code, out, err) = run_arc(&["fmt", "--width", "60", file.to_str().unwrap()]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains("formatted"), "{out}");

    let (code, out, err) = run_arc(&["fmt", "--check", "--width", "60", file.to_str().unwrap()]);
    assert_eq!(code, 0, "expected clean exit 0: out={out} err={err}");
    assert!(out.is_empty(), "{out}");
}

#[test]
fn arc_verify_all_errors_flag_is_accepted() {
    let dir = crate::place::own(module_path!()).join("dx_all_errors");
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("ok.arcl");
    fs::write(
        &file,
        "arc 0.1.0\npart ok {\n  in w = 30 mm\n  body = block { length = w, width = 20 mm, height = 10 mm }\n}\n",
    )
    .unwrap();
    let (code, out, err) = run_arc(&["verify", file.to_str().unwrap(), "--all-errors"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains("pass:"), "{out}");
}
