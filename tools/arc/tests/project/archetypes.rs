use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::process::Command;

use acadrust::{CadDocument, DxfReader, EntityType};
use arc::{
    Form, LOCK_FILE, Lockfile, Manifest, NeedStatus, Record, Source, check_needs_all,
    render_markdown,
};
use arc_cad::{Item, clashes};
use arc_design::{FitClass, Value, mate_fit};
use arc_syntax::{ArcVersion, parse};
use serde_json::Value as JsonValue;
use tempfile::TempDir;

fn crate_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn fixture_path(rel: &str) -> PathBuf {
    crate_root().join("tests/archetypes").join(rel)
}

fn run_cli(args: &[&str]) -> (i32, String, String) {
    let done = Command::new(env!("CARGO_BIN_EXE_arc"))
        .current_dir(crate_root())
        .args(args)
        .output()
        .unwrap();
    (
        done.status.code().unwrap_or(-1),
        String::from_utf8(done.stdout).unwrap(),
        String::from_utf8(done.stderr).unwrap(),
    )
}

fn verify_json(args: &[&str]) -> (i32, JsonValue, String) {
    let mut full = vec!["verify"];
    full.extend_from_slice(args);
    full.push("--json");
    let (code, stdout, stderr) = run_cli(&full);
    let parsed: JsonValue = serde_json::from_str(&stdout).unwrap_or_else(|err| {
        panic!("invalid json ({err}):\nstdout:\n{stdout}\nstderr:\n{stderr}")
    });
    (code, parsed, stderr)
}

fn draw_checked(rel: &str, entry: Option<&str>) -> (Vec<u8>, CadDocument) {
    let path = fixture_path(rel);
    let folder = path.parent().unwrap();
    let file = entry.unwrap_or_else(|| path.file_name().unwrap().to_str().unwrap());
    let record = Record::read(folder).unwrap();
    let svg = record.draw(file, None, Form::Svg).unwrap();
    assert!(svg.notes.is_empty(), "{rel} svg notes: {:?}", svg.notes);
    let found = clashes(&svg.sheet);
    assert!(found.is_empty(), "{rel} sheet clashes: {found:#?}");
    let svg_text = std::str::from_utf8(&svg.bytes).unwrap();
    assert!(svg_text.contains("<svg"), "{rel} missing svg root");
    let dxf = record.draw(file, None, Form::Dxf).unwrap();
    assert!(dxf.notes.is_empty(), "{rel} dxf notes: {:?}", dxf.notes);
    let doc = DxfReader::from_reader(Cursor::new(dxf.bytes))
        .unwrap()
        .read()
        .unwrap();
    assert!(
        doc.model_space_entities().next().is_some(),
        "{rel} empty dxf"
    );
    (svg.bytes, doc)
}

fn rule_verdicts(report: &JsonValue) -> (usize, Vec<&str>) {
    let rows = report["rules"].as_array().unwrap();
    let mut names: Vec<&str> = rows
        .iter()
        .map(|row| row["rule"].as_str().unwrap())
        .collect();
    names.sort_unstable();
    names.dedup();
    let failed = rows
        .iter()
        .filter(|row| row["pass"] == false)
        .map(|row| row["rule"].as_str().unwrap())
        .collect();
    (names.len(), failed)
}

fn copy_dir(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let src = entry.path();
        let dst = to.join(entry.file_name());
        if src.is_dir() {
            copy_dir(&src, &dst);
        } else {
            fs::copy(&src, &dst).unwrap();
        }
    }
}

#[test]
fn sheet_box_passes_sheet_dfm_and_renders_cleanly() {
    let path = fixture_path("sheet_box.arcl");
    let (code, report, stderr) = verify_json(&[path.to_str().unwrap(), "std/dfm_sheet.arql"]);
    assert!(stderr.is_empty(), "{stderr}");
    assert_eq!(code, 0, "{report}");
    let (count, failed) = rule_verdicts(&report);
    assert_eq!(count, 8, "{report}");
    assert!(failed.is_empty(), "{failed:?}");
    let clashes_found = report["clashes"].as_array().map_or(0, Vec::len);
    assert_eq!(clashes_found, 0, "{report}");
    let (_svg, _dxf) = draw_checked("sheet_box.arcl", None);
}

