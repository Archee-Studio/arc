use std::fs;

use tempfile::TempDir;

use super::{DEFAULT_TOL, Mode, Output, Snapshot, run, run_snapshot};

const SAMPLE: &str = "\
arc 0.2.0

export part block_part(w = 40 mm, h = 20 mm, t = 10 mm) {
  material = \"C45\"
  body = block { length = w, width = h, height = t }
  check w > h
  check t > 0 mm
}
";

const SAMPLE_COMMENT_ONLY: &str = "\
arc 0.2.0
// pure comment edit with formatting change
export part block_part(
  w = 40.0mm,
  h = 20mm,
  t = 10 mm
) {
  material = \"C45\" // steel
  body = block { length = w, width = h, height = t }
  check w > h
  check t > 0 mm
}
";

const SAMPLE_CHANGED: &str = "\
arc 0.2.0

export part block_part(w = 50 mm, h = 20 mm, t = 10 mm) {
  material = \"C45\"
  body = block { length = w, width = h, height = t }
  check w > h
  check t > 0 mm
}
";

#[test]
fn snapshot_update_and_check_ignore_comments_and_catch_drift() {
    let tmp = TempDir::new().expect("tempdir");
    let file = tmp.path().join("block.arcl");
    fs::write(&file, SAMPLE).expect("write block");
    let file_str = file.to_string_lossy().into_owned();

    let (upd_out, upd_ok) =
        run_snapshot(&file_str, Mode::Update, None, DEFAULT_TOL, Output::Text).expect("update");
    assert!(upd_ok, "{upd_out}");
    let snap_path = tmp.path().join("arc.snap.json");
    assert!(snap_path.exists());
    let snap: Snapshot =
        serde_json::from_str(&fs::read_to_string(&snap_path).expect("read snap")).expect("parse");
    assert_eq!(snap.schema, "arc.snapshot/v1");
    assert_eq!(snap.bom.get("block"), Some(&1));
    assert_eq!(snap.checks_passed.len(), 2);
    assert!(snap.checks_failed.is_empty());
    assert_eq!(snap.parts.len(), 1);
    assert!(snap.parts[0].volume_mm3 > 0.0);
    assert!(snap.parts[0].surface_area_mm2 > 0.0);
    assert!(snap.parts[0].mass_kg.is_some());

    let (ok_out, ok) =
        run_snapshot(&file_str, Mode::Check, None, DEFAULT_TOL, Output::Text).expect("check");
    assert!(ok, "{ok_out}");
    assert!(ok_out.contains("snapshot ok"), "{ok_out}");

    fs::write(&file, SAMPLE_COMMENT_ONLY).expect("write comment edit");
    let (cmt_out, cmt_ok) = run_snapshot(&file_str, Mode::Check, None, DEFAULT_TOL, Output::Text)
        .expect("check comment");
    assert!(
        cmt_ok,
        "comment-only edit must pass snapshot check:\n{cmt_out}"
    );

    fs::write(&file, SAMPLE_CHANGED).expect("write changed");
    let (drift_out, drift_ok) =
        run_snapshot(&file_str, Mode::Check, None, DEFAULT_TOL, Output::Text).expect("check drift");
    assert!(!drift_ok, "dimension change must fail snapshot check");
    assert!(drift_out.contains("semantic_sha256"), "{drift_out}");
    assert!(drift_out.contains("volume_mm3"), "{drift_out}");
}

#[test]
fn snapshot_requires_mode_flag() {
    let args = super::Args {
        file: "missing.arcl".to_owned(),
        update: false,
        check: false,
        out: None,
        tol: DEFAULT_TOL,
        json: false,
    };
    let err = run(args).expect_err("must require --update or --check");
    assert!(err.contains("--update"), "{err}");
}
