use super::super::judge::self_identity;
use super::super::piece::{Choice, Math};
use super::super::rule::{Verdict, Way};
use super::{covers, tautology};

#[test]
fn lookup_covers_deduplicates_exact_and_subset_choices() {
    let full = Choice {
        title: "Tra bảng".to_owned(),
        by: Vec::new(),
        rows: vec![
            (
                Math::Sign("F".to_owned(), vec!["y".to_owned()]),
                "lực đứng".to_owned(),
                "0 N".to_owned(),
            ),
            (
                Math::Sign("x".to_owned(), Vec::new()),
                "vị trí".to_owned(),
                "−160,6 mm".to_owned(),
            ),
        ],
    };
    let subset = Choice {
        title: "Tra bảng".to_owned(),
        by: Vec::new(),
        rows: vec![(
            Math::Sign("x".to_owned(), Vec::new()),
            "vị trí".to_owned(),
            "−160,6 mm".to_owned(),
        )],
    };
    let different = Choice {
        title: "Tra bảng".to_owned(),
        by: Vec::new(),
        rows: vec![(
            Math::Sign("x".to_owned(), Vec::new()),
            "vị trí".to_owned(),
            "100 mm".to_owned(),
        )],
    };
    assert!(covers(&full, &full));
    assert!(covers(&full, &subset));
    assert!(!covers(&subset, &full));
    assert!(!covers(&full, &different));
}

#[test]
fn tautology_suppresses_self_defining_legends_only() {
    assert!(tautology(
        &Math::Sign("d".to_owned(), vec!["1".to_owned()]),
        "d"
    ));
    assert!(tautology(
        &Math::Sign("d".to_owned(), vec!["1".to_owned()]),
        "d_1."
    ));
    assert!(tautology(&Math::Sign("X".to_owned(), Vec::new()), "x"));
    assert!(!tautology(
        &Math::Sign("d".to_owned(), vec!["1".to_owned()]),
        "đường kính vòng chia"
    ));
    assert!(!tautology(
        &Math::Sign("a".to_owned(), vec!["w".to_owned()]),
        "khoảng cách trục"
    ));
}

#[test]
fn identity_suppresses_self_checks_but_keeps_boundaries() {
    assert!(self_identity(
        "10 mm",
        "10 mm",
        "10 mm",
        "10 mm",
        Way::AtLeast,
        Verdict::Holds
    ));
    assert!(self_identity(
        "d",
        "d",
        "10 mm",
        "10 mm",
        Way::AtMost,
        Verdict::Holds
    ));
    assert!(!self_identity(
        "d",
        "d_min",
        "10 mm",
        "10 mm",
        Way::AtLeast,
        Verdict::Holds
    ));
    assert!(!self_identity(
        "10 mm",
        "10 mm",
        "10 mm",
        "10 mm",
        Way::AtLeast,
        Verdict::Fails
    ));
}
