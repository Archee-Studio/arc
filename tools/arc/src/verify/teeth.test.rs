use super::{check, tooth_tokens};
use arc_design::{Design, Library, design};

fn solve(text: &str) -> Design {
    let library = Library::load("test", &|_| Some(text.to_owned()))
        .unwrap_or_else(|errs| panic!("load failed: {errs:?}"));
    design(&library, None)
        .unwrap_or_else(|errs| panic!("solve failed: {errs:?}"))
        .0
}

#[test]
fn parses_word_bounded_tooth_tokens() {
    assert_eq!(tooth_tokens("Bánh răng z107"), vec![107]);
    assert_eq!(tooth_tokens("Gear Z42 m3"), vec![42]);
    assert_eq!(tooth_tokens("size12 housing z10a"), Vec::<u64>::new());
}

#[test]
fn warns_when_sheet_name_tooth_count_disagrees_with_solved_teeth() {
    let bad = "arc 0.1.0\n\npart wheel {\n  teeth = 108\n  body = cylinder { d = 60 mm, length = 20 mm }\n}\n\npart drive {\n  gear = wheel {}\n  cad = {\n    sheets = [{ of = \"gear\", name = \"Bánh răng z107\" }]\n  }\n}\n";
    let notes = check(&solve(bad));
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(
        notes[0].message.contains("z107") && notes[0].message.contains("108"),
        "{notes:?}"
    );

    let ok = "arc 0.1.0\n\npart wheel {\n  teeth = 108\n  body = cylinder { d = 60 mm, length = 20 mm }\n}\n\npart drive {\n  gear = wheel {}\n  cad = {\n    sheets = [{ of = \"gear\", name = \"Bánh răng z108\" }]\n  }\n}\n";
    let notes = check(&solve(ok));
    assert!(notes.is_empty(), "{notes:?}");
}
