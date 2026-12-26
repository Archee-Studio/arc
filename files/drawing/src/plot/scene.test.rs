use acadrust::entities::{
    Circle, Ellipse, Insert, Line, MText, Text, TextHorizontalAlignment, TextVerticalAlignment,
};
use acadrust::types::Vector3;
use acadrust::xdata::{ExtendedDataRecord, XDataValue};
use acadrust::{CadDocument, EntityType};
use arc_geom::sheet::{Mark, Run};

use super::*;

fn tagged(entity: EntityType, id: &str) -> EntityType {
    with_tag(entity, &[&format!("id={id}")])
}

fn with_tag(mut entity: EntityType, fields: &[&str]) -> EntityType {
    let mut record = ExtendedDataRecord::new(TAG_APP);
    for field in fields {
        record.add_value(XDataValue::String((*field).to_owned()));
    }
    entity.common_mut().extended_data.upsert_record(record);
    entity
}

fn words(doc: &mut CadDocument, text: &str, x: f64, fields: &[&str]) {
    let mut cell = Text::with_value(text, Vector3::new(x, 0.0, 0.0));
    cell.height = 2.5;
    doc.add_entity(with_tag(EntityType::Text(cell), fields))
        .unwrap();
}

#[test]
fn mirrored_entities_stand_upright_and_stacks_keep_their_runs() {
    let mut doc = CadDocument::new();
    doc.header.insertion_units = 4;
    let insert = Insert::new("NUT", Vector3::new(10.0, 5.0, 0.0))
        .with_rotation(30_f64.to_radians())
        .with_normal(Vector3::new(0.0, 0.0, -1.0));
    doc.add_entity(EntityType::Insert(insert)).unwrap();
    let mut oval = Ellipse::new();
    oval.major_axis = Vector3::new(10.0, 0.0, 0.0);
    oval.minor_axis_ratio = 0.5;
    oval.start_parameter = 0.0;
    oval.end_parameter = 1.0;
    oval.normal = Vector3::new(0.0, 0.0, -1.0);
    doc.add_entity(EntityType::Ellipse(oval)).unwrap();
    let note = MText::with_value(
        "%%c20{\\H0.7x;\\S+0.02^-0.01;}\\PRa 1.6",
        Vector3::new(0.0, 0.0, 0.0),
    )
    .with_height(5.0);
    doc.add_entity(EntityType::MText(Box::new(note))).unwrap();

    let sheet = scene_of(&doc, None).unwrap().unwrap();
    assert_eq!(sheet.units, "mm");
    let marks: Vec<&Mark> = sheet.items.iter().map(|item| &item.mark).collect();
    let [
        Mark::Insert(placed),
        Mark::Ellipse { params, .. },
        Mark::Text(note),
    ] = marks[..]
    else {
        panic!("{marks:?}");
    };
    assert_eq!(placed.at, [-10.0, 5.0]);
    assert_eq!(placed.scale, [-1.0, 1.0]);
    assert!((placed.rotation + 30.0).abs() < 1e-9, "{}", placed.rotation);
    assert_eq!(*params, Some([-1.0, 0.0]));
    assert_eq!(note.text, "\u{d8}20+0.02/-0.01\nRa 1.6");
    let runs = note.runs.as_ref().unwrap();
    assert_eq!(runs.len(), 2);
    assert!(
        matches!(
            runs[0].as_slice(),
            [Run::Text { text, height: 5.0 }, Run::Stack { upper, lower, kind: '^', height }]
                if text == "\u{d8}20" && upper == "+0.02" && lower == "-0.01" && (*height - 3.5).abs() < 1e-9
        ),
        "{runs:?}"
    );
    assert_eq!(
        sheet.skipped,
        vec![("INSERT of missing block NUT".to_owned(), 1)]
    );
}

#[test]
fn stacked_tolerances_decode_and_bottom_left_text_keeps_its_anchor() {
    let mut doc = CadDocument::new();
    let note =
        MText::with_value("\\S%%p0.02^\\~-0.1;", Vector3::new(0.0, 0.0, 0.0)).with_height(2.5);
    doc.add_entity(EntityType::MText(Box::new(note))).unwrap();
    let mut text = Text::with_value("A", Vector3::new(0.0, 0.0, 0.0));
    text.height = 2.5;
    text.horizontal_alignment = TextHorizontalAlignment::Left;
    text.vertical_alignment = TextVerticalAlignment::Bottom;
    text.alignment_point = Some(Vector3::new(40.0, 7.0, 0.0));
    doc.add_entity(EntityType::Text(text)).unwrap();

    let sheet = scene_of(&doc, None).unwrap().unwrap();
    let marks: Vec<&Mark> = sheet.items.iter().map(|item| &item.mark).collect();
    let [Mark::Text(note), Mark::Text(text)] = marks[..] else {
        panic!("{marks:?}");
    };
    let runs = note.runs.as_ref().unwrap();
    assert!(
        matches!(runs[0].as_slice(), [Run::Stack { upper, lower, .. }] if upper == "\u{b1}0.02" && lower == "\u{a0}-0.1"),
        "{runs:?}"
    );
    assert_eq!(text.anchor, Some(7));
    assert_eq!(text.at, [40.0, 7.0]);
}

