use super::{item_number, sheet_number};
use crate::Library;

#[test]
fn a_sheet_counts_on_from_the_number_of_its_assembly() {
    for (whole, item, wanted) in [
        ("HGTC-17-07-00", 1, "HGTC-17-07-01"),
        ("HGTC-17-07-00", 12, "HGTC-17-07-12"),
        ("A.000", 7, "A.007"),
        ("HGTC-17-07", 3, "HGTC-17-07-03"),
        ("DA.CTM", 2, "DA.CTM.02"),
        ("REDUCER", 4, "REDUCER-04"),
        ("Task 17 - Variant 7", 11, "Task 17 - Variant 7.11"),
    ] {
        assert_eq!(
            item_number(Some(whole), None, Some(item)).as_deref(),
            Some(wanted)
        );
    }
}

#[test]
fn a_bare_count_gives_way_to_the_list_and_a_full_number_does_not() {
    assert_eq!(
        item_number(Some("PX-200"), Some("01"), Some(9)).as_deref(),
        Some("PX-200-09")
    );
    assert_eq!(
        item_number(Some("PX-200"), Some("QR-7"), Some(9)).as_deref(),
        Some("QR-7")
    );
    assert_eq!(
        item_number(None, Some("01"), Some(9)).as_deref(),
        Some("01")
    );
    assert_eq!(
        item_number(Some("PX-200"), Some("01"), None).as_deref(),
        Some("01")
    );
    assert_eq!(item_number(None, None, Some(9)), None);
}

#[test]
fn a_number_is_read_from_the_part_or_from_its_row() {
    let text = "arc 0.1.0\n\npart pin {\n  cad = { title = { number = \"QR-7\" } }\n  body = cylinder { d = 9 mm, length = 20 mm }\n}\n\npart unit {\n  cad = { sheets = [{ of = \"b\", title = { number = \"QR-8\" } }] }\n  a = pin {}\n  b = pin {}\n  join b on a\n}\n";
    let library = Library::load("unit.arcl", &|_| Some(text.to_owned())).unwrap();
    let design = crate::design(&library, None).unwrap().0;
    assert_eq!(sheet_number(&design.root, "a", 1).as_deref(), Some("QR-7"));
    assert_eq!(sheet_number(&design.root, "", 0), None);
    assert_eq!(sheet_number(&design.root, "b", 2).as_deref(), Some("QR-8"));
}
