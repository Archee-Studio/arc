use std::io::Cursor;

use acadrust::entities::{
    AttributeDefinition, EntityType, Leader, LeaderCreationType, MText, Viewport,
};
use acadrust::{CadDocument, DxfReader, DxfWriter, Handle, Vector3};
use arc_geom::sheet::ops::SheetOp;
use serde_json::{Value, json};

use super::suite::fixture;

fn bolt() -> CadDocument {
    let case = json!({
        "layers": [{"n": "OUTLINE", "lw": 50, "lt": "Continuous", "c": 7}],
        "blocks": [{"n": "BOLT", "e": [{"t": "C", "p": [0, 0], "r": 3}]}],
        "items": [{"h": "a", "t": "L", "p": [0, 0, 10, 0], "l": 0}]
    });
    read(&fixture(&case).0)
}

fn read(bytes: &[u8]) -> CadDocument {
    DxfReader::from_reader(Cursor::new(bytes.to_vec()))
        .and_then(DxfReader::read)
        .unwrap()
}

fn drawn(doc: &CadDocument, items: &Value) -> Result<CadDocument, String> {
    let bytes = DxfWriter::new(doc).write_to_vec().unwrap();
    let names: Vec<String> = (0..items.as_array().unwrap().len())
        .map(|index| format!("~n.{index}"))
        .collect();
    let op: SheetOp = serde_json::from_value(json!({
        "id": "n", "author": "user", "kind": "create", "handles": [],
        "params": {"cmd": "draw", "items": items, "new_handles": names}
    }))
    .unwrap();
    let edited = arc::sheet_edit(&bytes, "dxf", None, &[op])?;
    if edited.applied == 1 {
        Ok(read(&edited.bytes))
    } else {
        Err(format!("{:?}", edited.dropped))
    }
}

fn led(doc: &CadDocument) -> (&Leader, &MText) {
    let leader = doc.entities().find_map(|own| match own {
        EntityType::Leader(own) => Some(own),
        _ => None,
    });
    let note = doc.entities().find_map(|own| match own {
        EntityType::MText(own) => Some(own.as_ref()),
        _ => None,
    });
    (leader.unwrap(), note.unwrap())
}

#[test]
fn a_leader_holds_the_text_it_points_from() {
    let doc = drawn(
        &bolt(),
        &json!([
            {"t": "M", "layer": "OUTLINE", "p": [23, 16], "ht": 3.5, "s": "{8}\nholes"},
            {"t": "G", "layer": "OUTLINE", "p": [0, 0, 20, 15], "note": "~n.0"}
        ]),
    )
    .unwrap();
    let (leader, note) = led(&doc);
    assert_eq!(leader.annotation_handle, note.common.handle);
    assert_eq!(leader.creation_type, LeaderCreationType::WithText);
    assert!(note.common.reactors.contains(&leader.common.handle));
    assert_eq!(note.value, "\\{8\\}\\Pholes");
}

#[test]
fn a_block_with_fields_is_not_placed_empty() {
    let mut doc = bolt();
    let owner = doc.block_records.get("BOLT").unwrap().handle;
    let mut field = AttributeDefinition::new("NO".to_owned(), "No".to_owned(), "1".to_owned());
    field.common.owner_handle = owner;
    doc.add_entity(EntityType::AttributeDefinition(field))
        .unwrap();
    let item = json!([{"t": "I", "layer": "OUTLINE", "bk": "BOLT", "p": [0, 0]}]);
    let said = drawn(&doc, &item).unwrap_err();
    assert!(said.contains("fields to fill in"), "{said}");
}

#[test]
fn an_item_that_cannot_be_drawn_is_refused() {
    let doc = bolt();
    for item in [
        json!({"t": "E", "p": [0, 0], "m": [0, 0], "q": 0.5}),
        json!({"t": "E", "p": [0, 0], "m": [5, 0], "q": 1.5}),
        json!({"t": "I", "bk": "NUT", "p": [0, 0]}),
        json!({"t": "I", "bk": "*Model_Space", "p": [0, 0]}),
        json!({"t": "I", "bk": "BOLT", "p": [0, 0], "sx": 0}),
        json!({"t": "M", "p": [0, 0], "ht": 3, "s": " "}),
        json!({"t": "M", "p": [0, 0], "ht": 3, "s": "a", "j": 12}),
        json!({"t": "G", "p": [0, 0]}),
        json!({"t": "G", "p": [0, 0, 0, 0]}),
        json!({"t": "G", "p": [0, 0, 5, 5], "note": "FFFF"}),
    ] {
        let mut item = item;
        item["layer"] = json!("OUTLINE");
        assert!(drawn(&doc, &json!([item])).is_err(), "{item}");
    }
}

#[test]
fn a_leader_and_an_ellipse_over_a_viewport_take_its_scale() {
    let mut doc = bolt();
    let paper = doc.header.paper_space_block_handle;
    let mut window = Viewport::new();
    window.id = 2;
    window.center = Vector3::new(50.0, 50.0, 0.0);
    (window.width, window.height) = (100.0, 100.0);
    window.view_center = Vector3::new(1050.0, 1050.0, 0.0);
    window.view_height = 200.0;
    window.common.owner_handle = paper;
    doc.add_entity(EntityType::Viewport(Box::new(window)))
        .unwrap();
    let made = drawn(
        &doc,
        &json!([
            {"t": "M", "layer": "OUTLINE", "p": [60, 60], "ht": 3.5, "s": "8"},
            {"t": "G", "layer": "OUTLINE", "p": [40, 40, 58, 60], "note": "~n.0"},
            {"t": "E", "layer": "OUTLINE", "p": [50, 50], "m": [10, 0], "q": 0.5}
        ]),
    )
    .unwrap();
    let model: Handle = made.header.model_space_block_handle;
    let (leader, note) = led(&made);
    assert_eq!(leader.common.owner_handle, model);
    assert!((note.height - 7.0).abs() < 1e-9);
    assert!((leader.vertices[0].x - 1030.0).abs() < 1e-9);
    let values = &leader
        .common
        .extended_data
        .get_record("ACAD")
        .unwrap()
        .values;
    assert!(values.contains(&acadrust::xdata::XDataValue::Real(5.0)));
    let oval = made
        .entities()
        .find_map(|own| match own {
            EntityType::Ellipse(own) => Some(own),
            _ => None,
        })
        .unwrap();
    assert!((oval.major_axis.x - 20.0).abs() < 1e-9);
}
