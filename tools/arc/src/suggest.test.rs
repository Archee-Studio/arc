use arc_syntax::{Report, Source, Span};

use super::enrich::enrich_report;
use super::{MAX_AVAILABLE, available_list, best, damerau_levenshtein, format_fix, rank};

#[test]
fn damerau_levenshtein_handles_transpositions_and_case() {
    assert_eq!(damerau_levenshtein("widht", "width"), 1);
    assert_eq!(damerau_levenshtein("load_cycel", "load_cycle"), 1);
    assert_eq!(damerau_levenshtein("Width", "width"), 0);
    assert_eq!(damerau_levenshtein("ratios", "ratio"), 1);
    assert_eq!(damerau_levenshtein("abc", "xyz"), 3);
}

#[test]
fn best_and_rank_match_edits_substrings_and_shared_prefixes() {
    assert_eq!(
        best("widht", ["length", "width", "height", "depth"]),
        Some("width")
    );
    assert_eq!(
        best("outer_dia", ["inner", "length", "outside", "wide", "hold"]),
        Some("outside")
    );
    assert_eq!(best("rad", ["radius", "length", "width"]), Some("radius"));
    assert_eq!(best("zzz", ["alpha", "beta", "gamma"]), None);
    let top = rank("dim", ["dim_a", "dim_b", "dim_c", "other"], 2);
    assert_eq!(top.len(), 2);
    assert!(top.contains(&"dim_a") && top.contains(&"dim_b"));
}

#[test]
fn format_fix_caps_available_list_at_six() {
    let items = [
        "alpha", "beta", "gamma", "delta", "epsilon", "zeta", "eta", "theta", "iota",
    ];
    let (shown, total) = available_list("alpa", items);
    assert_eq!(shown.len(), MAX_AVAILABLE);
    assert_eq!(total, items.len());
    assert_eq!(shown[0], "alpha");

    let msg = format_fix("alpa", items, "none");
    assert!(msg.contains("did you mean `alpha`?"), "{msg}");
    assert!(msg.contains("(+3 more)"), "{msg}");

    let no_match = format_fix("qqqqq", items, "none");
    assert!(no_match.starts_with("available: "), "{no_match}");
    assert!(no_match.contains("(+3 more)"), "{no_match}");
    assert_eq!(format_fix("x", [], "fallback"), "fallback");
}

#[test]
fn enrich_report_suggests_field_from_file_and_caps_list() {
    let text = "arc 0.1.0\npart box_item {\n  in width = 10 mm\n  in length = 20 mm\n  in height = 5 mm\n  in depth = 2 mm\n  in pitch = 4 mm\n  in angle = 15 deg\n  in count = 3\n  area = width * length\n}\n";
    let source = Source::new("test.arcl", text);
    let report = Report::new(
        &source,
        Span { start: 0, end: 1 },
        "`box_item` has no `widht`",
        "check the field name",
    );
    let enriched = enrich_report(&report, &|name| {
        (name == "test.arcl").then(|| text.to_owned())
    });
    assert!(
        enriched.fix.contains("did you mean `width`?"),
        "{}",
        enriched.fix
    );
    assert!(enriched.fix.contains("available:"), "{}", enriched.fix);
}

#[test]
fn enrich_report_leaves_existing_did_you_mean_untouched() {
    let source = Source::new("test.arcl", "arc 0.1.0\n");
    let report = Report::new(
        &source,
        Span { start: 0, end: 1 },
        "`box_item` has no `widht`",
        "did you mean `width`?",
    );
    let enriched = enrich_report(&report, &|_| None);
    assert_eq!(enriched.fix, "did you mean `width`?");
}

#[test]
fn enrich_report_handles_record_field_errors() {
    let text = "arc 0.1.0\npart item {\n  cfg = { outside = 40 mm, width = 12 mm, hole = 8 mm }\n  x = cfg.outer_dia\n}\n";
    let start = text.find(".outer_dia").unwrap() + 1;
    let source = Source::new("rec.arcl", text);
    let report = Report::new(
        &source,
        Span {
            start,
            end: start + 9,
        },
        "this record has no `outer_dia`",
        "check the field name",
    );
    let enriched = enrich_report(&report, &|name| {
        (name == "rec.arcl").then(|| text.to_owned())
    });
    assert!(
        enriched.fix.contains("did you mean `outside`?"),
        "{}",
        enriched.fix
    );
}
