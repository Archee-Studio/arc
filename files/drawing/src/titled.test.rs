use acadrust::entities::Text;
use acadrust::{CadDocument, EntityType, Vector3};

use super::titled_text;
use crate::scene_of;

fn read(words: &[(&str, f64, f64)]) -> String {
    let mut doc = CadDocument::new();
    for (said, x, y) in words {
        let own = Text::with_value(*said, Vector3::new(*x, *y, 0.0)).with_height(2.5);
        doc.add_entity(EntityType::Text(own)).unwrap();
    }
    titled_text(&scene_of(&doc, Some("Model")).unwrap().unwrap())
}

#[test]
fn a_label_and_its_value_in_one_text_are_told() {
    let said = read(&[
        ("Tỉ lệ: 1:2", 10.0, 24.0),
        ("Người vẽ: An", 10.0, 55.0),
        ("Tỉ lệ chiều dài: 1:1", 90.0, 24.0),
        ("Scale: 1:5", 200.0, 24.0),
    ]);
    assert!(said.contains(", 4:\n"), "{said}");
    assert!(said.contains("\"Tỉ lệ: 1:2\" at 10,24"), "{said}");
}

#[test]
fn a_value_right_under_its_label_is_told_and_one_beside_is_not() {
    let said = read(&[
        ("Tỉ lệ", 10.0, 37.0),
        ("1:1,5", 10.0, 32.0),
        ("Khối lượng", 40.0, 37.0),
        ("240 kg", 44.0, 32.0),
    ]);
    assert!(said.contains(", 1:\n"), "{said}");
    assert!(said.contains("\"1:1,5\", at 10,37"), "{said}");
}

#[test]
fn a_blank_to_fill_in_a_list_header_and_plain_words_are_left_out() {
    let said = read(&[
        ("Ngày: ........", 10.0, 24.0),
        ("Vật liệu", 40.0, 60.0),
        ("Thép C45", 40.0, 55.0),
        ("Tỉ lệ", 70.0, 60.0),
        ("Khối lượng", 70.0, 55.0),
        ("Ghi chú: xem tờ 2", 10.0, 90.0),
    ]);
    assert_eq!(said, "");
}
