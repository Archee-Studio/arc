use std::fs;

use tempfile::TempDir;

use super::{Output, run_path};

const PASS_FILE: &str = "\
arc 0.2.0

export part bar(bore = 30 mm, outer = 60 mm) {
  body = cylinder { d = outer, length = 20 mm }
  check outer > bore, \"outer must clear bore\"

  test bore_clearance {
    check outer - bore >= 10 mm
  }
}
";

const FAIL_FILE: &str = "\
arc 0.2.0

export part bar(bore = 50 mm, outer = 60 mm) {
  test bad_wall {
    check outer - bore >= 20 mm, \"wall too thin\"
  }
}
";

const SWEEP_INLINE_FILE: &str = "\
arc 0.2.0

export part collar(outer = 60 mm) {
  test envelope {
    check all([b < outer for b in [30 mm, 40 mm, 50 mm]])
  }
}
";

const SWEEP_INLINE_FAIL_FILE: &str = "\
arc 0.2.0

export part collar(outer = 45 mm) {
  test envelope_fail {
    check all([b < outer for b in [30 mm, 40 mm, 50 mm]])
  }
}
";

#[test]
fn discovers_and_runs_tests_in_parallel_with_filter_and_json() {
    let tmp = TempDir::new().expect("tempdir");
    fs::write(tmp.path().join("pass.arcl"), PASS_FILE).expect("write pass");
    fs::write(tmp.path().join("fail.test.arcl"), FAIL_FILE).expect("write fail");
    let dir = tmp.path().to_string_lossy().into_owned();

    let (all_out, all_ok) = run_path(&dir, None, &[], Output::Text).expect("run all");
    assert!(!all_ok, "{all_out}");
    assert!(all_out.contains("running 2 tests"), "{all_out}");
    assert!(all_out.contains("1 passed; 1 failed"), "{all_out}");
    assert!(all_out.contains("wall too thin"), "{all_out}");

    let (flt_out, flt_ok) = run_path(&dir, Some("bore"), &[], Output::Text).expect("run filtered");
    assert!(flt_ok, "{flt_out}");
    assert!(flt_out.contains("running 1 tests"), "{flt_out}");
    assert!(flt_out.contains("1 passed; 0 failed"), "{flt_out}");

    let (json_out, json_ok) =
        run_path(&dir, Some("bad_wall"), &[], Output::Json).expect("run json");
    assert!(!json_ok);
    let parsed: serde_json::Value = serde_json::from_str(&json_out).expect("parse json");
    assert_eq!(parsed["pass"], false);
    assert_eq!(parsed["failed"], 1);
    assert_eq!(parsed["passed"], 0);
}

#[test]
fn runs_cli_sweep_grid_and_inline_list_sweep() {
    let tmp = TempDir::new().expect("tempdir");
    let pass_path = tmp.path().join("pass.arcl");
    fs::write(&pass_path, PASS_FILE).expect("write pass");
    let pass_str = pass_path.to_string_lossy().into_owned();

    let sweep_ok_spec = vec!["bore=30mm,40mm,50mm".to_owned()];
    let (ok_out, ok) = run_path(&pass_str, None, &sweep_ok_spec, Output::Text).expect("sweep ok");
    assert!(ok, "{ok_out}");
    assert!(ok_out.contains("3 passed; 0 failed"), "{ok_out}");

    let sweep_fail_spec = vec!["bore=30mm,40mm,70mm".to_owned()];
    let (fail_out, fail_ok) =
        run_path(&pass_str, None, &sweep_fail_spec, Output::Text).expect("sweep fail");
    assert!(!fail_ok, "{fail_out}");
    assert!(fail_out.contains("2 passed; 1 failed"), "{fail_out}");
    assert!(fail_out.contains("bore=70 mm"), "{fail_out}");

    let inline_ok = tmp.path().join("inline_ok.arcl");
    fs::write(&inline_ok, SWEEP_INLINE_FILE).expect("write inline ok");
    let (in_out, in_ok) =
        run_path(&inline_ok.to_string_lossy(), None, &[], Output::Text).expect("inline ok");
    assert!(in_ok, "{in_out}");
    assert!(in_out.contains("[PASS] b=30 mm"), "{in_out}");
    assert!(in_out.contains("[PASS] b=50 mm"), "{in_out}");

    let inline_fail = tmp.path().join("inline_fail.arcl");
    fs::write(&inline_fail, SWEEP_INLINE_FAIL_FILE).expect("write inline fail");
    let (inf_out, inf_ok) =
        run_path(&inline_fail.to_string_lossy(), None, &[], Output::Text).expect("inline fail");
    assert!(!inf_ok, "{inf_out}");
    assert!(inf_out.contains("[PASS] b=30 mm"), "{inf_out}");
    assert!(inf_out.contains("[FAIL] b=50 mm"), "{inf_out}");
}
