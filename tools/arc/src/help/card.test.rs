use super::compact_source;

#[test]
fn compact_source_shortens_long_metadata_and_keeps_line_count() {
    let long_about = format!("  about = \"{}\"", "word ".repeat(30));
    let long_signs = format!("  let signs = {{ {} }}", "a = \"b\", ".repeat(20));
    let long_notes = format!("  let notes = {{ {} }}", "x = \"y\", ".repeat(20));
    let short_about = "  about = \"short line\"";
    let formula = "  pitch_d = module * teeth";
    let raw = [
        "part gear {",
        &long_about,
        short_about,
        &long_signs,
        &long_notes,
        formula,
        "}",
    ]
    .join("\n");
    let compact = compact_source(&raw);
    assert_eq!(compact.lines().count(), raw.lines().count());
    assert!(compact.len() < raw.len() / 2, "{compact}");
    assert!(compact.contains("  about = \""), "{compact}");
    assert!(compact.contains(short_about), "{compact}");
    assert!(compact.contains("  let signs = ..."), "{compact}");
    assert!(compact.contains("  let notes = ..."), "{compact}");
    assert!(compact.contains(formula), "{compact}");
}
