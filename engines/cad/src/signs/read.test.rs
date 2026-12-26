use arc_design::Value;

use super::{Look, datum_bases, datum_parts, look};

fn rec(pairs: Vec<(&str, Value)>) -> Value {
    Value::Record(pairs.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
}

fn txt(s: &str) -> Value {
    Value::Text(s.to_owned())
}

#[test]
fn parses_datum_material_modifiers_and_bases() {
    assert_eq!(
        datum_parts("A(M)").unwrap(),
        vec![("A".to_owned(), Some('M'))]
    );
    assert_eq!(
        datum_parts("B(l)").unwrap(),
        vec![("B".to_owned(), Some('L'))]
    );
    assert_eq!(
        datum_parts("C(S)").unwrap(),
        vec![("C".to_owned(), Some('S'))]
    );
    assert_eq!(
        datum_parts("A(M)-B(L)").unwrap(),
        vec![("A".to_owned(), Some('M')), ("B".to_owned(), Some('L'))]
    );
    assert_eq!(datum_bases("A(M)-B(L)"), vec!["A", "B"]);
    assert!(datum_parts("A(X)").is_err());
    assert!(datum_parts("A(M").is_err());
}

#[test]
fn parses_zone_modifiers_and_all_around() {
    for (key, raw, expected) in [
        ("zone", "P", "P"),
        ("zone", "uz", "UZ"),
        ("modifier", "CZ", "CZ"),
        ("modifier", "f", "F"),
        ("zone", "T", "T"),
        ("zone", "U", "U"),
    ] {
        let spec = rec(vec![
            ("tolerance", txt("surface profile")),
            ("value", txt("0.2")),
            (key, txt(raw)),
            ("all_around", Value::Flag(true)),
            ("to", Value::List(vec![txt("A(M)"), txt("B(L)")])),
        ]);
        let Look::Gauge {
            zone,
            all_around,
            to,
            ..
        } = look(&spec).unwrap()
        else {
            panic!("expected gauge");
        };
        assert_eq!(zone.as_deref(), Some(expected));
        assert!(all_around);
        assert_eq!(to, vec!["A(M)", "B(L)"]);
    }
    let bad = rec(vec![
        ("tolerance", txt("flatness")),
        ("value", txt("0.1")),
        ("zone", txt("Q")),
    ]);
    assert!(look(&bad).is_err());
}

#[test]
fn parses_composite_two_tier_gauge() {
    let spec = rec(vec![
        ("tolerance", txt("position")),
        ("value", txt("0.5")),
        ("round", Value::Flag(true)),
        ("material", txt("most")),
        ("to", Value::List(vec![txt("A"), txt("B(M)"), txt("C")])),
        (
            "lower",
            rec(vec![
                ("value", txt("0.1")),
                ("to", txt("A")),
                ("zone", txt("P")),
            ]),
        ),
    ]);
    let Look::Gauge {
        round,
        material,
        lower,
        ..
    } = look(&spec).unwrap()
    else {
        panic!("expected gauge");
    };
    assert!(round);
    assert_eq!(material, Some('M'));
    let lower = lower.unwrap();
    assert_eq!(lower.value, "0.1");
    assert!(lower.round);
    assert_eq!(lower.zone.as_deref(), Some("P"));
    assert_eq!(lower.to, vec!["A"]);
}
