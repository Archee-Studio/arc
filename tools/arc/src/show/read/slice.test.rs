use super::filter_source;

#[test]
fn match_miss_lists_up_to_five_declared_symbols() {
    let src = "arc 0.1.0\n\npart alpha {}\ntable beta {}\npart gamma {}\npart alpha {}\npart delta {}\ntable epsilon {}\npart zeta {}\n";
    let err =
        filter_source(src, 1, None, &["missing".to_owned()]).expect_err("expected match miss");
    assert!(err.contains("no line matched `missing`"), "{err}");
    assert!(
        err.contains("available parts/tables: alpha, beta, gamma, delta, epsilon"),
        "{err}"
    );
    assert!(!err.contains("zeta"), "{err}");
}

#[test]
fn match_supports_pipe_alternation_on_material_source() {
    let src = include_str!("../../../../../std/parts/material.arcl");
    let got = filter_source(src, 1, None, &["42CrMo4|40Cr|C45".to_owned()])
        .expect("pipe alternation matches");
    assert!(got.contains("42CrMo4"), "{got}");
    assert!(got.contains("40Cr"), "{got}");
    assert!(got.contains("C45"), "{got}");
}

#[test]
fn parse_lines_accepts_colon_comma_and_dash_ranges() {
    assert_eq!(super::parse_lines("1:240"), Ok((1, 240)));
    assert_eq!(super::parse_lines("1,240"), Ok((1, 240)));
    assert_eq!(super::parse_lines("1-240"), Ok((1, 240)));
    assert_eq!(super::parse_lines("10:"), Ok((10, usize::MAX)));
    assert_eq!(super::parse_lines(":20"), Ok((1, 20)));
    assert!(super::parse_lines("-5").is_err());
    assert!(super::parse_lines("20:10").is_err());
}

#[test]
fn notes_is_treated_as_prose_fact() {
    assert!(crate::show::read::is_prose_fact("notes"));
    assert!(crate::show::read::is_prose_fact("about"));
    assert!(crate::show::read::is_prose_fact("source"));
    assert!(crate::show::read::is_prose_fact("signs"));
    assert!(!crate::show::read::is_prose_fact("teeth"));
}

#[test]
fn lines_past_the_end_give_the_last_lines_and_say_so() {
    let text = "a\nb\nc\nd\n";
    let shown = super::filter_source(text, 1, Some("9:11"), &[]).unwrap();
    assert!(shown.starts_with("[the file has 4 lines"), "{shown}");
    assert!(shown.ends_with("b\nc\nd\n"), "{shown}");
    let open = super::filter_source(text, 1, Some("9:"), &[]).unwrap();
    assert!(open.ends_with("a\nb\nc\nd\n"), "{open}");
}