#[test]
fn truss_frame_passes_cae_and_emits_weld_marks() {
    let path = fixture_path("truss_frame.arcl");
    let (code, report, stderr) = verify_json(&[path.to_str().unwrap()]);
    assert!(stderr.is_empty(), "{stderr}");
    assert_eq!(code, 0, "{report}");
    assert!(!report["cae"].is_null(), "{report}");
    let findings = report["cae"]["findings"].as_array().unwrap();
    assert!(!findings.is_empty(), "{report}");
    assert!(findings.iter().all(|row| row["ok"] != false), "{report}");
    let clashes_found = report["clashes"].as_array().map_or(0, Vec::len);
    assert_eq!(clashes_found, 0, "{report}");
    let (_svg, doc) = draw_checked("truss_frame.arcl", None);
    let weld_count = doc
        .model_space_entities()
        .filter(|entity| matches!(entity, EntityType::Insert(ins) if ins.block_name == "ARC_WELD"))
        .count();
    assert!(weld_count >= 1, "expected ARC_WELD insert in dxf");
}

#[test]
fn fluid_block_passes_cfd_and_sections_cross_holes() {
    let path = fixture_path("fluid_block.arcl");
    let (code, report, stderr) = verify_json(&[path.to_str().unwrap()]);
    assert!(stderr.is_empty(), "{stderr}");
    assert_eq!(code, 0, "{report}");
    assert!(!report["cfd"].is_null(), "{report}");
    let findings = report["cfd"]["findings"].as_array().unwrap();
    assert!(!findings.is_empty(), "{report}");
    assert!(findings.iter().all(|row| row["ok"] != false), "{report}");
    let clashes_found = report["clashes"].as_array().map_or(0, Vec::len);
    assert_eq!(clashes_found, 0, "{report}");
    let record = Record::read(path.parent().unwrap()).unwrap();
    let drawn = record.draw("fluid_block.arcl", None, Form::Svg).unwrap();
    assert!(drawn.notes.is_empty(), "notes: {:?}", drawn.notes);
    assert!(
        clashes(&drawn.sheet).is_empty(),
        "clashes: {:?}",
        clashes(&drawn.sheet)
    );
    let hatch_loops: usize = drawn
        .sheet
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Hatch(hatch) => Some(hatch.loops.len()),
            _ => None,
        })
        .sum();
    assert!(
        hatch_loops >= 2,
        "expected sectioned hatch loops, got {hatch_loops}"
    );
}

#[test]
fn clamp_jig_passes_cnc_dfm_gdt_and_steer() {
    let path = fixture_path("clamp_jig.arcl");
    let (code, report, stderr) = verify_json(&[path.to_str().unwrap(), "std/dfm_cnc.arql"]);
    assert!(stderr.is_empty(), "{stderr}");
    assert_eq!(code, 0, "{report}");
    let (count, failed) = rule_verdicts(&report);
    assert_eq!(count, 8, "{report}");
    assert!(failed.is_empty(), "{failed:?}");
    let notes = report["notes"].as_array().unwrap();
    assert!(
        notes.iter().all(|note| {
            let msg = note["message"].as_str().unwrap_or("");
            !msg.starts_with("ISO-1101-")
        }),
        "ISO 1101 notes: {notes:?}"
    );
    let clashes_found = report["clashes"].as_array().map_or(0, Vec::len);
    assert_eq!(clashes_found, 0, "{report}");
    let (_svg, doc) = draw_checked("clamp_jig.arcl", None);
    assert!(
        doc.layers.get("GDT_CUSTOM").is_some(),
        "missing GDT_CUSTOM layer"
    );
    assert!(doc.layers.get("FIXTURE").is_some(), "missing FIXTURE layer");
    let custom_entities = doc
        .model_space_entities()
        .filter(|entity| entity.common().layer == "GDT_CUSTOM")
        .count();
    let fixture_entities = doc
        .model_space_entities()
        .filter(|entity| entity.common().layer == "FIXTURE")
        .count();
    assert!(custom_entities > 0, "no entities on GDT_CUSTOM");
    assert!(fixture_entities > 0, "no entities on FIXTURE");
}

