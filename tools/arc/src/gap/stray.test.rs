use arc_design::{Quantity, Value};

use super::{close, stray};
use crate::help::words::HINTS;

#[test]
fn cad_knurl_accepts_all_forms_and_rejects_unknown_fields_or_kinds() {
    let Some(cad) = HINTS.iter().find(|hint| hint.name == "cad") else {
        panic!("missing cad hint");
    };
    let check = |value: Value| {
        let mut out = Vec::new();
        let rec = Value::Record(vec![("knurl".to_owned(), value)]);
        stray("cad", cad.words, &rec, &mut out);
        out
    };
    assert!(check(Value::Flag(true)).is_empty());
    assert!(check(Value::Text("diamond".to_owned())).is_empty());
    assert!(check(Value::Text("straight".to_owned())).is_empty());
    assert!(
        check(Value::Record(vec![
            ("kind".to_owned(), Value::Text("diamond".to_owned())),
            ("pitch".to_owned(), Value::Number(Quantity::length(1.5))),
        ]))
        .is_empty()
    );
    assert!(
        check(Value::Record(vec![
            ("bogus".to_owned(), Value::Flag(true),)
        ]))
        .iter()
        .any(|(msg, _)| msg.contains("takes no `bogus`"))
    );
    assert!(
        check(Value::Record(vec![(
            "kind".to_owned(),
            Value::Text("hex".to_owned()),
        )]))
        .iter()
        .any(|(msg, _)| msg.contains("knows no \"hex\""))
    );
}

#[test]
fn cad_details_accepts_boundary_modes_and_rejects_unknown_value() {
    let Some(cad) = HINTS.iter().find(|hint| hint.name == "cad") else {
        panic!("missing cad hint");
    };
    let check = |mode: &str| {
        let mut out = Vec::new();
        let rec = Value::Record(vec![(
            "details".to_owned(),
            Value::Record(vec![("boundary".to_owned(), Value::Text(mode.to_owned()))]),
        )]);
        stray("cad", cad.words, &rec, &mut out);
        out
    };
    assert!(check("wave").is_empty());
    assert!(check("circle").is_empty());
    assert!(check("none").is_empty());
    assert!(
        check("hex")
            .iter()
            .any(|(msg, _)| msg.contains("knows no \"hex\""))
    );
}

#[test]
fn cad_dims_accepts_kind_and_label_and_rejects_unknown_field() {
    let Some(cad) = HINTS.iter().find(|hint| hint.name == "cad") else {
        panic!("missing cad hint");
    };
    let check = |fields: Vec<(&str, Value)>| {
        let mut out = Vec::new();
        let entry = Value::Record(fields.into_iter().map(|(k, v)| (k.to_owned(), v)).collect());
        let rec = Value::Record(vec![("dims".to_owned(), Value::List(vec![entry]))]);
        stray("cad", cad.words, &rec, &mut out);
        out
    };
    assert!(
        check(vec![
            ("kind", Value::Text("slot_depth".to_owned())),
            ("view", Value::Text("partial right".to_owned())),
            ("side", Value::Text("right".to_owned())),
        ])
        .is_empty()
    );
    assert!(
        check(vec![
            ("label", Value::Text("32".to_owned())),
            ("side", Value::Text("above".to_owned())),
        ])
        .is_empty()
    );
    assert!(
        check(vec![("bogus", Value::Text("x".to_owned()))])
            .iter()
            .any(|(msg, _)| msg.contains("takes no `bogus`"))
    );
}

#[test]
fn only_a_slip_of_the_key_is_taken_for_an_engine() {
    for (typed, meant) in [
        ("dfmm", "dfm"),
        ("cap", "cad"),
        ("mehs", "mesh"),
        ("dosier", "dossier"),
        ("dosseir", "dossier"),
    ] {
        let found = close(typed).map(|hint| hint.name);
        assert_eq!(found, Some(meant), "{typed}");
    }
    for own in [
        "spec", "mass", "beam", "camera", "camber", "decal", "data", "face", "base", "modem",
        "bombe", "economy",
    ] {
        let found = close(own).map(|hint| hint.name);
        assert_eq!(found, None, "{own}");
    }
}

#[test]
fn an_unknown_field_is_answered_with_every_field_the_record_takes() {
    let Some(cad) = HINTS.iter().find(|hint| hint.name == "cad") else {
        panic!("missing cad hint");
    };
    let title = Value::Record(vec![(
        "title".to_owned(),
        Value::Record(vec![("zzzz".to_owned(), Value::Flag(true))]),
    )]);
    let mut out = Vec::new();
    stray("cad", cad.words, &title, &mut out);
    let (message, fix) = out.first().expect("one problem");
    assert!(message.contains("`title` takes no `zzzz`"), "{message}");
    assert!(!fix.contains("more)"), "{fix}");
    let Some(holds) = cad.words.iter().find(|word| word.name == "title") else {
        panic!("cad has no title");
    };
    let arc_design::Holds::Record(words) = holds.holds else {
        panic!("title is not a record");
    };
    for word in words {
        assert!(fix.contains(word.name), "{} missing in {fix}", word.name);
    }
}
