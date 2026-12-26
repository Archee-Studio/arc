use std::io::Cursor;

use acadrust::entities::{EntityType, Line};
use acadrust::tables::{Layer, LineType, LineTypeElement};
use acadrust::{CadDocument, DxfReader, DxfWriter, Vector3};
use arc_geom::sheet::ops::SheetOp;
use serde_json::{Value, json};

const PERIOD: f64 = 16.5;
const FITS: f64 = 0.999;

fn sheet(lines: &[([f64; 4], f64)]) -> (Vec<u8>, Vec<String>) {
    let mut doc = CadDocument::new();
    doc.header.linetype_scale = 0.25;
    let mut chain = LineType::new("CHAIN");
    chain.elements = vec![
        LineTypeElement::dash(48.0),
        LineTypeElement::space(6.0),
        LineTypeElement::dash(6.0),
        LineTypeElement::space(6.0),
    ];
    chain.pattern_length = 66.0;
    doc.line_types.add(chain).unwrap();
    let mut layer = Layer::new("CENTER");
    layer.line_type = "CHAIN".to_owned();
    doc.layers.add(layer).unwrap();
    let mut names = Vec::new();
    for ([x0, y0, x1, y1], scale) in lines {
        let mut line = Line::from_points(Vector3::new(*x0, *y0, 0.0), Vector3::new(*x1, *y1, 0.0));
        line.common.layer = "CENTER".to_owned();
        line.common.linetype_scale = *scale;
        let handle = doc.add_entity(EntityType::Line(line)).unwrap();
        names.push(format!("{:X}", handle.value()));
    }
    (DxfWriter::new(&doc).write_to_vec().unwrap(), names)
}

fn after(bytes: &[u8], ops: Value) -> (Vec<u8>, Vec<(f64, f64)>) {
    let ops: Vec<SheetOp> = serde_json::from_value(ops).unwrap();
    let edited = arc::sheet_edit(bytes, "dxf", None, &ops).unwrap();
    assert_eq!(edited.dropped.len(), 0, "{:?}", edited.dropped);
    let doc = DxfReader::from_reader(Cursor::new(edited.bytes.clone()))
        .and_then(DxfReader::read)
        .unwrap();
    let lines = doc.entities().filter_map(|own| match own {
        EntityType::Line(own) => Some((own.start.distance(&own.end), own.common.linetype_scale)),
        _ => None,
    });
    let lines = lines.collect();
    (edited.bytes, lines)
}

fn near(got: f64, want: f64) {
    assert!((got - want).abs() < 1e-6, "{got} is not {want}");
}

fn trim(name: &str, edge: &str, at: [f64; 2], made: &[&str]) -> Value {
    json!([{"id": "1", "author": "user", "kind": "replace", "handles": [name],
        "params": {"cmd": "trim", "edges": [edge], "x": at[0], "y": at[1], "new_handles": made}}])
}

fn placed(name: &str, p: [f64; 4]) -> Value {
    json!([{"id": "1", "author": "user", "kind": "replace", "handles": [name],
        "params": {"cmd": "geometry", "items": [{"t": "L", "layer": "CENTER", "p": p}]}}])
}

#[test]
fn a_trimmed_centre_mark_keeps_its_dashes() {
    let fitted = FITS * 13.64 / PERIOD;
    let (bytes, names) = sheet(&[
        ([0.0, 0.0, 0.0, 13.64], fitted),
        ([-5.0, 12.32, 5.0, 12.32], 1.0),
    ]);
    let (_, lines) = after(&bytes, trim(&names[0], &names[1], [0.0, 13.0], &[]));
    near(lines[0].0, 12.32);
    near(lines[0].1, FITS * 12.32 / PERIOD);
    near(lines[1].1, 1.0);
}

#[test]
fn a_centre_mark_made_long_and_put_back_reads_as_before() {
    let fitted = FITS * 13.64 / PERIOD;
    let (bytes, names) = sheet(&[([0.0, 0.0, 0.0, 13.64], fitted)]);
    let (long, lines) = after(&bytes, placed(&names[0], [0.0, 0.0, 0.0, 100.0]));
    near(lines[0].1, 1.0);
    let (_, lines) = after(&long, placed(&names[0], [0.0, 0.0, 0.0, 13.64]));
    near(lines[0].1, fitted);
}

#[test]
fn both_pieces_of_a_cut_centre_line_keep_their_dashes() {
    let (bytes, names) = sheet(&[
        ([0.0, 0.0, 40.0, 0.0], 1.0),
        ([12.0, -5.0, 12.0, 5.0], 0.4),
        ([30.0, -5.0, 30.0, 5.0], 0.4),
    ]);
    let ops = json!([{"id": "1", "author": "user", "kind": "replace", "handles": [names[0]],
        "params": {"cmd": "trim", "edges": [names[1], names[2]], "x": 20.0, "y": 0.0,
            "new_handles": ["~1.0"]}}]);
    let (_, mut lines) = after(&bytes, ops);
    lines.retain(|(length, scale)| (*length, *scale) != (10.0, 0.4));
    lines.sort_by(|a, b| a.0.total_cmp(&b.0));
    assert_eq!(lines.len(), 2);
    for (length, scale) in lines {
        near(scale, FITS * length / PERIOD);
    }
}

#[test]
fn a_scale_someone_chose_stays() {
    let (bytes, names) = sheet(&[
        ([0.0, 0.0, 0.0, 13.64], 0.3),
        ([-5.0, 12.32, 5.0, 12.32], 1.0),
    ]);
    let (_, lines) = after(&bytes, trim(&names[0], &names[1], [0.0, 13.0], &[]));
    near(lines[0].0, 12.32);
    near(lines[0].1, 0.3);
}

#[test]
fn a_new_item_takes_the_dash_scale_it_is_given() {
    let (bytes, _) = sheet(&[]);
    let item = json!({"t": "L", "layer": "CENTER", "p": [0.0, 0.0, 10.0, 0.0], "lz": 0.6});
    let ops = json!([{"id": "1", "author": "user", "kind": "create", "handles": [],
        "params": {"cmd": "break", "items": [item], "new_handles": ["~1.0"]}}]);
    let (_, lines) = after(&bytes, ops);
    near(lines[0].1, 0.6);
}