#[test]
fn drive_pack_project_verifies_lock_needs_semver_and_iso286() {
    let src_dir = fixture_path("drive_pack");
    let tmp = TempDir::new().unwrap();
    copy_dir(&src_dir, tmp.path());

    for (rel, expected) in [
        ("sleeve.arcl", ArcVersion::new(0, 1, 0)),
        ("shop.arql", ArcVersion::new(0, 1, 0)),
        ("main.arcl", ArcVersion::new(0, 2, 0)),
        ("spec.arql", ArcVersion::new(0, 2, 0)),
    ] {
        let text = fs::read_to_string(tmp.path().join(rel)).unwrap();
        let (file, reports) = parse(&Source::new(rel, text));
        assert!(reports.is_empty(), "{rel}: {reports:?}");
        assert_eq!(file.version, Some(expected), "{rel}");
    }

    let manifest = Manifest::load(tmp.path()).unwrap();
    assert_eq!(manifest.project.edition, "0.2.0");
    let lock = Lockfile::compute(&manifest, tmp.path()).unwrap();
    assert!(lock.verify(&lock).is_empty());
    fs::write(tmp.path().join(LOCK_FILE), lock.render_toml()).unwrap();

    let (code, stdout, stderr) = run_cli(&["verify", tmp.path().to_str().unwrap()]);
    assert_eq!(code, 0, "stdout:\n{stdout}\nstderr:\n{stderr}");

    let record = Record::read(tmp.path()).unwrap();
    let built = record.design("main.arcl", None).unwrap();
    let spec_src = Source::new(
        "spec.arql",
        fs::read_to_string(tmp.path().join("spec.arql")).unwrap(),
    );
    let shop_src = Source::new(
        "shop.arql",
        fs::read_to_string(tmp.path().join("shop.arql")).unwrap(),
    );
    let need_report = check_needs_all(&built, &[&spec_src, &shop_src]).unwrap();
    assert!(!need_report.has_failures(), "{need_report:?}");
    assert_eq!(need_report.satisfied_count(), 3, "{need_report:?}");
    assert_eq!(need_report.pending_test_count(), 1, "{need_report:?}");
    assert!(
        need_report
            .needs
            .iter()
            .any(|entry| { entry.id == "N1" && entry.status == NeedStatus::Satisfied })
    );
    let md = render_markdown(&need_report);
    assert!(md.contains("| N1 |"), "{md}");
    assert!(md.contains("| N4 |"), "{md}");

    let stem_node = built
        .root
        .nodes
        .iter()
        .find(|node| node.name == "stem")
        .unwrap();
    let stem_d = stem_node.fact("d").and_then(Value::number).unwrap();
    let stem_limits = stem_d.fit_limits().unwrap();
    assert!((stem_limits.lower_mm - 0.002).abs() < 1e-9);
    assert!((stem_limits.upper_mm - 0.018).abs() < 1e-9);

    let ring_node = built
        .root
        .nodes
        .iter()
        .find(|node| node.name == "ring")
        .unwrap();
    let ring_body = ring_node
        .nodes
        .iter()
        .find(|node| node.name == "body")
        .unwrap();
    let bore_d = ring_body.fact("bore").and_then(Value::number).unwrap();
    let bore_limits = bore_d.fit_limits().unwrap();
    assert!((bore_limits.lower_mm - 0.0).abs() < 1e-9);
    assert!((bore_limits.upper_mm - 0.025).abs() < 1e-9);

    let mated = mate_fit(40.0, "H7", 40.0, "k6").unwrap();
    assert_eq!(mated.kind, FitClass::Transition);

    let (_svg, _dxf) = draw_checked("drive_pack/main.arcl", Some("main.arcl"));
}
