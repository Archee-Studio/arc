use std::fs;
use std::process::Command;

use acadrust::entities::{Circle, Dimension, DimensionLinear, EntityType, Leader, Line, Text};
use acadrust::{CadDocument, DxfWriter, Vector3};
use serde_json::Value;

fn at(x: f64, y: f64) -> Vector3 {
    Vector3::new(x, y, 0.0)
}

fn line(doc: &mut CadDocument, a: (f64, f64), b: (f64, f64)) {
    let own = Line::from_points(at(a.0, a.1), at(b.0, b.1));
    doc.add_entity(EntityType::Line(own)).unwrap();
}

fn text(doc: &mut CadDocument, said: &str, (x, y): (f64, f64)) {
    let own = Text::with_value(said, at(x, y)).with_height(3.5);
    doc.add_entity(EntityType::Text(own)).unwrap();
}

fn size(doc: &mut CadDocument, from: f64, to: f64, said: Option<&str>) {
    let mut own = DimensionLinear::horizontal(at(from, 0.0), at(to, 0.0));
    own.definition_point = at(to, -10.0);
    own.base.text_middle_point = at(f64::midpoint(from, to), -8.0);
    if let Some(said) = said {
        own.base.set_text_override(Some(said.to_owned()));
    }
    let own = EntityType::Dimension(Box::new(Dimension::Linear(own)));
    doc.add_entity(own).unwrap();
}

fn balloon(doc: &mut CadDocument, number: &str, (x, y): (f64, f64), tip: (f64, f64)) {
    let ring = Circle::from_center_radius(at(x, y), 6.0);
    doc.add_entity(EntityType::Circle(ring)).unwrap();
    text(doc, number, (x - 1.2, y - 2.0));
    let mut lead = Leader::new();
    lead.vertices = vec![at(tip.0, tip.1), at(x + 5.4, y - 2.8)];
    doc.add_entity(EntityType::Leader(lead)).unwrap();
}

fn sheet(name: &str) -> String {
    let mut doc = CadDocument::default();
    for (a, b) in [
        ((0.0, 0.0), (200.0, 0.0)),
        ((200.0, 0.0), (200.0, 100.0)),
        ((200.0, 100.0), (0.0, 100.0)),
        ((0.0, 100.0), (0.0, 0.0)),
    ] {
        line(&mut doc, a, b);
    }
    text(&mut doc, "Oil level", (40.0, 50.0));
    text(&mut doc, "\u{2300}28 k6", (150.0, 80.0));
    size(&mut doc, 0.0, 200.0, None);
    size(&mut doc, 10.0, 10.3, None);
    size(&mut doc, 50.0, 78.0, Some("30"));
    balloon(&mut doc, "1", (-20.0, 93.0), (30.0, 70.0));
    balloon(&mut doc, "3", (60.0, 131.0), (80.0, 60.0));
    let path = crate::place::own(module_path!()).join(format!("census_{name}.dxf"));
    fs::write(&path, DxfWriter::new(&doc).write_to_vec().unwrap()).unwrap();
    path.to_str().unwrap().to_owned()
}

fn arc(args: &[&str]) -> (i32, String) {
    let done = Command::new(env!("CARGO_BIN_EXE_arc"))
        .args(args)
        .output()
        .unwrap();
    let mut said = String::from_utf8(done.stdout).unwrap();
    said.push_str(&String::from_utf8(done.stderr).unwrap());
    (done.status.code().unwrap(), said)
}

fn rows(args: &[&str]) -> Vec<Value> {
    let (code, said) = arc(&[args, &["--json"]].concat());
    assert_eq!(code, 0, "{said}");
    serde_json::from_str(&said).unwrap_or_else(|wrong| panic!("{wrong}\n{said}"))
}

#[test]
fn texts_come_with_place_height_layer_and_handle() {
    let file = sheet("texts");
    let (code, said) = arc(&["read", &file, "texts"]);
    assert_eq!(code, 0, "{said}");
    assert!(
        said.contains("\"Oil level\" at [40, 50], h 3.5, layer 0, Model, #"),
        "{said}"
    );
    assert!(said.contains("drawing units"), "{said}");
    let found = rows(&["read", &file, "texts"]);
    let oil = found.iter().find(|row| row["text"] == "Oil level").unwrap();
    assert_eq!(oil["at"], serde_json::json!([40.0, 50.0]));
    assert_eq!(oil["kind"], "text");
}

