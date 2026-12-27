use std::path::Path;

use acadrust::CadDocument;
use acadrust::entities::{EntityType, Line};
use acadrust::types::Vector3;

use super::check;
use crate::page::Page;

type Room = [f64; 4];

fn ring(doc: &mut CadDocument, [x, y, wide, high]: Room) {
    let ends = [(x, y), (x + wide, y), (x + wide, y + high), (x, y + high)];
    for (one, two) in ends.iter().zip(ends.iter().cycle().skip(1)) {
        let mut line = Line::from_points(
            Vector3::new(one.0, one.1, 0.0),
            Vector3::new(two.0, two.1, 0.0),
        );
        line.common.layer = "0".to_owned();
        doc.add_entity(EntityType::Line(line)).unwrap();
    }
}

fn found(rings: &[Room]) -> Vec<String> {
    let mut doc = CadDocument::new();
    for room in rings {
        ring(&mut doc, *room);
    }
    let page = Page::from_doc(Path::new("a.dxf"), &doc).unwrap();
    let mut out = Vec::new();
    check(&page, &mut out);
    out.into_iter()
        .map(|own| format!("{:?} {}", own.sure, own.say))
        .collect()
}

#[test]
fn outlines_that_cross_are_two_drawings_in_one_place() {
    let said = found(&[
        [0.0, 0.0, 100.0, 40.0],
        [20.0, -20.0, 30.0, 80.0],
        [70.0, 10.0, 60.0, 60.0],
    ]);
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(
        said.iter().all(|own| own.starts_with("Measured")),
        "{said:?}"
    );
}

#[test]
fn outlines_inside_or_against_each_other_are_one_view() {
    let said = found(&[
        [0.0, 0.0, 100.0, 40.0],
        [20.0, 10.0, 30.0, 20.0],
        [100.0, 5.0, 40.0, 30.0],
        [60.0, 0.0, 20.0, 40.0],
    ]);
    assert_eq!(said, Vec::<String>::new());
}
