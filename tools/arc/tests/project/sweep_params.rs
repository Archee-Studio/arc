use std::fs;
use std::io::Write as _;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use serde_json::Value;

const SLIDE: &str = "arc 0.1.0

part rail {
  body = block { length = 120 mm, width = 40 mm, height = 10 mm }
}

part stop {
  body = block { length = 20 mm, width = 40 mm, height = 20 mm }
}

part carriage {
  body = block { length = 20 mm, width = 20 mm, height = 20 mm }
}

part slide {
  in stroke = 0 mm
  in gap = 0 mm

  base = rail {}
  blocker = stop {}
  rider = carriage {}

  join blocker on base.body.top { left = 50 mm, front = 0 mm }
  join rider on base.body.top { left = stroke, front = 10 mm, lift = gap }
}
";

const PLATE: &str = "arc 0.1.0

part plate {
  in span = 40 mm
  in depth = 20 mm
  material = \"S235\"
  cad = { general = \"ISO 2768-m\" }
  area_est = span * depth
  body = block { length = span, width = depth, height = 10 mm }
}
";

fn dir(name: &str) -> PathBuf {
    let path = crate::place::own(module_path!()).join(format!("sweep_params_{name}"));
    fs::create_dir_all(&path).unwrap();
    path
}

fn run(args: &[&str]) -> (i32, String, String) {
    let done = Command::new(env!("CARGO_BIN_EXE_arc"))
        .args(args)
        .output()
        .unwrap();
    let stdout = String::from_utf8(done.stdout).unwrap();
    let stderr = String::from_utf8(done.stderr).unwrap();
    (done.status.code().unwrap(), stdout, stderr)
}

fn run_stdin(args: &[&str], input: &str) -> (i32, String, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_arc"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let done = child.wait_with_output().unwrap();
    let stdout = String::from_utf8(done.stdout).unwrap();
    let stderr = String::from_utf8(done.stderr).unwrap();
    (done.status.code().unwrap(), stdout, stderr)
}

#[test]
fn params_overrides_numeric_inputs_from_file_and_stdin() {
    let folder = dir("params");
    let model = folder.join("plate.arcl");
    let params = folder.join("params.json");
    fs::write(&model, PLATE).unwrap();
    fs::write(
        &params,
        r#"{"span": "5 cm", "plate.depth": {"value": 30, "unit": "mm"}}"#,
    )
    .unwrap();
    let model_str = model.to_str().unwrap();
    let params_str = params.to_str().unwrap();

    let (code, out, err) = run(&[
        "read",
        model_str,
        "plate.area_est",
        "--params",
        params_str,
        "--json",
    ]);
    assert_eq!(code, 0, "{err}{out}");
    let rows: Vec<Value> = serde_json::from_str(&out).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["value"], 1500.0);

    let (code, out, err) = run_stdin(
        &[
            "read",
            model_str,
            "plate.area_est",
            "--params",
            "-",
            "--json",
        ],
        r#"{"span": 60, "depth": "10 mm"}"#,
    );
    assert_eq!(code, 0, "{err}{out}");
    let rows: Vec<Value> = serde_json::from_str(&out).unwrap();
    assert_eq!(rows[0]["value"], 600.0);

    assert_eq!(fs::read_to_string(&model).unwrap(), PLATE);
}