#[test]
fn like_keeps_the_texts_that_hold_a_word() {
    let file = sheet("like");
    let (code, said) = arc(&["read", &file, "texts", "--like", "oil,k6"]);
    assert_eq!(code, 0, "{said}");
    assert!(
        said.contains("Oil level") && said.contains("28 k6"),
        "{said}"
    );
    assert!(!said.contains("\"1\""), "{said}");
    let (code, said) = arc(&["read", &file, "texts", "--like", "gearbox"]);
    assert_eq!(code, 2, "{said}");
    assert!(said.contains("no row says `gearbox`"), "{said}");
}

#[test]
fn a_place_keeps_what_lies_within_its_reach() {
    let file = sheet("near");
    let (code, said) = arc(&["read", &file, "texts@40,50,5"]);
    assert_eq!(code, 0, "{said}");
    assert!(
        said.contains("Oil level") && said.contains("(0 away)"),
        "{said}"
    );
    assert!(!said.contains("28 k6"), "{said}");
    let (code, said) = arc(&["read", &file, "texts@forty"]);
    assert_eq!(code, 2, "{said}");
    assert!(said.contains("is no place"), "{said}");
}

#[test]
fn dims_tell_value_said_value_and_whether_the_text_fits() {
    let file = sheet("dims");
    let found = rows(&["read", &file, "dims"]);
    let dims: Vec<&Value> = found.iter().filter(|row| row["kind"] == "dim").collect();
    assert_eq!(dims.len(), 3, "{found:?}");
    let wide = dims.iter().find(|row| row["text"] == "200").unwrap();
    assert_eq!(wide["value"], 200.0);
    assert_eq!(wide["fits"], true);
    let tight = dims.iter().find(|row| row["text"] == "0.3").unwrap();
    assert_eq!(tight["fits"], false);
    let other = dims.iter().find(|row| row["text"] == "30").unwrap();
    assert_eq!(other["value"], 28.0);
    assert_eq!(other["stated"], 30.0);
    let (code, said) = arc(&["read", &file, "dims"]);
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("says 30 but measures 28"), "{said}");
    assert!(said.contains("crowded dim2"), "{said}");
}

#[test]
fn fields_pick_the_keys_of_drawing_rows() {
    let file = sheet("fields");
    let (code, said) = arc(&["read", &file, "dims", "--fields", "text,value,fits"]);
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("200\t200.0\ttrue"), "{said}");
}

#[test]
fn balloons_list_numbers_and_the_ones_missing() {
    let file = sheet("balloons");
    let (code, said) = arc(&["read", &file, "balloons"]);
    assert_eq!(code, 0, "{said}");
    assert!(
        said.contains("balloon1") && said.contains("balloon3"),
        "{said}"
    );
    assert!(said.contains("numbered 1 to 3, missing 2"), "{said}");
    let found = rows(&["read", &file, "balloons"]);
    let one = found.iter().find(|row| row["number"] == 1).unwrap();
    assert_eq!(one["points"][0], serde_json::json!([30.0, 70.0]));
}

#[test]
fn layers_and_extents_count_what_the_file_holds() {
    let file = sheet("count");
    let (code, said) = arc(&["read", &file, "layers"]);
    assert_eq!(code, 0, "{said}");
    assert!(
        said.contains("LINE 4") && said.contains("DIMENSION 3"),
        "{said}"
    );
    let (code, said) = arc(&["read", &file, "extents"]);
    assert_eq!(code, 0, "{said}");
    assert!(
        said.contains("header  ") && said.contains("Model  "),
        "{said}"
    );
    let found = rows(&["read", &file, "extents"]);
    let model = found.iter().find(|row| row["name"] == "Model").unwrap();
    assert_eq!(model["low"][0], -26.0);
    assert!(model["count"].as_u64().unwrap() >= 13, "{model:?}");
}

#[test]
fn the_draw_page_teaches_the_readback_calls() {
    let (code, said) = arc(&["--skill", "draw", "readback"]);
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("arc read SHEET.dxf balloons"), "{said}");
}
