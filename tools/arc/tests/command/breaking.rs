use std::fs;
use std::path::PathBuf;
use std::process::Command;

use serde_json::Value;
use tempfile::TempDir;

fn arc_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_arc"))
}

fn write_arcl(dir: &TempDir, name: &str, body: &str) -> PathBuf {
    let path = dir.path().join(name);
    fs::write(&path, body).unwrap();
    path
}

#[test]
fn breaking_cli_classifies_patch_minor_major_and_missing() {
    let dir = TempDir::new().unwrap();
    let old = write_arcl(
        &dir,
        "old.arcl",
        "arc 0.1.0\n\npart alpha {\n  in width = 10 mm\n  in dia = 20 mm h7\n  let inner = width + 1 mm\n  span = inner\n  join a, b on a\n}\n",
    );
    let new_patch = write_arcl(
        &dir,
        "new_patch.arcl",
        "arc 0.1.0\n\npart alpha {\n  in dia = 20 mm h7\n  in width = 10 mm\n  let inner = width + 2 mm\n  span = inner\n  join a, b on a\n}\n",
    );
    let new_minor = write_arcl(
        &dir,
        "new_minor.arcl",
        "arc 0.1.0\n\npart alpha {\n  in width = 10 mm\n  in dia = 20 mm h7\n  in margin = 2 mm\n  let inner = width + 1 mm\n  span = inner\n  extra = margin\n  join a, b on a\n}\n",
    );
    let new_major = write_arcl(
        &dir,
        "new_major.arcl",
        "arc 0.1.0\n\npart alpha {\n  in width = 10 mm\n  in dia = 20 mm g6\n  let inner = width + 1 mm\n  span = inner\n  join a, b on a\n}\n",
    );

    let patch_out = Command::new(arc_bin())
        .args([
            "breaking",
            old.to_str().unwrap(),
            new_patch.to_str().unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(
        patch_out.status.code(),
        Some(0),
        "stderr:\n{}",
        String::from_utf8_lossy(&patch_out.stderr)
    );
    let patch_json: Value = serde_json::from_slice(&patch_out.stdout).unwrap();
    assert_eq!(patch_json["impact"], "patch");

    let minor_out = Command::new(arc_bin())
        .args([
            "breaking",
            old.to_str().unwrap(),
            new_minor.to_str().unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(
        minor_out.status.code(),
        Some(0),
        "stderr:\n{}",
        String::from_utf8_lossy(&minor_out.stderr)
    );
    let minor_json: Value = serde_json::from_slice(&minor_out.stdout).unwrap();
    assert_eq!(minor_json["impact"], "minor");

    let major_out = Command::new(arc_bin())
        .args([
            "breaking",
            old.to_str().unwrap(),
            new_major.to_str().unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(
        major_out.status.code(),
        Some(1),
        "stderr:\n{}",
        String::from_utf8_lossy(&major_out.stderr)
    );
    let major_json: Value = serde_json::from_slice(&major_out.stdout).unwrap();
    assert_eq!(major_json["impact"], "major");
    assert!(
        major_json["changes"]
            .as_array()
            .is_some_and(|items| !items.is_empty()),
        "{major_json}"
    );

    let missing_out = Command::new(arc_bin())
        .args([
            "breaking",
            dir.path().join("missing.arcl").to_str().unwrap(),
            new_patch.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(missing_out.status.code(), Some(2));
}
