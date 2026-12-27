use acadrust::CadDocument;
use acadrust::entities::{EntityType, Line, Viewport};
use acadrust::types::Vector3;

use super::{leaves, piled};

fn line(from: (f64, f64), to: (f64, f64)) -> EntityType {
    let at = |p: (f64, f64)| Vector3::new(p.0, p.1, 0.0);
    EntityType::Line(Line::from_points(at(from), at(to)))
}

fn sheet(doc: &mut CadDocument, name: &str, middle: f64) {
    doc.add_layout(name).unwrap();
    let mut port = Viewport::new();
    port.id = 2;
    port.center = Vector3::new(100.0, 50.0, 0.0);
    (port.width, port.height, port.view_height) = (200.0, 100.0, 100.0);
    port.view_center = Vector3::new(middle, 50.0, 0.0);
    port.view_target = Vector3::new(0.0, 0.0, 0.0);
    port.view_direction = Vector3::new(0.0, 0.0, 1.0);
    doc.add_entity_to_layout(EntityType::Viewport(Box::new(port)), name)
        .unwrap();
    doc.add_entity_to_layout(line((0.0, 0.0), (200.0, 0.0)), name)
        .unwrap();
}

fn doc(second: f64) -> CadDocument {
    let mut doc = CadDocument::new();
    for (from, to) in [(10.0, 60.0), (20.0, 50.0), (410.0, 440.0)] {
        doc.add_entity(line((from, 20.0), (to, 20.0))).unwrap();
    }
    sheet(&mut doc, "one", 100.0);
    sheet(&mut doc, "two", second);
    doc
}

#[test]
fn a_set_comes_apart_into_its_sheets() {
    let found = leaves(&doc(500.0)).unwrap();
    let told: Vec<(&str, usize, usize)> = found
        .iter()
        .map(|own| {
            (
                own.name.as_str(),
                own.doc.model_space_entities().count(),
                own.doc.entities_in_block("*Paper_Space").count(),
            )
        })
        .collect();
    assert_eq!(told, [("one", 2, 3), ("two", 1, 3)]);
    assert!(piled(&doc(500.0)).is_empty());
}

#[test]
fn sheets_that_show_one_place_stay_together() {
    assert!(leaves(&doc(105.0)).unwrap().is_empty());
    assert_eq!(piled(&doc(105.0)), ["one", "two"]);
}
