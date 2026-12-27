use std::path::PathBuf;

use super::faces::query_faces;
use super::holes::scan_holes;
use super::lsp::{self, Args as LspArgs};
use super::trace::trace_path;
use clap::Parser as _;

fn example(name: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/parts")
        .join(name);
    path.to_string_lossy().into_owned()
}

#[test]
fn query_faces_lists_joinable_faces_and_snippets() {
    let faces = query_faces(&example("bracket.arcl"), "bar").unwrap();
    assert!(!faces.is_empty());
    assert!(faces.iter().any(|f| f.face == "side1"));
    assert!(
        faces
            .iter()
            .all(|f| f.snippet.starts_with("join <item> on "))
    );
}

#[test]
fn query_faces_names_the_bore_as_a_face_to_mark() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("hub.arcl");
    std::fs::write(
        &file,
        "arc 0.1.0\npart hub {\n  body = cylinder { d = 80 mm, length = 40 mm }\n  bore = cylinder { d = 30 mm, length = 50 mm, cut = true }\n  join bore on body.start\n}\n",
    )
    .unwrap();
    let faces = query_faces(&file.to_string_lossy(), "hub").unwrap();
    let bore = faces.iter().find(|face| face.snippet.contains("bore.side"));
    assert!(
        bore.is_some_and(|face| face.snippet.starts_with("mark it")),
        "{faces:?}"
    );
}

#[test]
fn query_lsp_complete_and_hover_work_without_server() {
    let file = example("bracket.arcl");
    let complete_cli =
        crate::cli::Cli::try_parse_from(["arc", "query", "complete", &format!("{file}:10:15")])
            .unwrap();
    let _ = complete_cli;
    let hover = lsp::hover(LspArgs {
        target: format!("{file}:7:6"),
        json: false,
    })
    .unwrap();
    assert!(hover.1);
    assert!(!hover.0.is_empty(), "empty hover: {}", hover.0);
    let comp = lsp::complete(LspArgs {
        target: format!("{file}:10:15"),
        json: true,
    })
    .unwrap();
    assert!(comp.1);
    let parsed: serde_json::Value = serde_json::from_str(&comp.0).unwrap();
    assert!(parsed.is_array());
}

#[test]
fn holes_scans_file_with_and_without_holes() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("hole.arcl");
    std::fs::write(
        &file,
        "arc 0.1.0\npart sample {\n  in d = 10 mm\n  sizes = [10 mm, 20 mm, 30 mm]\n  picked = ? in sizes\n}\n",
    )
    .unwrap();
    let holes = scan_holes(&file.to_string_lossy()).unwrap();
    assert_eq!(holes.len(), 1);
    assert_eq!(holes[0].field, "picked");
    assert_eq!(holes[0].candidates.len(), 3);
}

#[test]
fn trace_builds_dag_and_sensitivity() {
    let out = trace_path(&example("gearbox.arcl"), "centre").unwrap();
    assert!(out.target.ends_with("centre"));
    assert!(out.dag.len() >= 2);
    assert!(
        !out.sensitivities.is_empty(),
        "expected sensitivities: {:?}",
        out.dag
    );
}

#[test]
fn query_standard_translates_and_flags_superseded() {
    let cli = crate::cli::Cli::try_parse_from([
        "arc",
        "query",
        "standard",
        "TCVN 2244:1999",
        "--translate",
        "ISO",
    ])
    .unwrap();
    let _ = cli;

    let report =
        super::standard::query_standard("TCVN 2244:1999", Some("ISO"), Some("fits")).unwrap();
    assert_eq!(report.resolution.canonical_raw, "ISO 286-1:2010");
    assert!(
        report
            .translations
            .iter()
            .any(|t| t.raw_ref == "ISO 286-1:2010")
    );
    assert!(report.domain_check.unwrap().valid);

    let legacy = super::standard::query_standard("TCVN 1659-75", Some("ISO"), None).unwrap();
    let check = legacy.domain_check.unwrap();
    assert!(!check.valid);
    assert!(check.message.contains("TCVN 1659:2008"));
}

#[test]
fn trace_sensitivity_handles_non_base_units_and_scientific_notation() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("unit_sens.arcl");
    std::fs::write(
        &file,
        "arc 0.1.0\npart drive {\n  in p = 10 kW\n  in k = 1e-3\n  out = p * k * 2\n}\n",
    )
    .unwrap();
    let out = trace_path(&file.to_string_lossy(), "drive.out").unwrap();
    let p_sens = out
        .sensitivities
        .iter()
        .find(|s| s.input.ends_with(".p"))
        .unwrap();
    assert!((p_sens.derivative - 0.002).abs() < 1e-5, "{p_sens:?}");
    let k_sens = out
        .sensitivities
        .iter()
        .find(|s| s.input.ends_with(".k"))
        .unwrap();
    assert!((k_sens.derivative - 2.0e10).abs() < 1e7, "{k_sens:?}");
}
