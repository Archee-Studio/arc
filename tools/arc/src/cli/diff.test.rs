use acadrust::CadDocument;
use acadrust::entities::{Dimension, DimensionLinear, EntityType, Line, Text};
use acadrust::tables::Layer;
use acadrust::types::Vector3;

use super::{Output, cad_diff, is_cad, visual_diff};
use crate::tune::diff::DiffFormat;

fn save_dxf(path: &std::path::Path, dim_val: f64, label: &str, extra_layer: Option<&str>) {
    let mut doc = CadDocument::new();
    let model = doc
        .block_records
        .iter()
        .find(|b| b.name.eq_ignore_ascii_case("*model_space"))
        .map(|b| b.handle)
        .unwrap();
    if let Some(layer) = extra_layer {
        doc.layers.add(Layer::new(layer)).unwrap();
    }
    let mut line = Line::from_coords(0.0, 0.0, 0.0, dim_val, 0.0, 0.0);
    line.common.owner_handle = model;
    line.common.layer = "0".to_owned();
    doc.add_entity(EntityType::Line(line)).unwrap();

    let mut dim =
        DimensionLinear::new(Vector3::new(0.0, 0.0, 0.0), Vector3::new(dim_val, 0.0, 0.0));
    dim.definition_point = Vector3::new(dim_val * 0.5, 10.0, 0.0);
    dim.base.common.owner_handle = model;
    dim.base.common.layer = "0".to_owned();
    dim.base.text_middle_point = Vector3::new(dim_val * 0.5, 10.0, 0.0);
    doc.add_entity(EntityType::Dimension(Box::new(Dimension::Linear(dim))))
        .unwrap();

    let mut text = Text::with_value(label, Vector3::new(5.0, 20.0, 0.0));
    text.height = 3.5;
    text.common.owner_handle = model;
    text.common.layer = "0".to_owned();
    doc.add_entity(EntityType::Text(text)).unwrap();

    acadrust::DxfWriter::new(&doc).write_to_file(path).unwrap();
}

#[test]
fn visual_diff_reports_volume_mass_moved_and_entities() {
    let tmp = tempfile::tempdir().unwrap();
    let old = tmp.path().join("old.arcl");
    let new = tmp.path().join("new.arcl");
    std::fs::write(
        &old,
        "arc 0.1.0\npart block_asm {\n  material = \"S235\"\n  a = block { length = 40 mm, width = 20 mm, height = 20 mm }\n  b = block { length = 10 mm, width = 10 mm, height = 10 mm }\n  join b on a.end { centred = true }\n}\n",
    )
    .unwrap();
    std::fs::write(
        &new,
        "arc 0.1.0\npart block_asm {\n  material = \"S235\"\n  a = block { length = 60 mm, width = 20 mm, height = 20 mm }\n  b = block { length = 10 mm, width = 10 mm, height = 10 mm }\n  join b on a.end { centred = true, lift = 5 mm }\n}\n",
    )
    .unwrap();
    let (text, ok) =
        visual_diff(&old.to_string_lossy(), &new.to_string_lossy(), Output::Text).unwrap();
    assert!(ok);
    assert!(text.contains("vol "), "{text}");
    assert!(text.contains("mass "), "{text}");
    assert!(text.contains("entities "), "{text}");
    assert!(text.contains("moved"), "{text}");
}

#[test]
fn is_cad_matches_dxf_and_dwg_case_insensitively() {
    assert!(is_cad("a.dxf"));
    assert!(is_cad("a.DXF"));
    assert!(is_cad("/tmp/part.dwg"));
    assert!(is_cad("PART.DWG"));
    assert!(!is_cad("part.arcl"));
    assert!(!is_cad("part.step"));
}

#[test]
fn cad_diff_reports_identical_drawings() {
    let tmp = tempfile::tempdir().unwrap();
    let a = tmp.path().join("a.dxf");
    let b = tmp.path().join("b.dxf");
    save_dxf(&a, 40.0, "REV A", None);
    save_dxf(&b, 40.0, "REV A", None);

    let (text, ok) =
        cad_diff(&a.to_string_lossy(), &b.to_string_lossy(), DiffFormat::Text).unwrap();
    assert!(ok);
    assert!(text.contains("identical: no semantic changes"), "{text}");

    let (json, ok) =
        cad_diff(&a.to_string_lossy(), &b.to_string_lossy(), DiffFormat::Json).unwrap();
    assert!(ok);
    let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(parsed["identical"], true);
}

