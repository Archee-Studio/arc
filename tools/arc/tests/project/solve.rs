use std::fs;
use std::path::PathBuf;
use std::process::Command;

use serde_json::Value;

const PLATE_WALL: &str = r#"arc 0.1.0

part bracket {
  in wall = 10 mm
  material = "S235"
  density = 7850 kg/m^3
  est_mass = 100 mm * 50 mm * wall * density
  body = block { length = 100 mm, width = 50 mm, height = wall }
  check wall >= 6 mm, "too thin"
  check wall <= 14 mm, "too thick"
  check est_mass <= 0.5 kg, "too heavy"
}
"#;

const CATALOG: &str = r#"arc 0.1.0

part frame {
  in code = "6204"
  in bore = 25 mm
  material = "S235"
  body = block { length = 80 mm, width = bore, height = 10 mm }
  check bore >= 20 mm, "bore too small"
  check bore <= 35 mm, "bore too large"
  check code == "6205" or code == "6305", "unsupported code"
}
"#;

const IMPOSSIBLE: &str = r#"arc 0.1.0

part impossible {
  in wall = 5 mm
  material = "S235"
  body = block { length = 60 mm, width = 40 mm, height = wall }
  check wall >= 12 mm, "needs thicker wall"
  check wall <= 10 mm, "upper limit"
}
"#;

const BROKEN_PART: &str = "arc 0.1.0\n\npart broken {\n  x = \n}\n";

const CASCADE_PART: &str = r#"arc 0.1.0

part demo {
  in wall = 2 mm
  a = block { length = 20 mm, width = 20 mm, height = 20 mm }
  b = block { length = 20 mm, width = 20 mm, height = 20 mm }
  join b on a.top { left = 0 mm, front = 0 mm }
  check wall >= 10 mm, "wall too thin"
  check wall >= 20 mm, "wall far too thin"
}
"#;

const CASCADE_RULE: &str = r#"arc 0.1.0

rule min_wall {
  for p in demo
  check p.wall >= 15 mm
}
"#;