#[test]
fn sweep_detects_mid_range_clash_and_passes_with_clearance() {
    let folder = dir("sweep");
    let model = folder.join("slide.arcl");
    fs::write(&model, SLIDE).unwrap();
    let model_str = model.to_str().unwrap();

    let (code, out, err) = run(&[
        "verify",
        model_str,
        "--sweep",
        "stroke=0mm..100mm:20mm",
        "--json",
    ]);
    assert_eq!(code, 1, "{err}{out}");
    let report: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(report["pass"], false);
    assert_eq!(report["verdict"], "violated");
    assert_eq!(report["witness"]["value"].as_f64(), Some(40.0));
    assert_eq!(report["poses_checked"], 6);
    assert_eq!(report["failing_poses"], 2);
    let poses = report["poses"].as_array().unwrap();
    let clashing: Vec<f64> = poses
        .iter()
        .filter(|pose| !pose["clashes"].as_array().unwrap().is_empty())
        .map(|pose| pose["value"].as_f64().unwrap())
        .collect();
    assert_eq!(clashing, vec![40.0, 60.0]);

    let params = folder.join("clear.json");
    fs::write(&params, r#"{"gap": "25 mm"}"#).unwrap();
    let (code, out, err) = run(&[
        "verify",
        model_str,
        "--sweep",
        "stroke=0mm..100mm:20mm",
        "--params",
        params.to_str().unwrap(),
        "--json",
    ]);
    assert_eq!(code, 0, "{err}{out}");
    let report: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(report["pass"], true);
    assert_eq!(report["verdict"], "sampled");
    assert!(report.get("witness").is_none());
    assert_eq!(report["poses_checked"], 6);
    assert_eq!(report["failing_poses"], 0);
}

#[test]
fn light_read_matches_full_read_for_scalar_facts() {
    let folder = dir("light");
    let model = folder.join("plate.arcl");
    fs::write(&model, PLATE).unwrap();
    let model_str = model.to_str().unwrap();

    let (code, light_out, err) = run(&["read", model_str, "plate.area_est", "--why", "--json"]);
    assert_eq!(code, 0, "{err}{light_out}");
    let light_rows: Vec<Value> = serde_json::from_str(&light_out).unwrap();
    assert_eq!(light_rows.len(), 1);

    let (code, full_out, err) = run(&["read", model_str, "plate", "--deep", "--why", "--json"]);
    assert_eq!(code, 0, "{err}{full_out}");
    let full_rows: Vec<Value> = serde_json::from_str(&full_out).unwrap();
    let full_row = full_rows
        .iter()
        .find(|row| row["path"] == "plate.area_est")
        .unwrap();

    assert_eq!(light_rows[0]["value"], full_row["value"]);
    assert_eq!(light_rows[0]["unit"], full_row["unit"]);
    assert_eq!(light_rows[0]["formula"], full_row["formula"]);
}

#[test]
fn against_score_json_and_rule_routing_work() {
    let folder = dir("against");
    let model = folder.join("plate.arcl");
    let sheet = folder.join("plate.dxf");
    let rules = folder.join("custom.arql");
    fs::write(&model, PLATE).unwrap();
    fs::write(
        &rules,
        "arc 0.1.0\n\nrule non_empty {\n  for b in block\n  check b.length > 0 mm\n}\n",
    )
    .unwrap();
    let model_str = model.to_str().unwrap();
    let sheet_str = sheet.to_str().unwrap();
    let rules_str = rules.to_str().unwrap();

    let (code, out, err) = run(&["render", model_str, "--to", "dxf", "-o", sheet_str]);
    assert_eq!(code, 0, "{err}{out}");

    let (code, out, err) = run(&[
        "verify",
        model_str,
        "--against",
        sheet_str,
        "--score",
        "--json",
    ]);
    assert_eq!(code, 0, "{err}{out}");
    let report: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(report["pass"], true);
    assert!(report["against"]["score"].is_number(), "{out}");
    assert!(report["against"]["views"].is_array(), "{out}");

    let (code, out, err) = run(&["verify", model_str, "--against", sheet_str, "--score"]);
    assert_eq!(code, 0, "{err}{out}");
    assert!(out.contains("score "), "{out}");

    let (code, out, err) = run(&["verify", sheet_str, rules_str]);
    assert_eq!(code, 0, "{err}{out}");
    assert!(out.contains("checked:"), "{out}");
    assert!(!out.contains("holds no `change`"), "{out}");
}

#[test]
fn read_sig_and_impact_report_interface_and_dependency_cone() {
    let folder = dir("inspect");
    let model = folder.join("plate.arcl");
    fs::write(&model, PLATE).unwrap();
    let model_str = model.to_str().unwrap();

    let (code, sig_out, sig_err) = run(&["read", model_str, "--sig", "--json"]);
    assert_eq!(code, 0, "{sig_err}{sig_out}");
    let sig: Value = serde_json::from_str(&sig_out).unwrap();
    assert!(sig.as_array().is_some_and(|parts| !parts.is_empty()));

    let (code, imp_out, imp_err) = run(&["read", model_str, "--impact", "span", "--json"]);
    assert_eq!(code, 0, "{imp_err}{imp_out}");
    let imp: Value = serde_json::from_str(&imp_out).unwrap();
    assert!(
        imp["facts"]
            .as_array()
            .is_some_and(|facts| facts.iter().any(|fact| fact == "plate.area_est")),
        "expected plate.area_est in impact cone: {imp_out}"
    );
    assert!(
        imp["facts"]
            .as_array()
            .is_some_and(|facts| facts.iter().any(|fact| fact == "plate.body.length")),
        "expected plate.body.length in impact cone: {imp_out}"
    );
}
