use std::fs;

use arc_paper::model;

const KIT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../kits/gearbox/");

const APPROVED: [(&str, &str, &str); 2] = [
    (
        "assembly",
        "golden",
        "3da0a3930a1f8384959f2c30596018e7048cc61d4c3b4aad2ec8ed689e9138f0",
    ),
    (
        "gear",
        "golden_gear",
        "b9cc0bd1cebc2249e543d0ea60963625b9d280255156825837beeb112381c6e0",
    ),
];

fn sheet(name: &str) -> String {
    let read = |file: &str| fs::read_to_string(format!("{KIT}{file}")).ok();
    let drawn = model(&format!("{name}.arcl"), &read).map(|model| model.draw().svg());
    assert!(drawn.is_ok(), "{name}: {:?}", drawn.err());
    drawn.unwrap_or_default()
}

#[test]
fn gearbox_sheets_are_the_approved_ones() {
    for (name, file, expected) in APPROVED {
        let actual = blake3::hash(sheet(file).as_bytes()).to_hex().to_string();
        assert_eq!(
            expected, actual,
            "{name} sheet moved: compare it with the golden by eye and by pixel, then update APPROVED"
        );
    }
}
