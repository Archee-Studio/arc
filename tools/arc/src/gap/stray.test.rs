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
