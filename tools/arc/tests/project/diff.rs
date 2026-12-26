use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use arc::{
    BomDelta, FitBound, NeedStatus, PartDelta, Record, diff_designs, diff_paths,
    render_diff_markdown, render_diff_text,
};
use arc_design::fit_limits;
use serde_json::Value as JsonValue;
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

fn run_arc(args: &[&str]) -> (i32, String, String) {
    let output = Command::new(arc_bin()).args(args).output().unwrap();
    (
        output.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

fn design_from(name: &str, text: &str) -> arc::Design {
    let record = Record {
        files: [(name.to_owned(), text.to_owned())].into(),
        ..Record::default()
    };
    record.design(name, None).unwrap()
}

enum ExtraPart {
    Cap,
    Tab,
}

fn assembly_text(rod_d: u32, rod_fit: &str, mat: &str, extra: ExtraPart, check_min: u32) -> String {
    let attachment = match extra {
        ExtraPart::Cap => "  end_cap = cap { d = 30 mm }\n  join core, end_cap\n",
        ExtraPart::Tab => "  side_tab = tab { h = 12 mm }\n  join side_tab, core\n",
    };
    format!(
        "arc 0.1.0\n\
use std/material\n\
\n\
part cap {{\n\
  in d = 30 mm\n\
  material = \"steel\"\n\
  body = cylinder {{ d = d, length = 10 mm }}\n\
}}\n\
\n\
part tab {{\n\
  in h = 12 mm\n\
  material = \"aluminum\"\n\
  body = block {{ length = 20 mm, width = 20 mm, height = h }}\n\
}}\n\
\n\
part assembly {{\n\
  in bore_d = {rod_d} mm {rod_fit}\n\
  material = \"{mat}\"\n\
  core = cylinder {{ d = bore_d, length = 100 mm }}\n\
{attachment}  check bore_d >= {check_min} mm, \"minimum diameter\"\n\
}}\n"
    )
}

fn close(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() < 1e-6,
        "actual={actual} expected={expected}"
    );
}

#[test]
fn identical_designs_and_files_produce_empty_diff() {
    let text = assembly_text(40, "k6", "steel", ExtraPart::Cap, 30);
    let a = design_from("a.arcl", &text);
    let b = design_from("b.arcl", &text);
    let in_mem = diff_designs(&a, &b);
    assert!(in_mem.is_empty(), "{in_mem:?}");
    assert_eq!(render_diff_text(&in_mem), "no differences\n");
    assert!(render_diff_markdown(&in_mem).contains("No semantic differences."));

    let dir = TempDir::new().unwrap();
    write_file(dir.path(), "a.arcl", &text);
    write_file(dir.path(), "b.arcl", &text);
    let on_disk = diff_paths(&dir.path().join("a.arcl"), &dir.path().join("b.arcl")).unwrap();
    assert!(on_disk.is_empty(), "{on_disk:?}");
}

#[test]
fn detects_size_fit_part_material_mass_and_bom_deltas() {
    let old_text = assembly_text(40, "k6", "steel", ExtraPart::Cap, 30);
    let new_text = assembly_text(45, "m6", "aluminum", ExtraPart::Tab, 50);

    let dir = TempDir::new().unwrap();
    let old_path = dir.path().join("old.arcl");
    let new_path = dir.path().join("new.arcl");
    write_file(dir.path(), "old.arcl", &old_text);
    write_file(dir.path(), "new.arcl", &new_text);

    let diff = diff_paths(&old_path, &new_path).unwrap();
    assert!(!diff.is_empty());

    let mass = diff.mass.expect("mass delta present");
    assert!(mass.new_kg < mass.old_kg, "{mass:?}");
    close(mass.delta_kg, mass.new_kg - mass.old_kg);
    assert!(mass.delta_pct < 0.0, "{mass:?}");

    assert!(diff.parts.iter().any(|part| matches!(
        part,
        PartDelta::Removed { path, of, .. } if path == "assembly.end_cap" && of == "cap"
    )));
    assert!(diff.parts.iter().any(|part| matches!(
        part,
        PartDelta::Added { path, of, .. } if path == "assembly.side_tab" && of == "tab"
    )));
    assert!(diff.parts.iter().any(|part| matches!(
        part,
        PartDelta::Modified {
            path,
            material_from: Some(from),
            material_to: Some(to),
            ..
        } if path == "assembly" && from == "steel" && to == "aluminum"
    )));

    let bore_size = diff
        .sizes
        .iter()
        .find(|s| s.path == "assembly" && s.field == "bore_d")
        .expect("bore_d size delta");
    close(bore_size.old_mm, 40.0);
    close(bore_size.new_mm, 45.0);
    close(bore_size.delta_mm, 5.0);

    let bore_fit = diff
        .fits
        .iter()
        .find(|f| f.path == "assembly" && f.field == "bore_d")
        .expect("bore_d fit delta");
    assert_eq!(bore_fit.old_fit.as_deref(), Some("k6"));
    assert_eq!(bore_fit.new_fit.as_deref(), Some("m6"));
    let expected_old = FitBound::from(fit_limits(40.0, "k6").unwrap());
    let expected_new = FitBound::from(fit_limits(45.0, "m6").unwrap());
    assert_eq!(bore_fit.old_limits, Some(expected_old));
    assert_eq!(bore_fit.new_limits, Some(expected_new));

    assert!(diff.bom.contains(&BomDelta {
        name: "cap".to_owned(),
        material: Some("steel".to_owned()),
        old_qty: 1,
        new_qty: 0,
    }));
    assert!(diff.bom.contains(&BomDelta {
        name: "tab".to_owned(),
        material: Some("aluminum".to_owned()),
        old_qty: 0,
        new_qty: 1,
    }));

    assert_eq!(diff.checks.old_failed_checks, 0);
    assert_eq!(diff.checks.new_failed_checks, 1);

    let text_out = render_diff_text(&diff);
    assert!(text_out.contains("mass:"), "{text_out}");
    assert!(text_out.contains("k6"), "{text_out}");
    assert!(text_out.contains("m6"), "{text_out}");
    assert!(text_out.contains("failed checks: 0 -> 1"), "{text_out}");

    let md_out = render_diff_markdown(&diff);
    assert!(md_out.contains("### Hardware Diff"), "{md_out}");
    assert!(md_out.contains("#### Fits"), "{md_out}");
    assert!(md_out.contains("#### BOM"), "{md_out}");
}

#[test]
fn detects_fit_limit_change_when_crossing_nominal_band_with_same_class() {
    let old = design_from(
        "old.arcl",
        "arc 0.1.0\npart p {\n  in d = 40 mm k6\n  body = cylinder { d = d, length = 50 mm }\n}\n",
    );
    let new = design_from(
        "new.arcl",
        "arc 0.1.0\npart p {\n  in d = 55 mm k6\n  body = cylinder { d = d, length = 50 mm }\n}\n",
    );
    let diff = diff_designs(&old, &new);
    let fit = diff
        .fits
        .iter()
        .find(|f| f.field == "d")
        .expect("nominal band crossing changes limits");
    assert_eq!(fit.old_fit.as_deref(), Some("k6"));
    assert_eq!(fit.new_fit.as_deref(), Some("k6"));
    assert_ne!(fit.old_limits, fit.new_limits);
}

#[test]
fn detects_clashes_and_spec_need_transitions_on_project_dirs() {
    let manifest = "\
[project]
name = \"press\"
edition = \"0.2.0\"
entry = \"design/main.arcl\"
spec = \"spec.arql\"

[standard]
profile = \"ISO\"
";
    let spec = "\
arc 0.1.0

rule min_span {
  for p in press
  check p.span >= 60 mm
  say \"span meets envelope\"
}

need N1 {
  must = \"meets minimum span\"
  given_by = \"person\"
  verified_by = \"rule\"
  rule = \"min_span\"
}
";
    let old_main = "\
arc 0.2.0

part cube {
  material = \"steel\"
  body = block { length = 20 mm, width = 20 mm, height = 20 mm }
}

part press {
  in span = 70 mm
  one = cube {}
  two = cube {}
  join two on one { at = 30 mm }
}
";
    let new_main = "\
arc 0.2.0

part cube {
  material = \"steel\"
  body = block { length = 20 mm, width = 20 mm, height = 20 mm }
}

part press {
  in span = 40 mm
  one = cube {}
  two = cube {}
  join two on one { at = 5 mm }
}
";

    let dir = TempDir::new().unwrap();
    let old_dir = dir.path().join("old");
    let new_dir = dir.path().join("new");
    write_file(&old_dir, "Arc.toml", manifest);
    write_file(&old_dir, "spec.arql", spec);
    write_file(&old_dir, "design/main.arcl", old_main);
    write_file(&new_dir, "Arc.toml", manifest);
    write_file(&new_dir, "spec.arql", spec);
    write_file(&new_dir, "design/main.arcl", new_main);

    let diff = diff_paths(&old_dir, &new_dir).unwrap();
    assert_eq!(diff.checks.old_clashes, 0, "{:?}", diff.checks);
    assert!(diff.checks.new_clashes >= 1, "{:?}", diff.checks);

    let transition = diff
        .checks
        .need_transitions
        .iter()
        .find(|n| n.id == "N1")
        .expect("N1 transition present");
    assert_eq!(transition.old_status, Some(NeedStatus::Satisfied));
    assert!(matches!(transition.new_status, Some(NeedStatus::Failed(_))));

    let (code, md, stderr) = run_arc(&[
        "diff",
        old_dir.to_str().unwrap(),
        new_dir.to_str().unwrap(),
        "--md",
    ]);
    assert_eq!(code, 0, "{stderr}");
    assert!(md.contains("Clashes: 0 ->"), "{md}");
    assert!(md.contains("Need **N1**"), "{md}");
    assert!(md.contains("satisfied"), "{md}");
    assert!(md.contains("failed"), "{md}");
}

#[test]
fn cli_round_trip_text_json_and_md() {
    let old_text = assembly_text(40, "k6", "steel", ExtraPart::Cap, 30);
    let new_text = assembly_text(45, "m6", "aluminum", ExtraPart::Tab, 50);

    let dir = TempDir::new().unwrap();
    let old_path = dir.path().join("old.arcl");
    let new_path = dir.path().join("new.arcl");
    write_file(dir.path(), "old.arcl", &old_text);
    write_file(dir.path(), "new.arcl", &new_text);
    let old_s = old_path.to_str().unwrap();
    let new_s = new_path.to_str().unwrap();

    let (code, same_out, same_err) = run_arc(&["diff", old_s, old_s]);
    assert_eq!(code, 0, "{same_err}");
    assert_eq!(same_out, "no differences\n");

    let (code, text_out, text_err) = run_arc(&["diff", old_s, new_s]);
    assert_eq!(code, 0, "{text_err}");
    assert!(text_out.contains("mass:"), "{text_out}");
    assert!(text_out.contains("parts:"), "{text_out}");
    assert!(text_out.contains("sizes:"), "{text_out}");
    assert!(text_out.contains("fits:"), "{text_out}");
    assert!(text_out.contains("bom:"), "{text_out}");

    let (code, json_out, json_err) = run_arc(&["diff", old_s, new_s, "--json"]);
    assert_eq!(code, 0, "{json_err}");
    let parsed: JsonValue = serde_json::from_str(&json_out).expect("valid JSON");
    assert!(parsed["mass"]["delta_kg"].as_f64().unwrap() < 0.0);
    assert_eq!(parsed["fits"][0]["old_fit"].as_str(), Some("k6"));
    assert_eq!(parsed["fits"][0]["new_fit"].as_str(), Some("m6"));
    assert_eq!(
        parsed["fits"][0]["old_limits"]["lower_mm"].as_f64(),
        Some(0.002)
    );
    assert_eq!(
        parsed["fits"][0]["new_limits"]["upper_mm"].as_f64(),
        Some(0.025)
    );
    assert_eq!(parsed["checks"]["new_failed_checks"].as_u64(), Some(1));

    let (code, md_out, md_err) = run_arc(&["diff", old_s, new_s, "--md"]);
    assert_eq!(code, 0, "{md_err}");
    assert!(md_out.contains("### Hardware Diff"), "{md_out}");
    assert!(md_out.contains("#### Mass & CG"), "{md_out}");
    assert!(md_out.contains("#### Parts"), "{md_out}");
    assert!(md_out.contains("#### Sizes"), "{md_out}");
    assert!(md_out.contains("#### Fits"), "{md_out}");
    assert!(md_out.contains("#### BOM"), "{md_out}");
}

#[test]
fn brief_diff_emits_three_lines_with_bbox_and_view_impact() {
    let old_text = assembly_text(40, "k6", "steel", ExtraPart::Cap, 30);
    let new_text = assembly_text(45, "m6", "aluminum", ExtraPart::Tab, 50);

    let dir = TempDir::new().unwrap();
    let old_path = dir.path().join("old.arcl");
    let new_path = dir.path().join("new.arcl");
    write_file(dir.path(), "old.arcl", &old_text);
    write_file(dir.path(), "new.arcl", &new_text);
    let old_s = old_path.to_str().unwrap();
    let new_s = new_path.to_str().unwrap();

    let (code, brief, err) = run_arc(&["diff", old_s, new_s, "--brief"]);
    assert_eq!(code, 0, "{err}");
    let lines: Vec<&str> = brief.lines().collect();
    assert_eq!(lines.len(), 3, "{brief}");
    assert!(lines[0].starts_with("parts +1/-1/~1 | bbox "), "{brief}");
    assert!(
        lines[0].contains(" | sizes ") && lines[0].contains(", fits "),
        "{brief}"
    );
    assert!(lines[1].starts_with("mass "), "{brief}");
    assert!(
        lines[1].contains(" | cg ") && lines[1].contains(" | clashes 0->0 | checks 0->1"),
        "{brief}"
    );
    assert!(
        lines[2].starts_with("views: front, top, left | relook: yes ("),
        "{brief}"
    );

    let (code, json_out, json_err) = run_arc(&["diff", old_s, new_s, "--json"]);
    assert_eq!(code, 0, "{json_err}");
    let parsed: JsonValue = serde_json::from_str(&json_out).expect("valid JSON");
    assert_eq!(parsed["bbox"]["old_size_mm"].as_array().unwrap().len(), 3);
    assert_eq!(parsed["bbox"]["new_size_mm"].as_array().unwrap().len(), 3);
    assert_eq!(parsed["bbox"]["delta_mm"].as_array().unwrap().len(), 3);
    assert_eq!(parsed["view_impact"]["relook"].as_bool(), Some(true));
    assert!(
        !parsed["view_impact"]["affected_views"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert!(!parsed["view_impact"]["reason"].as_str().unwrap().is_empty());

    let (code, conflict_json, _) = run_arc(&["diff", old_s, new_s, "--brief", "--json"]);
    assert_ne!(code, 0, "{conflict_json}");
    let (code, conflict_md, _) = run_arc(&["diff", old_s, new_s, "--brief", "--md"]);
    assert_ne!(code, 0, "{conflict_md}");
}

#[test]
fn brief_diff_sets_relook_no_when_geometry_unchanged() {
    let base = assembly_text(40, "k6", "steel", ExtraPart::Cap, 30);
    let check_only = assembly_text(40, "k6", "steel", ExtraPart::Cap, 10);

    let dir = TempDir::new().unwrap();
    let old_path = dir.path().join("old.arcl");
    let same_path = dir.path().join("same.arcl");
    write_file(dir.path(), "old.arcl", &base);
    write_file(dir.path(), "same.arcl", &check_only);
    let old_s = old_path.to_str().unwrap();
    let same_s = same_path.to_str().unwrap();

    for target in [old_s, same_s] {
        let (code, brief, err) = run_arc(&["diff", old_s, target, "--brief"]);
        assert_eq!(code, 0, "{err}");
        let lines: Vec<&str> = brief.lines().collect();
        assert_eq!(lines.len(), 3, "{brief}");
        assert!(lines[0].starts_with("parts +0/-0/~0 | bbox "), "{brief}");
        assert!(lines[0].contains("(0,0,0)"), "{brief}");
        assert!(
            lines[1].starts_with("mass unchanged | cg 0.0 mm | clashes 0->0 | checks 0->0"),
            "{brief}"
        );
        assert_eq!(
            lines[2], "views: none | relook: no (no geometry/envelope change)",
            "{brief}"
        );
    }

    let (code, json_out, json_err) = run_arc(&["diff", old_s, same_s, "--json"]);
    assert_eq!(code, 0, "{json_err}");
    let parsed: JsonValue = serde_json::from_str(&json_out).expect("valid JSON");
    assert_eq!(parsed["view_impact"]["relook"].as_bool(), Some(false));
    assert_eq!(
        parsed["view_impact"]["affected_views"]
            .as_array()
            .unwrap()
            .len(),
        0
    );
}

#[test]
fn brief_diff_maps_z_only_envelope_delta_to_front_and_left() {
    let old_text = "arc 0.1.0\nuse std/material\npart p {\n  material = \"steel\"\n  body = block { length = 20 mm, width = 30 mm, height = 20 mm }\n}\n";
    let new_text = "arc 0.1.0\nuse std/material\npart p {\n  material = \"steel\"\n  body = block { length = 20 mm, width = 30 mm, height = 30 mm }\n}\n";

    let dir = TempDir::new().unwrap();
    let old_path = dir.path().join("old.arcl");
    let new_path = dir.path().join("new.arcl");
    write_file(dir.path(), "old.arcl", old_text);
    write_file(dir.path(), "new.arcl", new_text);

    let (code, brief, err) = run_arc(&[
        "diff",
        old_path.to_str().unwrap(),
        new_path.to_str().unwrap(),
        "--brief",
    ]);
    assert_eq!(code, 0, "{err}");
    let lines: Vec<&str> = brief.lines().collect();
    assert_eq!(lines.len(), 3, "{brief}");
    assert!(
        lines[0].contains("bbox 20x30x20 -> 20x30x30 mm (0,0,+10)"),
        "{brief}"
    );
    assert!(
        lines[2].starts_with("views: front, left | relook: yes (bbox +10mm Z"),
        "{brief}"
    );
}