fn dir(name: &str) -> PathBuf {
    let path = crate::place::own(module_path!()).join(format!("solve_{name}"));
    if path.exists() {
        fs::remove_dir_all(&path).unwrap();
    }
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

#[test]
fn solve_finds_feasible_interval_and_min_mass_candidate() {
    let folder = dir("interval");
    let model = folder.join("bracket.arcl");
    let rules = folder.join("rules.arql");
    fs::write(&model, PLATE_WALL).unwrap();
    fs::write(
        &rules,
        "arc 0.1.0\n\nrule height_cap {\n  for b in block\n  check b.height <= 12 mm\n}\n",
    )
    .unwrap();
    let model_str = model.to_str().unwrap();
    let rules_str = rules.to_str().unwrap();

    let (code, out, err) = run(&[
        "verify",
        model_str,
        rules_str,
        "--solve",
        "wall=2mm..18mm:1mm",
        "--json",
    ]);
    assert_eq!(code, 0, "{err}{out}");
    let report: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(report["pass"], true);
    assert_eq!(report["param"], "wall");
    assert_eq!(report["total_checked"], 17);
    assert_eq!(report["passing_count"], 7);
    assert_eq!(report["feasible_range"]["min"].as_f64(), Some(6.0));
    assert_eq!(report["feasible_range"]["max"].as_f64(), Some(12.0));
    assert_eq!(report["best"]["value"].as_f64(), Some(6.0));
    assert!(report["best"]["mass_kg"].as_f64().unwrap() > 0.0);
    assert_eq!(report["best"]["clashes"], 0);
    assert_eq!(report["top"].as_array().unwrap().len(), 5);

    let (code_txt, out_txt, err_txt) = run(&[
        "verify",
        model_str,
        rules_str,
        "--solve",
        "wall=2mm..18mm:1mm",
    ]);
    assert_eq!(code_txt, 0, "{err_txt}{out_txt}");
    assert!(
        out_txt.contains("pass: wall solved (7/17 feasible)"),
        "{out_txt}"
    );
    assert!(
        out_txt.contains("feasible range: 6 mm .. 12 mm"),
        "{out_txt}"
    );
    assert!(out_txt.contains("best: wall = 6 mm"), "{out_txt}");
}

#[test]
fn solve_supports_discrete_list_and_auto_step() {
    let folder = dir("discrete");
    let model = folder.join("frame.arcl");
    fs::write(&model, CATALOG).unwrap();
    let model_str = model.to_str().unwrap();

    let (code, out, err) = run(&[
        "verify",
        model_str,
        "--solve",
        "code=6204,6205,6305,6306",
        "--json",
    ]);
    assert_eq!(code, 0, "{err}{out}");
    let report: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(report["pass"], true);
    assert_eq!(report["total_checked"], 4);
    assert_eq!(report["passing_count"], 2);
    assert_eq!(report["best"]["display"], "6205");

    let params = folder.join("code.json");
    fs::write(&params, r#"{"bore": "30 mm"}"#).unwrap();
    let (code_num, out_num, err_num) = run(&[
        "verify",
        model_str,
        "--solve",
        "bore=15mm,20mm,30mm,40mm",
        "--json",
    ]);
    assert_eq!(code_num, 1, "{err_num}{out_num}");
    let num_report: Value = serde_json::from_str(&out_num).unwrap();
    assert_eq!(num_report["total_checked"], 4);
    assert_eq!(num_report["passing_count"], 0);
    assert_eq!(num_report["near_miss"]["value"].as_f64(), Some(20.0));

    let fixed_model = folder.join("bracket.arcl");
    fs::write(&fixed_model, PLATE_WALL).unwrap();
    let (code_auto, out_auto, err_auto) = run(&[
        "verify",
        fixed_model.to_str().unwrap(),
        "--solve",
        "wall=2mm..18mm",
        "--json",
    ]);
    assert_eq!(code_auto, 0, "{err_auto}{out_auto}");
    let auto_report: Value = serde_json::from_str(&out_auto).unwrap();
    assert_eq!(auto_report["total_checked"], 17);
    assert_eq!(auto_report["pass"], true);
    assert_eq!(auto_report["feasible_range"]["min"].as_f64(), Some(6.0));
}

#[test]
fn solve_reports_closest_near_miss_when_infeasible() {
    let folder = dir("infeasible");
    let model = folder.join("impossible.arcl");
    fs::write(&model, IMPOSSIBLE).unwrap();
    let model_str = model.to_str().unwrap();

    let (code, out, err) = run(&[
        "verify",
        model_str,
        "--solve",
        "wall=4mm..16mm:2mm",
        "--json",
    ]);
    assert_eq!(code, 1, "{err}{out}");
    let report: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(report["pass"], false);
    assert_eq!(report["passing_count"], 0);
    assert_eq!(report["total_checked"], 7);
    let failed = report["near_miss"]["failed_checks"].as_array().unwrap();
    assert_eq!(failed.len(), 1, "{out}");

    let (code_txt, out_txt, err_txt) = run(&["verify", model_str, "--solve", "wall=4mm..16mm:2mm"]);
    assert_eq!(code_txt, 1, "{err_txt}{out_txt}");
    assert!(
        out_txt.contains("fail: wall infeasible (0/7 feasible)"),
        "{out_txt}"
    );
    assert!(out_txt.contains("near miss: wall ="), "{out_txt}");
}

#[test]
fn cascade_suppression_hides_downstream_echoes_until_full() {
    let folder = dir("cascade");
    fs::write(folder.join("broken.arcl"), BROKEN_PART).unwrap();
    fs::write(folder.join("demo.arcl"), CASCADE_PART).unwrap();
    fs::write(folder.join("rules.arql"), CASCADE_RULE).unwrap();
    let dir_str = folder.to_str().unwrap();

    let (code, out, err) = run(&["verify", dir_str]);
    assert_eq!(code, 1, "{err}{out}");
    assert!(out.contains("broken.arcl:"), "{out}");
    assert!(
        out.contains("downstream cascade errors suppressed"),
        "{out}"
    );
    assert!(
        out.contains("or pass --all-errors or --full to see all"),
        "{out}"
    );
    assert!(!out.contains("wall too thin"), "{out}");
    assert!(!out.contains("wall far too thin"), "{out}");

    let (code_json, out_json, err_json) = run(&["verify", dir_str, "--json"]);
    assert_eq!(code_json, 1, "{err_json}{out_json}");
    let slim: Value = serde_json::from_str(&out_json).unwrap();
    assert_eq!(slim["pass"], false);
    assert!(
        slim["suppressed_cascades"].as_u64().unwrap() >= 3,
        "{out_json}"
    );
    let problems = slim["problems"].as_array().unwrap();
    assert!(!problems.is_empty());
    assert!(problems.iter().all(|p| p["cause"] == "text"), "{out_json}");

    let (code_full, out_full, err_full) = run(&["verify", dir_str, "--full"]);
    assert_eq!(code_full, 1, "{err_full}{out_full}");
    assert!(
        !out_full.contains("downstream cascade errors suppressed"),
        "{out_full}"
    );
    assert!(out_full.contains("wall too thin"), "{out_full}");
    assert!(out_full.contains("wall far too thin"), "{out_full}");

    let (code_fj, out_fj, err_fj) = run(&["verify", dir_str, "--full", "--json"]);
    assert_eq!(code_fj, 1, "{err_fj}{out_fj}");
    let full: Value = serde_json::from_str(&out_fj).unwrap();
    assert!(full.get("suppressed_cascades").is_none(), "{out_fj}");
    assert!(full["problems"].as_array().unwrap().len() >= 4, "{out_fj}");
}

#[test]
fn solve_supports_nested_dotted_paths_and_hints_on_unknown_or_multi_spec() {
    let folder = dir("nested");
    let model = folder.join("asm.arcl");
    fs::write(
        &model,
        r#"arc 0.1.0

part rib {
  in thick = 10 mm
  material = "S235"
  body = block { length = 40 mm, width = 20 mm, height = thick }
  check thick >= 6 mm, "min thick"
  check thick <= 12 mm, "max thick"
}

part housing {
  in span = 80 mm
  sub = rib { thick = 10 mm }
  check span > 20 mm, "min span"
}
"#,
    )
    .unwrap();
    let model_str = model.to_str().unwrap();

    let (code, out, err) = run(&[
        "verify",
        model_str,
        "--solve",
        "sub.thick=4mm..16mm:2mm",
        "--json",
    ]);
    assert_eq!(code, 0, "{err}{out}");
    let report: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(report["pass"], true);
    assert_eq!(report["param"], "sub.thick");
    assert_eq!(report["feasible_range"]["min"].as_f64(), Some(6.0));
    assert_eq!(report["feasible_range"]["max"].as_f64(), Some(12.0));

    let (code_miss, out_miss, err_miss) =
        run(&["verify", model_str, "--solve", "sub.nope=4mm..12mm"]);
    let combined_miss = format!("{out_miss}{err_miss}");
    assert_ne!(code_miss, 0);
    assert!(
        combined_miss.contains("unknown parameter `sub.nope`"),
        "{combined_miss}"
    );
    assert!(
        combined_miss.contains("available inputs:"),
        "{combined_miss}"
    );
    assert!(combined_miss.contains("span"), "{combined_miss}");
    assert!(!combined_miss.contains("did you mean"), "{combined_miss}");
    for (typed, meant) in [("sub.thik", "sub.thick"), ("spam", "span")] {
        let asked = format!("{typed}=4mm..12mm");
        let (code, out, err) = run(&["verify", model_str, "--solve", &asked]);
        assert_ne!(code, 0);
        let fix = format!("did you mean `{meant}`?");
        assert!(format!("{out}{err}").contains(&fix), "{out}{err}");
    }
    assert!(
        combined_miss.contains("--solve \"param=lo..hi[:step]\""),
        "{combined_miss}"
    );

    let (code_multi, out_multi, err_multi) = run(&[
        "verify",
        model_str,
        "--solve",
        "span=40mm..80mm,sub.thick=6mm..12mm",
    ]);
    let combined_multi = format!("{out_multi}{err_multi}");
    assert_ne!(code_multi, 0);
    assert!(
        combined_multi.contains("one parameter range per call"),
        "{combined_multi}"
    );
    assert!(
        combined_multi.contains("available inputs:"),
        "{combined_multi}"
    );
    assert!(
        combined_multi.contains("--solve \"param=lo..hi[:step]\""),
        "{combined_multi}"
    );
}

#[test]
fn a_name_the_solve_prints_is_a_name_params_and_sweep_accept() {
    let folder = dir("printed");
    let model = folder.join("asm.arcl");
    fs::write(
        &model,
        r#"arc 0.1.0

part rib {
  in thick = 10 mm
  material = "S235"
  body = block { length = 40 mm, width = 20 mm, height = thick }
  check thick >= 6 mm, "min thick"
  check thick <= 12 mm, "max thick"
}

part housing {
  in span = 80 mm
  sub = rib { thick = 10 mm }
  check span > 20 mm, "min span"
}
"#,
    )
    .unwrap();
    let model_str = model.to_str().unwrap();

    let (_, out, err) = run(&["verify", model_str, "--solve", "nope=4mm..12mm"]);
    let said = format!("{out}{err}");
    assert!(said.contains("sub.thick"), "{said}");

    let (code, out, err) = run(&["verify", model_str, "--params", "sub.thick=14mm"]);
    let said = format!("{out}{err}");
    assert!(!said.contains("unknown parameter"), "{said}");
    assert_ne!(code, 0, "{said}");
    assert!(said.contains("2 of 3 checks hold"), "{said}");

    let (_, out, err) = run(&["verify", model_str, "--sweep", "sub.thick=6mm..12mm:3mm"]);
    let said = format!("{out}{err}");
    assert!(!said.contains("unknown parameter"), "{said}");

    let (_, out, err) = run(&["read", model_str, "--params", "sub.thick=8mm", "sub.thick"]);
    let said = format!("{out}{err}");
    assert!(!said.contains("unknown parameter"), "{said}");
}