#[test]
fn cad_diff_detects_changed_dim_text_layer_and_extents() {
    let tmp = tempfile::tempdir().unwrap();
    let old = tmp.path().join("old.dxf");
    let new = tmp.path().join("new.dxf");
    save_dxf(&old, 40.0, "REV A", None);
    save_dxf(&new, 55.0, "REV B", Some("CUTS"));

    let (text, ok) = cad_diff(
        &old.to_string_lossy(),
        &new.to_string_lossy(),
        DiffFormat::Text,
    )
    .unwrap();
    assert!(ok);
    assert!(text.contains("CUTS"), "{text}");
    assert!(text.contains("40") && text.contains("55"), "{text}");
    assert!(text.contains("+15.000"), "{text}");
    assert!(text.contains("REV A") && text.contains("REV B"), "{text}");
    assert!(text.contains("extents:"), "{text}");

    let (brief, ok) = cad_diff(
        &old.to_string_lossy(),
        &new.to_string_lossy(),
        DiffFormat::Brief,
    )
    .unwrap();
    assert!(ok);
    assert!(brief.contains("layers +1/-0/~0"), "{brief}");
    assert!(brief.contains("dims +0/-0/~1"), "{brief}");
    assert!(brief.contains("texts +0/-0/~1"), "{brief}");

    let (md, ok) = cad_diff(
        &old.to_string_lossy(),
        &new.to_string_lossy(),
        DiffFormat::Markdown,
    )
    .unwrap();
    assert!(ok);
    assert!(
        md.contains("| Section | Old | New | Added | Removed | Changed |"),
        "{md}"
    );
    assert!(md.contains("| layers |"), "{md}");

    let (json, ok) = cad_diff(
        &old.to_string_lossy(),
        &new.to_string_lossy(),
        DiffFormat::Json,
    )
    .unwrap();
    assert!(ok);
    let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(parsed["identical"], false);
    assert_eq!(parsed["dims"]["changed"][0]["delta"], 15.0);
}

#[test]
fn cad_diff_handles_dwg_files() {
    let tmp = tempfile::tempdir().unwrap();
    let old = tmp.path().join("old.dwg");
    let new = tmp.path().join("new.dwg");
    let mut doc = CadDocument::new();
    let model = doc
        .block_records
        .iter()
        .find(|b| b.name.eq_ignore_ascii_case("*model_space"))
        .map(|b| b.handle)
        .unwrap();
    let mut line = Line::from_coords(0.0, 0.0, 0.0, 30.0, 0.0, 0.0);
    line.common.owner_handle = model;
    doc.add_entity(EntityType::Line(line)).unwrap();
    acadrust::DwgWriter::write_to_file(&old, &doc).unwrap();

    let mut doc2 = CadDocument::new();
    let model2 = doc2
        .block_records
        .iter()
        .find(|b| b.name.eq_ignore_ascii_case("*model_space"))
        .map(|b| b.handle)
        .unwrap();
    let mut line2 = Line::from_coords(0.0, 0.0, 0.0, 60.0, 0.0, 0.0);
    line2.common.owner_handle = model2;
    doc2.add_entity(EntityType::Line(line2)).unwrap();
    let mut t = Text::with_value("NOTE 1", Vector3::new(1.0, 2.0, 0.0));
    t.height = 2.5;
    t.common.owner_handle = model2;
    doc2.add_entity(EntityType::Text(t)).unwrap();
    acadrust::DwgWriter::write_to_file(&new, &doc2).unwrap();

    let (text, ok) = cad_diff(
        &old.to_string_lossy(),
        &new.to_string_lossy(),
        DiffFormat::Text,
    )
    .unwrap();
    assert!(ok);
    assert!(text.contains("NOTE 1"), "{text}");
    assert!(text.contains("1 -> 2 entities"), "{text}");
}
