use super::search;

fn run(query: &str) -> String {
    let words: Vec<String> = query.split_whitespace().map(str::to_owned).collect();
    search(&words).expect("search ok").0
}

#[test]
fn engineering_aliases_return_hits() {
    for query in [
        "surface_finish",
        "roughness",
        "kind_turned",
        "turned_part",
        "cast_part",
        "toothed",
        "gear_mesh",
        "mesh_pair",
        "sheet_table",
        "parts_sheet",
        "spline_hub",
        "taper_lock",
    ] {
        let out = run(query);
        assert!(!out.trim().is_empty(), "{query}: empty output");
        assert!(
            !out.starts_with("nothing fits"),
            "{query}: unexpected miss:\n{out}"
        );
    }
}

#[test]
fn non_lint_queries_rank_parts_and_hints_above_rules() {
    for query in ["surface_finish", "spline_hub", "roughness"] {
        let out = run(query);
        let first_hit = out
            .lines()
            .find(|line| !line.trim().is_empty() && !line.starts_with("nothing is called"))
            .unwrap_or_default();
        assert!(
            !first_hit.contains("[arc verify FILE std/"),
            "{query}: rule ranked first:\n{out}"
        );
    }
}

#[test]
fn cad_audit_codes_return_actionable_hits() {
    for code in [
        "CAD_COUNT",
        "CAD_VIEWS_DISAGREE",
        "CAD_NO_BALLOON",
        "CAD_GIVEN_TWICE",
    ] {
        let out = run(code);
        assert!(
            out.contains(code) && !out.starts_with("nothing fits"),
            "{code}: missing from search:\n{out}"
        );
    }
}

#[test]
fn a_limit_keeps_the_first_lines_and_says_how_many_were_left() {
    let text = "a\nb\nc\nd\n".to_owned();
    assert_eq!(super::limited(text.clone(), None), text);
    assert_eq!(super::limited(text.clone(), Some(4)), text);
    assert_eq!(
        super::limited(text, Some(2)),
        "a\nb\n... 2 more lines; leave out --limit to see them\n"
    );
}
