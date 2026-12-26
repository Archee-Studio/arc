use arc_syntax::{Source, format, parse};

use super::*;

#[test]
fn a_hit_keeps_its_form_place_and_note() {
    let text = "worm_mesh { torque: torque, starts = 2 }  [use std/worm]\n    how a worm turns\n    settle first: power\n\nnothing fits `v_belt`\n    fix: say it in other words\n";
    let found = hits(text);
    assert_eq!(found.len(), 2);
    let first = found.first().unwrap();
    assert_eq!(first.name, "worm_mesh");
    assert_eq!(first.form, "worm_mesh { torque: torque, starts = 2 }");
    assert_eq!(first.place.as_deref(), Some("use std/worm"));
    assert_eq!(first.note, "how a worm turns\nsettle first: power");
    let rows: Vec<serde_json::Value> = serde_json::from_str(&json(text).unwrap()).unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[1]["note"], "fix: say it in other words");
}

#[test]
fn all_seven_idioms_parse_and_format_idempotently() {
    assert_eq!(IDIOMS.len(), 7);
    let expected = [
        "shaft-stack",
        "bearing-cover",
        "cast-housing",
        "keyed-hub",
        "bolt-pattern",
        "detail-gear",
        "a0-assembly",
    ];
    for name in expected {
        let (text, ok) = idiom(name, IdiomFormat::Text).unwrap();
        assert!(ok, "{name}: {text}");
        let found = IDIOMS.iter().find(|i| i.name == name).unwrap();
        assert!(
            found.code.lines().count() <= 20,
            "{name} has {} lines",
            found.code.lines().count()
        );
        let (_, reports) = parse(&Source::new(format!("{name}.arcl"), found.code.as_str()));
        assert!(reports.is_empty(), "{name} parse errors: {reports:?}");
        let pass1 = format(&Source::new(format!("{name}.arcl"), found.code.as_str()));
        let (_, reports1) = parse(&Source::new(format!("{name}.arcl"), pass1.as_str()));
        assert!(
            reports1.is_empty(),
            "{name} formatted parse errors: {reports1:?}\n{pass1}"
        );
        let pass2 = format(&Source::new(format!("{name}.arcl"), pass1.as_str()));
        assert_eq!(
            pass1, pass2,
            "{name} format not 1-pass idempotent:\n--- pass1 ---\n{pass1}\n--- pass2 ---\n{pass2}"
        );
    }
    let (listing, ok) = idiom("", IdiomFormat::Text).unwrap();
    assert!(ok);
    for name in expected {
        assert!(listing.contains(name), "listing missing {name}");
    }
    let err = idiom("no-such-idiom", IdiomFormat::Text).unwrap_err();
    assert!(err.contains("shaft-stack"), "{err}");
}
