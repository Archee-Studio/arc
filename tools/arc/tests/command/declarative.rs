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
fn declarative_rearch_combines_pack_tsv_symbols_and_overlay_end_to_end() {
    let dir = TempDir::new().unwrap();
    write_file(
        dir.path(),
        "Arc.toml",
        "[project]\nname = \"declarative-demo\"\n\n[standard]\nprofile = \"TCVN\"\nlanguage = \"vi\"\noverlay = \"standards/shop.arcl\"\n",
    );
    write_file(
        dir.path(),
        "standards/shop.arcl",
        "arc 0.1.0\n\npart shop_overlay {\n  note = \"TCVN shop defaults\"\n}\n",
    );
    write_file(
        dir.path(),
        "design/main.arcl",
        r#"arc 0.1.0

use drivetrain/reducer_kit
use std/coupling
use std/bearing
use std/seal

part declarative_demo {
  stage = reducer_stage {}
  couple = jaw_coupling { d = 35 mm }
  brg = bearing { size = "6207" }
  lip = seal { d = 35 mm, outside = 52 mm, width = 7 mm }

  join couple on stage.input_shaft.body { across = 320 mm }
  join brg on stage.input_shaft.body { across = -220 mm }
  join lip on stage.input_shaft.body { across = -340 mm }

  cad = {
    views = ["front", "section"]
    overlay = {
      front = [
        { line = [[-10 mm, 0 mm], [10 mm, 0 mm]], ink = "phantom" },
        { line = [[0 mm, -10 mm], [0 mm, 10 mm]], ink = "cut" },
      ]
    }
  }
}
"#,
    );

    let add = Command::new(arc_bin())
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
        add.status.success(),
        "pack add failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&add.stdout),
        String::from_utf8_lossy(&add.stderr)
    );

    let manifest = fs::read_to_string(dir.path().join("Arc.toml")).unwrap();
    assert!(manifest.contains("profile = \"TCVN\""), "{manifest}");
    assert!(manifest.contains("language = \"vi\""), "{manifest}");
    assert!(manifest.contains("name = \"drivetrain\""), "{manifest}");
    let lock = fs::read_to_string(dir.path().join("Arc.lock")).unwrap();
    assert!(lock.contains("source = \"bundled:drivetrain\""), "{lock}");

    let verify = Command::new(arc_bin())
        .args(["verify", dir.path().to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        verify.status.success(),
        "verify failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&verify.stdout),
        String::from_utf8_lossy(&verify.stderr)
    );

    let main_arcl = dir.path().join("design/main.arcl");
    let out_dir = dir.path().join("out");
    fs::create_dir_all(&out_dir).unwrap();
    let render = Command::new(arc_bin())
        .args([
            "render",
            main_arcl.to_str().unwrap(),
            "--to",
            "dxf,pdf,step",
            "--out",
            out_dir.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        render.status.success(),
        "render failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&render.stdout),
        String::from_utf8_lossy(&render.stderr)
    );

    for ext in ["dxf", "pdf", "step"] {
        let path = out_dir.join(format!("main.{ext}"));
        let meta = fs::metadata(&path)
            .unwrap_or_else(|e| panic!("missing rendered file {}: {e}", path.display()));
        assert!(meta.len() > 0, "empty rendered file {}", path.display());
    }
    let dxf = fs::read_to_string(out_dir.join("main.dxf")).unwrap();
    assert!(dxf.contains("PHANTOM"), "expected PHANTOM layer in DXF");
    assert!(dxf.contains("CUT"), "expected CUT layer in DXF");
}
