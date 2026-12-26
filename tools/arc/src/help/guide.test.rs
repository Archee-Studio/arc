use super::{Whole, skill};

#[test]
fn sheet_title_section_resolves_directly() {
    let out = skill(&["sheet".to_owned(), "title".to_owned()], Whole::Main)
        .expect("arc --skill sheet title should resolve");
    assert!(out.starts_with("## Tables and title block"), "{out}");
    assert!(out.contains("cad = { title = {"), "{out}");
    assert!(out.contains("project"), "{out}");
    assert!(out.contains("number"), "{out}");
}

#[test]
fn sheet_tables_section_remains_intact() {
    let out = skill(&["sheet".to_owned(), "tables".to_owned()], Whole::Main)
        .expect("arc --skill sheet tables should resolve");
    assert!(out.starts_with("## Tables and title block"), "{out}");
}

#[test]
fn sheet_default_shows_all_sections_and_resolves_cad_keywords() {
    let default =
        skill(&["sheet".to_owned()], Whole::Main).expect("arc --skill sheet should resolve");
    for heading in [
        "## View hints",
        "## Sheet hints",
        "## Marks",
        "## Numbers, for parts and size lines",
        "## Choosing sizes",
        "## Tables and title block",
        "## Language",
    ] {
        assert!(
            default.contains(heading),
            "missing `{heading}` in default sheet skill"
        );
    }
    let index_block = default
        .split_once("Sections:")
        .and_then(|(_, rest)| rest.split_once("\n\n"))
        .map_or("", |(block, _)| block);
    assert!(
        !index_block.lines().any(|line| line.starts_with("* ")),
        "index should not mark hidden sections:\n{index_block}"
    );

    for (query, expected_prefix) in [
        ("sections", "## View hints"),
        ("accuracy", "## Part sheets"),
        ("views", "## View hints"),
        ("open", "## View hints"),
        ("marks", "## Marks"),
        ("language", "## Language"),
    ] {
        let out = skill(&["sheet".to_owned(), query.to_owned()], Whole::Main)
            .unwrap_or_else(|err| panic!("arc --skill sheet {query} failed: {err}"));
        assert!(
            out.starts_with(expected_prefix),
            "query `{query}` expected `{expected_prefix}`, got:\n{}",
            out.lines().next().unwrap_or("")
        );
    }
}
