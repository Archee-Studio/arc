use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use tempfile::TempDir;

fn arc_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_arc"))
}

fn write_file(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, text).unwrap();
}

#[test]
fn pack_list_add_and_verify_drivetrain_end_to_end() {
    let list_out = Command::new(arc_bin())
        .args(["pack", "list"])
        .output()
        .unwrap();
    assert!(
        list_out.status.success(),
        "{}",
        String::from_utf8_lossy(&list_out.stderr)
    );
    let list_text = String::from_utf8_lossy(&list_out.stdout);
    assert!(list_text.len() < 1024, "list too long: {}", list_text.len());
    assert!(
        list_text.contains("drivetrain | kit | 1p/1r/0t |"),
        "stdout:\n{list_text}"
    );

    let dir = TempDir::new().unwrap();
    write_file(
        dir.path(),
        "Arc.toml",
        "[project]\nname = \"drive-demo\"\n\n[standard]\nprofile = \"ISO\"\nlanguage = \"vi\"\noverlay = \"standards/shop.arcl\"\n",
    );
    write_file(
        dir.path(),
        "standards/shop.arcl",
        "arc 0.1.0\n\npart shop_overlay {\n  note = \"ISO shop defaults\"\n}\n",
    );
    write_file(
        dir.path(),
        "design/main.arcl",
        "arc 0.1.0\n\nuse drivetrain/reducer_kit\n\npart demo {\n  stage = reducer_stage {}\n}\n",
    );

    let before = Command::new(arc_bin())
        .args(["verify", dir.path().to_str().unwrap()])
        .output()
        .unwrap();
    assert!(!before.status.success());
    let before_out = format!(
        "{}{}",
        String::from_utf8_lossy(&before.stdout),
        String::from_utf8_lossy(&before.stderr)
    );
    assert!(
        before_out.contains("run arc pack add drivetrain"),
        "expected missing pack fix:\n{before_out}"
    );

    let add_first = Command::new(arc_bin())
        .args([
            "pack",
            "add",
            "drivetrain",
            "--dir",
            dir.path().to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        add_first.status.success(),
        "stderr:\n{}",
        String::from_utf8_lossy(&add_first.stderr)
    );
    let add_second = Command::new(arc_bin())
        .args([
            "pack",
            "add",
            "drivetrain",
            "--dir",
            dir.path().to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(add_second.status.success());

    let manifest = fs::read_to_string(dir.path().join("Arc.toml")).unwrap();
    assert_eq!(manifest.matches("[[packs]]").count(), 1, "{manifest}");
    let lock = fs::read_to_string(dir.path().join("Arc.lock")).unwrap();
    assert!(lock.contains("language = \"vi\""), "{lock}");
    assert!(lock.contains("overlay = \"standards/shop.arcl\""), "{lock}");
    assert!(lock.contains("source = \"bundled:drivetrain\""), "{lock}");

    let verify = Command::new(arc_bin())
        .args(["verify", dir.path().to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        verify.status.success(),
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&verify.stdout),
        String::from_utf8_lossy(&verify.stderr)
    );
}
