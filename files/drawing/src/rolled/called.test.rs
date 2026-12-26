use std::collections::BTreeSet;

use super::{Called, Lies, Parts};

fn handles(own: &str) -> Vec<String> {
    own.split(' ').map(str::to_owned).collect()
}

fn called(number: usize, name: &str, lies: Lies, own: &[String]) -> Called {
    Called {
        number,
        name: name.to_owned(),
        at: [1.0, 2.0],
        lies,
        handles: own.to_vec(),
    }
}

#[test]
fn one_part_is_found_by_its_name_its_number_or_any_line_of_it() {
    let (a, b) = (handles("A1 A2 A3 A4"), handles("B1 B2 B3 B4"));
    let parts = Parts::of([a.as_slice(), b.as_slice()].into_iter()).calling(vec![
        called(12, "Nắp ổ kín", Lies::Inside, &a),
        called(17, "Đệm lót", Lies::Beside, &a),
        called(19, "Ổ lăn", Lies::Inside, &a),
        called(24, "Ổ lăn", Lies::Inside, &b),
        called(14, "Trục", Lies::Inside, &[]),
    ]);
    for asked in ["all:A1", "a1", "A3", "nắp ổ kín", " 12 "] {
        assert_eq!(parts.find(asked), Ok(Some(a.clone())), "{asked}");
    }
    assert_eq!(parts.find("none"), Ok(None));
    let refused = |asked: &str| parts.find(asked).unwrap_err();
    let two = refused("Ổ lăn");
    assert!(
        two.contains("number 19 \"Ổ lăn\" at 1,2: all:A1, 4 items"),
        "{two}"
    );
    assert!(
        two.contains("number 24 \"Ổ lăn\" at 1,2: all:B1, 4 items"),
        "{two}"
    );
    assert!(two.contains("give one of these"), "{two}");
    let beside = refused("Đệm lót");
    assert!(beside.contains("another number points into"), "{beside}");
    assert!(!beside.contains("all:"), "{beside}");
    assert!(!beside.contains("give one of these"), "{beside}");
    assert!(refused("14").contains("no part with a name of its own"));
}

#[test]
fn a_number_that_is_also_a_line_of_another_part_is_not_chosen() {
    let (a, b) = (handles("A1 A2 A3 A4"), handles("B1 12 B3 B4"));
    let parts = Parts::of([a.as_slice(), b.as_slice()].into_iter()).calling(vec![called(
        12,
        "Nắp",
        Lies::Inside,
        &a,
    )]);
    let said = parts.find("12").unwrap_err();
    assert!(said.contains("12 is a line of all:B1"), "{said}");
}

#[test]
fn a_warning_about_a_part_follows_it_when_it_is_named() {
    let (a, b) = (handles("A1 A2 A3 A4"), handles("B1 B2 B3 B4"));
    let notes = [
        (a.clone(), ", its block holds other things too"),
        (b.clone(), ""),
    ];
    let notes = notes.map(|(own, said)| (own, said.to_owned()));
    let parts = Parts::of([a.as_slice(), b.as_slice()].into_iter()).noting(notes.into_iter());
    let said = "note: all:A1, 4 items: its block holds other things too\n";
    assert_eq!(parts.noted(&a), said);
    assert_eq!(parts.noted(&b), "");
    assert_eq!(parts.noted(&handles("A1 A2")), "");
    assert_eq!(parts.noted(&[a, b].concat()), said);
}

#[test]
fn a_note_on_a_part_with_no_lines_is_not_told_of_another_part() {
    let a = handles("A1 A2 A3 A4");
    let notes = vec![
        (
            Vec::new(),
            ", its hatch FF also fills other parts".to_owned(),
        ),
        (a.clone(), ", its own note".to_owned()),
    ];
    let parts = Parts::of([a.as_slice()].into_iter()).noting(notes.into_iter());
    assert_eq!(parts.noted(&a), "note: all:A1, 4 items: its own note\n");
}

#[test]
fn a_part_listed_beside_its_items_keeps_its_warning() {
    let a = handles("A1 A2 A3 A4");
    let whats = [("A1".to_owned(), "hatched part".to_owned())];
    let notes = [(a.clone(), ", A9 is not in this list".to_owned())];
    let parts = Parts::of([a.as_slice()].into_iter())
        .being(whats.into_iter())
        .noting(notes.into_iter());
    let said = parts.within(&handles("A2 A3 FF"));
    assert!(
        said.contains(" all:A1, 4 items, 2 listed here: hatched part, A9 is not in this list\n"),
        "{said}"
    );
    assert_eq!(parts.within(&handles("FF")), "");
}

#[test]
fn a_change_of_one_item_tells_what_it_left_in_few_words() {
    let a: Vec<String> = (0..500).map(|own| format!("A{own}")).collect();
    let parts = Parts::of([a.as_slice()].into_iter());
    let given = BTreeSet::from(["a0".to_owned()]);
    let said = parts.halved(&given, &BTreeSet::from(["A0".to_owned()]));
    assert!(
        said.starts_with("! a0 is one item of the part all:A0, 500 items, and 499"),
        "{said}"
    );
    assert!(said.contains(" and 459 more;"), "{said}");
    let all = a.iter().cloned().collect();
    assert_eq!(parts.halved(&given, &all), "");
    let other = BTreeSet::from(["A7".to_owned()]);
    assert_eq!(parts.halved(&other, &other), "");
}