#[test]
fn a_model_sheet_keeps_parts_symbols_and_what_it_cannot_show() {
    let mut doc = CadDocument::new();
    let line = Line::from_points(Vector3::new(0.0, 0.0, 0.0), Vector3::new(50.0, 0.0, 0.0));
    doc.add_entity(tagged(EntityType::Line(line), "shaft.1"))
        .unwrap();
    let mut hidden = Line::from_points(Vector3::new(0.0, 0.0, 0.0), Vector3::new(9.0, 9.0, 0.0));
    hidden.common.invisible = true;
    doc.add_entity(EntityType::Line(hidden)).unwrap();
    let mut circle = Circle::new();
    circle.radius = 10.0;
    doc.add_entity(EntityType::Circle(circle)).unwrap();
    let mut text = Text::with_value("%%c20 %%p0,1 45%%d", Vector3::new(5.0, 5.0, 0.0));
    text.height = 3.5;
    doc.add_entity(tagged(EntityType::Text(text), "shaft.1"))
        .unwrap();

    let sheet = scene_of(&doc, None).unwrap().unwrap();
    assert_eq!(sheet.layout, MODEL);
    assert_eq!(sheet.items.len(), 3);
    assert_eq!(sheet.next_id, 3);
    assert_eq!(sheet.parts, vec![("shaft.1".to_owned(), vec![0, 2])]);
    let Some(Mark::Text(lettering)) = sheet.items.get(2).map(|item| &item.mark) else {
        panic!("{:?}", sheet.items);
    };
    assert_eq!(lettering.text, "\u{d8}20 \u{b1}0,1 45\u{b0}");
    assert!(
        sheet.extents[2] >= 50.0 && sheet.extents[0] <= -10.0,
        "{:?}",
        sheet.extents
    );
}

#[test]
fn parts_are_grouped_by_their_parts_list_names() {
    let mut doc = CadDocument::new();
    let line = Line::from_points(Vector3::new(0.0, 0.0, 0.0), Vector3::new(50.0, 0.0, 0.0));
    doc.add_entity(tagged(EntityType::Line(line), "housing.body"))
        .unwrap();
    let ring = Circle::from_center_radius(Vector3::new(20.0, 20.0, 0.0), 5.0);
    doc.add_entity(with_tag(EntityType::Circle(ring), &["id=item.1", "item=1"]))
        .unwrap();
    let pin = Circle::from_center_radius(Vector3::new(40.0, 20.0, 0.0), 2.0);
    doc.add_entity(with_tag(EntityType::Circle(pin), &["id=item.2", "item=2"]))
        .unwrap();
    words(&mut doc, "Tên gọi", 100.0, &["id=table.bom"]);
    words(&mut doc, "1", 80.0, &["id=bom.row.1", "item=1"]);
    words(
        &mut doc,
        "Ổ lăn 6205",
        100.0,
        &["id=bom.row.1", "item=1", "role=cell.name"],
    );
    words(&mut doc, "2", 80.0, &["id=bom.row.2", "item=2"]);
    words(&mut doc, "Chốt định vị", 100.0, &["id=bom.row.2", "item=2"]);
    words(&mut doc, "Thép 45", 140.0, &["id=bom.row.2", "item=2"]);
    let loose = Circle::from_center_radius(Vector3::new(60.0, 20.0, 0.0), 1.0);
    doc.add_entity(EntityType::Circle(loose)).unwrap();

    let sheet = scene_of(&doc, None).unwrap().unwrap();
    let ids: Vec<&str> = sheet.parts.iter().map(|(id, _)| id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "bom.row.1",
            "bom.row.2",
            "housing.body",
            "item.1",
            "item.2",
            "table.bom"
        ]
    );
    let keys: Vec<&str> = sheet.groups.iter().map(|g| g.key.as_str()).collect();
    assert_eq!(keys, ["housing", "bearings", "fasteners", "list"]);
    assert_eq!(sheet.items.len(), 10);
    assert_eq!(
        sheet.group_of,
        [
            Some(0),
            Some(1),
            Some(2),
            Some(3),
            Some(3),
            Some(3),
            Some(3),
            Some(3),
            Some(3),
            None
        ]
    );
    assert!(sheet.groups[3].annotates && !sheet.groups[0].annotates);
    assert_eq!(sheet.groups[1].name, "Bearings and seals");
}
