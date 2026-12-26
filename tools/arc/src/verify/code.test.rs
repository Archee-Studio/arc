use super::check;
use super::parse_triple;
use arc_design::{Design, Library, design};
use arc_solid::Body;

fn solve(text: &str) -> (Design, Vec<Body>) {
    let library = Library::load("test", &|_| Some(text.to_owned()))
        .unwrap_or_else(|errs| panic!("load failed: {errs:?}"));
    design(&library, None).unwrap_or_else(|errs| panic!("solve failed: {errs:?}"))
}

#[test]
fn parses_only_strict_three_number_dimension_codes() {
    assert_eq!(parse_triple("14x25x90"), Some([14.0, 25.0, 90.0]));
    assert_eq!(parse_triple("8 × 7 × 63"), Some([8.0, 7.0, 63.0]));
    assert_eq!(parse_triple("5x6.5x16"), Some([5.0, 6.5, 16.0]));
    assert_eq!(parse_triple("M10x30"), None);
    assert_eq!(parse_triple("6205"), None);
    assert_eq!(parse_triple("ISO4017"), None);
    assert_eq!(parse_triple("8x8"), None);
    assert_eq!(parse_triple("8x8x63x2"), None);
}

#[test]
fn flags_code_dimension_mismatch_and_accepts_rotated_match() {
    let bad = "arc 0.1.0\n\npart key_bad {\n  item_code = \"14x25x90\"\n  body = block { length = 63 mm, width = 8 mm, height = 8 mm }\n}\n\npart asm {\n  k = key_bad {}\n}\n";
    let (design, bodies) = solve(bad);
    let notes = check(&design, &bodies);
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(notes[0].message.contains("14x25x90"), "{notes:?}");

    let good = "arc 0.1.0\n\npart key_ok {\n  code = \"8x7x63\"\n  body = block { length = 63 mm, width = 8 mm, height = 7 mm }\n}\n\npart asm {\n  k = key_ok {}\n}\n";
    let (design, bodies) = solve(good);
    let notes = check(&design, &bodies);
    assert!(notes.is_empty(), "{notes:?}");

    let non_dim = "arc 0.1.0\n\npart brg {\n  code = \"6205\"\n  body = cylinder { d = 52 mm, length = 15 mm }\n}\n\npart asm {\n  b = brg {}\n}\n";
    let (design, bodies) = solve(non_dim);
    let notes = check(&design, &bodies);
    assert!(notes.is_empty(), "{notes:?}");

    let ring_ok = "arc 0.1.0\n\npart ring {\n  code = \"40x62x8\"\n  body = tube { d = 62 mm, bore = 40 mm, length = 8 mm }\n}\n\npart asm {\n  r = ring {}\n}\n";
    let (design, bodies) = solve(ring_ok);
    let notes = check(&design, &bodies);
    assert!(notes.is_empty(), "{notes:?}");

    let ring_bad = "arc 0.1.0\n\npart ring {\n  code = \"40x68x8\"\n  body = tube { d = 62 mm, bore = 40 mm, length = 8 mm }\n}\n\npart asm {\n  r = ring {}\n}\n";
    let (design, bodies) = solve(ring_bad);
    let notes = check(&design, &bodies);
    assert_eq!(notes.len(), 1, "{notes:?}");
}
