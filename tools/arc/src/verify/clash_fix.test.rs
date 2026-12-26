use arc_design::Library;

use super::{EscapeDelta, fix_for_clash, parse_escape_hint};
use crate::body::clash::Clash;

#[test]
fn parses_escape_hint_axis_and_sign() {
    assert_eq!(
        parse_escape_hint("move main.pin by +3.5 mm along +Z (depth 3.0 mm)"),
        Some(EscapeDelta {
            axis: 'Z',
            delta_mm: 3.5
        })
    );
    assert_eq!(
        parse_escape_hint("move main.pin by +2.0 mm along -X (depth 1.5 mm)"),
        Some(EscapeDelta {
            axis: 'X',
            delta_mm: -2.0
        })
    );
    assert!(parse_escape_hint("move or resize one").is_none());
}

#[test]
fn builds_machine_fix_updating_join_at_by_escape_delta() {
    let src = "arc 0.1.0\npart main {\n  base = block { length = 40 mm, width = 40 mm, height = 20 mm }\n  pin = cylinder { d = 10 mm, length = 15 mm }\n  join pin on base.top { at = 5 mm }\n}\n";
    let library = Library::load("asm.arcl", &|name| {
        (name == "asm.arcl").then(|| src.to_owned())
    })
    .unwrap();
    let clash = Clash {
        a: "main.pin".to_owned(),
        b: "main.base".to_owned(),
        at: [0.0, 0.0, 20.0],
        depth_mm: Some(2.0),
        escape: Some("move main.pin by +2.5 mm along +Z (depth 2.0 mm)".to_owned()),
        teeth: false,
    };
    let fix = fix_for_clash(&library, &clash).expect("expected machine fix");
    assert_eq!(fix.file, "asm.arcl");
    assert_eq!(&src[fix.start..fix.end], "5 mm");
    assert_eq!(fix.replacement, "7.5 mm");

    let mismatch = Clash {
        escape: Some("move main.pin by +2.5 mm along +X (depth 2.0 mm)".to_owned()),
        ..clash
    };
    assert!(fix_for_clash(&library, &mismatch).is_none());
}

#[test]
fn flips_delta_when_only_second_body_has_join_at() {
    let src = "arc 0.1.0\npart main {\n  base = block { length = 40 mm, width = 40 mm, height = 20 mm }\n  collar = cylinder { d = 20 mm, length = 10 mm }\n  join collar on base.top { at = 12 mm }\n}\n";
    let library = Library::load("flip.arcl", &|name| {
        (name == "flip.arcl").then(|| src.to_owned())
    })
    .unwrap();
    let clash = Clash {
        a: "main.base".to_owned(),
        b: "main.collar".to_owned(),
        at: [0.0, 0.0, 20.0],
        depth_mm: Some(1.5),
        escape: Some("move main.base by +2.0 mm along +Z (depth 1.5 mm)".to_owned()),
        teeth: false,
    };
    let fix = fix_for_clash(&library, &clash).expect("expected flipped machine fix");
    assert_eq!(&src[fix.start..fix.end], "12 mm");
    assert_eq!(fix.replacement, "10 mm");
}
