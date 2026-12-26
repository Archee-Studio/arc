use arc_syntax::{Report, Source, Span};

use super::enrich_report;

#[test]
fn leaves_prose_fix_with_has_untouched() {
    let text = "arc 0.1.0\npart box_item {\n  in width = 10 mm\n  in length = 20 mm\n}\n";
    let source = Source::new("test.arcl", text);
    let prose = "this part has a sealed input; remove it before overriding";
    let report = Report::new(
        &source,
        Span { start: 0, end: 1 },
        "`box_item` has no `widht`",
        prose,
    );
    let enriched = enrich_report(&report, &|name| {
        (name == "test.arcl").then(|| text.to_owned())
    });
    assert_eq!(enriched.fix, prose);
}

#[test]
fn leaves_prose_fix_with_many_commas_untouched() {
    let text = "arc 0.1.0\npart box_item {\n  in width = 10 mm\n  in length = 20 mm\n}\n";
    let source = Source::new("test.arcl", text);
    let prose = "set a, b, c, d, e, f, g, h before verifying";
    let report = Report::new(
        &source,
        Span { start: 0, end: 1 },
        "`box_item` has no `widht`",
        prose,
    );
    let enriched = enrich_report(&report, &|name| {
        (name == "test.arcl").then(|| text.to_owned())
    });
    assert_eq!(enriched.fix, prose);
}

#[test]
fn leaves_unrelated_message_with_generic_fix_untouched() {
    let text = "arc 0.1.0\npart box_item {\n  in width = 10 mm\n}\n";
    let source = Source::new("test.arcl", text);
    let report = Report::new(
        &source,
        Span { start: 0, end: 1 },
        "part `box_item` failed geometry validation",
        "check the name",
    );
    let enriched = enrich_report(&report, &|name| {
        (name == "test.arcl").then(|| text.to_owned())
    });
    assert_eq!(enriched.fix, "check the name");
}

#[test]
fn preserves_distinct_advice_when_generic_prefix_matches() {
    let text = "arc 0.1.0\npart box_item {\n  in width = 10 mm\n  in length = 20 mm\n}\n";
    let source = Source::new("test.arcl", text);
    let existing = "check the field name; sealed inputs cannot be overridden";
    let report = Report::new(
        &source,
        Span { start: 0, end: 1 },
        "`box_item` has no `widht`",
        existing,
    );
    let enriched = enrich_report(&report, &|name| {
        (name == "test.arcl").then(|| text.to_owned())
    });
    assert!(enriched.fix.starts_with(existing), "{}", enriched.fix);
    assert!(
        enriched.fix.contains("did you mean `width`?"),
        "{}",
        enriched.fix
    );
}

#[test]
fn replaces_raw_uncapped_candidate_list_fix() {
    let text = "arc 0.1.0\npart box_item {\n  in width = 10 mm\n  in length = 20 mm\n  in height = 5 mm\n  in depth = 2 mm\n  in pitch = 4 mm\n  in angle = 15 deg\n  in count = 3\n  in wall = 1 mm\n}\n";
    let source = Source::new("test.arcl", text);
    let raw_list = "`box_item` has width, length, height, depth, pitch, angle, count, wall";
    let report = Report::new(
        &source,
        Span { start: 0, end: 1 },
        "`box_item` has no `widht`",
        raw_list,
    );
    let enriched = enrich_report(&report, &|name| {
        (name == "test.arcl").then(|| text.to_owned())
    });
    assert!(
        enriched.fix.starts_with("did you mean `width`?"),
        "{}",
        enriched.fix
    );
    assert!(enriched.fix.contains("(+2 more)"), "{}", enriched.fix);
}

#[test]
fn replaces_raw_available_inputs_list_fix() {
    let text = "arc 0.1.0\npart box_item {\n  in width = 10 mm\n  in length = 20 mm\n}\n";
    let source = Source::new("test.arcl", text);
    let report = Report::new(
        &source,
        Span { start: 0, end: 1 },
        "`box_item` has no `widht`",
        "available inputs: width, length, height, depth, pitch, angle, count",
    );
    let enriched = enrich_report(&report, &|name| {
        (name == "test.arcl").then(|| text.to_owned())
    });
    assert!(
        enriched.fix.starts_with("did you mean `width`?"),
        "{}",
        enriched.fix
    );
    assert!(enriched.fix.contains("(+1 more)"), "{}", enriched.fix);
}
