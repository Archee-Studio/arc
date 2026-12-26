use arc_syntax::{Source, parse};

use super::{FixMode, format_with_options, format_with_width};

#[test]
fn wraps_long_record_line_and_is_idempotent() {
    let src = "arc 0.1.0\n\npart plate {\n  body = block { length = 200 mm, width = 150 mm, height = 25 mm, chamfer = 2 mm, material = \"steel\" }\n}\n";
    let once = format_with_width("plate.arcl", src, 60).unwrap();
    assert!(
        once.lines().all(|line| line.chars().count() <= 60),
        "{once}"
    );
    let twice = format_with_width("plate.arcl", &once, 60).unwrap();
    assert_eq!(once, twice);
}

#[test]
fn keeps_short_lines_single_line_at_default_width() {
    let src = "arc 0.1.0\n\npart box {\n  body = block { length = 20 mm, width = 10 mm, height = 5 mm }\n}\n";
    let formatted = format_with_width("box.arcl", src, 120).unwrap();
    assert_eq!(formatted, src);
}

#[test]
fn fix_rewrites_canonical_forms_idempotently_and_preserves_ast() {
    let src = concat!(
        "arc 0.1.0\n\n",
        "part plate {\n",
        "  in d = 40 mm\n",
        "  in off = 0 mm\n",
        "  in zero_f = 0.0 mm\n",
        "  in len = 10 mm\n",
        "  in span = 30.0 mm\n",
        "  in label = \"0 mm\"\n",
        "  in rng = 0 mm..10 mm\n",
        "  body = block { length = 100 mm, width = 60 mm, height = 10 mm, corners = [\"front left\", \"front right\", \"back left\", \"back right\"] }\n",
        "  side = block { length = 20 mm, width = 10 mm, height = 5 mm, corners = [\"front left\", \"front right\"] }\n",
        "  bore = cylinder { d = fit(d, \"H7\"), length = 10 mm, cut = true }\n",
        "  slot = block { cut = true, length = 8 mm, width = 4 mm, height = 2 mm }\n",
        "  hole = cylinder {\n    d = 6 mm\n    length = 12 mm\n    cut = true\n  }\n",
        "  seat = cylinder { d = fit(d + 2 mm, \"H7/k6\"), length = 8 mm }\n",
        "  keep = cylinder { d = fit(d, my_fit), length = 5 mm }\n",
        "  bad_fit = cylinder { d = fit(d, \"bad\"), length = 5 mm }\n",
        "  flag_cut = cylinder { d = 5 mm, length = 5 mm, cut = is_cut }\n",
        "}\n",
    );
    let once = format_with_options("plate.arcl", src, 120, FixMode::Apply).unwrap();
    assert!(once.contains("in off = 0\n"), "{once}");
    assert!(once.contains("in zero_f = 0\n"), "{once}");
    assert!(once.contains("in len = 10 mm\n"), "{once}");
    assert!(once.contains("in span = 30.0 mm\n"), "{once}");
    assert!(once.contains("in label = \"0 mm\"\n"), "{once}");
    assert!(once.contains("in rng = 0 mm..10 mm\n"), "{once}");
    assert!(once.contains("corners = [\"upright\"]"), "{once}");
    assert!(
        once.contains("corners = [\"front left\", \"front right\"]"),
        "{once}"
    );
    assert!(once.contains("cut bore = cylinder {"), "{once}");
    assert!(once.contains("cut slot = block {"), "{once}");
    assert!(once.contains("cut hole = cylinder {"), "{once}");
    assert!(!once.contains("cut = true"), "{once}");
    assert!(once.contains("d = d @ H7"), "{once}");
    assert!(once.contains("d = (d + 2 mm) @ H7/k6"), "{once}");
    assert!(once.contains("d = fit(d, my_fit)"), "{once}");
    assert!(once.contains("d = fit(d, \"bad\")"), "{once}");
    assert!(once.contains("cut = is_cut"), "{once}");

    let twice = format_with_options("plate.arcl", &once, 120, FixMode::Apply).unwrap();
    assert_eq!(once, twice);

    let (before, br) = parse(&Source::new("plate.arcl", src));
    let (after, ar) = parse(&Source::new("plate.arcl", &once));
    assert!(br.is_empty(), "{br:?}");
    assert!(ar.is_empty(), "{ar:?}");
    assert_eq!(before.parts.len(), after.parts.len());
    assert_eq!(before.parts[0].members.len(), after.parts[0].members.len());
}

#[test]
fn fix_handles_nested_fit_zero_mm_in_minimal_passes() {
    let src = concat!(
        "arc 0.1.0\n\n",
        "part sleeve {\n",
        "  in d = 20 mm\n",
        "  body = cylinder { d = fit(d + 0 mm, \"H7\"), length = 10 mm }\n",
        "}\n",
    );
    let fixed = format_with_options("sleeve.arcl", src, 120, FixMode::Apply).unwrap();
    assert!(fixed.contains("d = (d + 0) @ H7"), "{fixed}");
    let again = format_with_options("sleeve.arcl", &fixed, 120, FixMode::Apply).unwrap();
    assert_eq!(fixed, again);
}
