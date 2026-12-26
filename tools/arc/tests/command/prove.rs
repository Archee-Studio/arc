use std::fs;
use std::process::Command;

use arc::{SCHEMA_VERSION, VerificationCertificate, verify_certificate_hash};
use serde_json::Value;

fn run_arc(args: &[&str]) -> (i32, String) {
    let done = Command::new(env!("CARGO_BIN_EXE_arc"))
        .args(args)
        .output()
        .unwrap();
    let text = [done.stdout, done.stderr].concat();
    (
        done.status.code().unwrap_or(2),
        String::from_utf8(text).unwrap(),
    )
}

#[test]
fn verify_prove_writes_tamper_evident_certificate() {
    let dir = crate::place::own(module_path!()).join("prove_cert");
    fs::create_dir_all(&dir).unwrap();
    let design = dir.join("block.arcl");
    let cert_path = dir.join("verify.cert.json");
    fs::write(
        &design,
        "arc 0.1.0\npart block_part {\n  in span = 40 mm\n  in wide = 20 mm\n  body = block { length = span, width = wide, height = 10 mm }\n  check span >= 20 mm\n  check wide <= 50 mm\n}\n",
    )
    .unwrap();

    let (code, out) = run_arc(&[
        "verify",
        design.to_str().unwrap(),
        "--prove",
        "--cert",
        cert_path.to_str().unwrap(),
    ]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("prove:"), "{out}");
    assert!(out.contains("certificate:"), "{out}");

    let raw = fs::read_to_string(&cert_path).unwrap();
    let cert: VerificationCertificate = serde_json::from_str(&raw).unwrap();
    assert_eq!(cert.schema_version, SCHEMA_VERSION);
    assert!(cert.passed);
    assert_eq!(cert.checks_total, 2);
    assert_eq!(cert.checks_passed, 2);
    assert!(!cert.interval_proofs.is_empty());
    assert!(verify_certificate_hash(&cert));

    let (code, json_out) = run_arc(&["verify", design.to_str().unwrap(), "--prove", "--json"]);
    assert_eq!(code, 0, "{json_out}");
    let parsed: Value = serde_json::from_str(&json_out).unwrap();
    assert!(parsed["proofs"].is_array());
}

#[test]
fn verify_prove_refutes_contradictory_check_bounds() {
    let dir = crate::place::own(module_path!()).join("prove_sat");
    fs::create_dir_all(&dir).unwrap();
    let design = dir.join("unsat.arcl");
    fs::write(
        &design,
        "arc 0.1.0\npart unsat {\n  in d = 45 mm\n  body = cylinder { d = d, length = 20 mm }\n  check d >= 50 mm\n  check d <= 40 mm\n}\n",
    )
    .unwrap();

    let (code, out) = run_arc(&["verify", design.to_str().unwrap(), "--prove"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("unsatisfiable bounds"), "{out}");
}

#[test]
fn clash_surfaces_escape_vector_and_depth_in_text_and_cert() {
    let dir = crate::place::own(module_path!()).join("clash_escape");
    fs::create_dir_all(&dir).unwrap();
    let design = dir.join("overlap.arcl");
    let cert_path = dir.join("clash.cert.json");
    fs::write(
        &design,
        "arc 0.1.0\npart cube {\n  body = block { length = 20 mm, width = 20 mm, height = 10 mm }\n}\npart duo {\n  base = block { length = 60 mm, width = 60 mm, height = 10 mm }\n  a = cube {}\n  b = cube {}\n  join a on base.top { at = 0 mm }\n  join b on base.top { at = 5 mm }\n}\n",
    )
    .unwrap();

    let (code, out) = run_arc(&[
        "verify",
        design.to_str().unwrap(),
        "--prove",
        "--cert",
        cert_path.to_str().unwrap(),
    ]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("escape: move duo.a by +"), "{out}");
    assert!(out.contains("(depth "), "{out}");

    let raw = fs::read_to_string(&cert_path).unwrap();
    let cert: VerificationCertificate = serde_json::from_str(&raw).unwrap();
    assert!(!cert.passed);
    assert!(!cert.clashes.is_empty());
    assert!(cert.clashes[0].depth_mm.is_some());
    assert!(cert.clashes[0].escape.is_some());
    assert!(verify_certificate_hash(&cert));
}
