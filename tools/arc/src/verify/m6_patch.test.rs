use arc_cad::{Anchor, Ink, Item, Look, P2, Sheet, Words};

use super::{audit_and_patch, render_json, render_text};

fn empty_sheet() -> Sheet {
    Sheet {
        name: "test".to_owned(),
        width: 297.0,
        height: 210.0,
        scale: 1.0,
        text: 3.5,
        arrow: 3.0,
        items: Vec::new(),
        frame: Vec::new(),
        told: Vec::new(),
        owed: Vec::new(),
        title: None,
        source: None,
        look: Look::usual(),
        parts: Vec::new(),
    }
}

fn word(at: P2, text: &str) -> Item {
    Item::Words(Words {
        at,
        text: text.to_owned(),
        height: 3.5,
        turn: 0.0,
        anchor: Anchor::Middle,
        ink: Ink::Text,
    })
}

#[test]
fn m6_patch_clean_sheet_reports_zero_collisions() {
    let sheet = empty_sheet();
    let report = audit_and_patch(&sheet);
    assert!(report.clean);
    assert_eq!(report.total, 0);
    assert!(render_text(&report).contains("clean"));
}

#[test]
fn m6_patch_recommends_non_colliding_shift_for_overlapping_text() {
    let mut sheet = empty_sheet();
    sheet.items.push(word(P2::new(100.0, 100.0), "ALPHA"));
    sheet.items.push(word(P2::new(101.0, 100.5), "BETA"));
    let report = audit_and_patch(&sheet);
    assert!(!report.clean);
    assert!(!report.patches.is_empty());
    let first = &report.patches[0];
    assert!(first.shift_mm[0].abs() > 0.0 || first.shift_mm[1].abs() > 0.0);
    assert!(first.snippet.contains("shift ="));
    let json = render_json(&report).unwrap();
    let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(parsed["clean"], false);
}
