use arc_cad::{compose, gdt_issues};

use crate::load;

fn issues(src: &str) -> Vec<(&'static str, String)> {
    let (built, _) = load(src);
    gdt_issues(&built.root)
        .into_iter()
        .map(|issue| (issue.rule, issue.message))
        .collect()
}

fn compose_notes(src: &str) -> Vec<String> {
    let (built, made) = load(src);
    let (_, notes) = compose(&built, &made, &|| Vec::new());
    notes.into_iter().map(|note| note.0).collect()
}

#[test]
fn valid_iso1101_drawing_has_zero_gdt_issues() {
    let src = concat!(
        "part spindle {\n",
        "  left = cylinder { d = 32 mm, length = 30 mm }\n",
        "  mid = cylinder { d = 40 mm, length = 50 mm }\n",
        "  right = cylinder { d = 32 mm, length = 30 mm }\n",
        "  join left, mid, right\n",
        "  cad = {\n",
        "    standard = \"ISO\",\n",
        "    views = [\"front\", \"left\"],\n",
        "    marks = [\n",
        "      { datum = \"A\", face = \"left.side\" },\n",
        "      { datum = \"B\", face = \"right.side\" },\n",
        "      { datum = \"C\", face = \"left.start\" },\n",
        "      { tolerance = \"flatness\", value = 0.01 mm, face = \"left.start\" },\n",
        "      { tolerance = \"straightness\", value = 0.02 mm, material = \"most\", face = \"mid.side\" },\n",
        "      { tolerance = \"roundness\", value = 0.005 mm, face = \"left.side\" },\n",
        "      { tolerance = \"cylindricity\", value = 0.01 mm, face = \"right.side\" },\n",
        "      { tolerance = \"run-out\", value = 0.02 mm, to = \"A-B\", face = \"mid.side\" },\n",
        "      { tolerance = \"total run-out\", value = 0.03 mm, to = \"A-B\", face = \"mid.end\" },\n",
        "      { tolerance = \"perpendicularity\", value = 0.02 mm, to = \"A\", face = \"mid.start\" },\n",
        "      { tolerance = \"position\", value = 0.5 mm, round = true, material = \"most\", to = [\"A\", \"B\", \"C\"], face = \"mid.side\", lower = { value = 0.1 mm, to = \"A\" } }\n",
        "    ]\n",
        "  }\n",
        "}\n",
    );
    assert!(issues(src).is_empty(), "{:?}", issues(src));
    let notes = compose_notes(src);
    assert!(
        !notes.iter().any(|note| note.contains("[ISO-1101-")),
        "{notes:?}"
    );
}

#[test]
fn iso1101_03_rejects_datum_on_form_tolerances() {
    for form in ["straightness", "flatness", "roundness", "cylindricity"] {
        let src = format!(
            "part sample {{\n  body = block {{ length = 40 mm, width = 30 mm, height = 20 mm }}\n  cad = {{ marks = [{{ datum = \"A\", face = \"body.top\" }}, {{ tolerance = \"{form}\", value = 0.02 mm, to = \"A\", face = \"body.front\" }}] }}\n}}\n"
        );
        let found = issues(&src);
        assert!(
            found.iter().any(|(rule, _)| *rule == "ISO-1101-03"),
            "{form}: {found:?}"
        );
        let notes = compose_notes(&src);
        assert!(
            notes.iter().any(|note| note.contains("[ISO-1101-03]")),
            "{form}: {notes:?}"
        );
    }
}

#[test]
fn iso1101_08_rejects_material_modifier_on_non_fos_form_tolerances() {
    for form in ["flatness", "roundness", "cylindricity"] {
        for modifier in ["most", "least"] {
            let src = format!(
                "part sample {{\n  body = cylinder {{ d = 30 mm, length = 40 mm }}\n  cad = {{ marks = [{{ tolerance = \"{form}\", value = 0.02 mm, material = \"{modifier}\", face = \"body.side\" }}] }}\n}}\n"
            );
            let found = issues(&src);
            assert!(
                found.iter().any(|(rule, _)| *rule == "ISO-1101-08"),
                "{form}/{modifier}: {found:?}"
            );
            let notes = compose_notes(&src);
            assert!(
                notes.iter().any(|note| note.contains("[ISO-1101-08]")),
                "{form}/{modifier}: {notes:?}"
            );
        }
    }
}

#[test]
fn iso1101_09_rejects_runout_material_modifier_and_missing_datum() {
    for kind in ["run-out", "total run-out"] {
        let with_mod = format!(
            "part sample {{\n  body = cylinder {{ d = 30 mm, length = 40 mm }}\n  cad = {{ marks = [{{ datum = \"A\", face = \"body.start\" }}, {{ tolerance = \"{kind}\", value = 0.02 mm, material = \"most\", to = \"A\", face = \"body.side\" }}] }}\n}}\n"
        );
        let found_mod = issues(&with_mod);
        assert!(
            found_mod
                .iter()
                .any(|(rule, msg)| *rule == "ISO-1101-09" && msg.contains("(M)")),
            "{kind}: {found_mod:?}"
        );

        let no_datum = format!(
            "part sample {{\n  body = cylinder {{ d = 30 mm, length = 40 mm }}\n  cad = {{ marks = [{{ tolerance = \"{kind}\", value = 0.02 mm, face = \"body.side\" }}] }}\n}}\n"
        );
        let found_no_datum = issues(&no_datum);
        assert!(
            found_no_datum
                .iter()
                .any(|(rule, msg)| *rule == "ISO-1101-09" && msg.contains("datum")),
            "{kind}: {found_no_datum:?}"
        );
        let notes = compose_notes(&no_datum);
        assert!(
            notes.iter().any(|note| note.contains("[ISO-1101-09]")),
            "{kind}: {notes:?}"
        );
    }
}

#[test]
fn iso1101_16_rejects_repeated_datum_in_same_drf() {
    for to in [
        "[\"A\", \"B\", \"A\"]",
        "[\"A-B\", \"A\"]",
        "\"A-A\"",
        "[\"A(M)\", \"A(L)\"]",
    ] {
        let src = format!(
            "part sample {{\n  body = block {{ length = 40 mm, width = 30 mm, height = 20 mm }}\n  cad = {{ marks = [{{ datum = \"A\", face = \"body.top\" }}, {{ datum = \"B\", face = \"body.left\" }}, {{ tolerance = \"position\", value = 0.2 mm, to = {to}, face = \"body.front\" }}] }}\n}}\n"
        );
        let found = issues(&src);
        assert!(
            found.iter().any(|(rule, _)| *rule == "ISO-1101-16"),
            "{to}: {found:?}"
        );
        let notes = compose_notes(&src);
        assert!(
            notes.iter().any(|note| note.contains("[ISO-1101-16]")),
            "{to}: {notes:?}"
        );
    }
}

#[test]
fn iso1101_13_enforces_strictly_smaller_lower_tier_tolerance() {
    let equal_composite = concat!(
        "part sample {\n",
        "  body = block { length = 40 mm, width = 30 mm, height = 20 mm }\n",
        "  cad = {\n",
        "    marks = [\n",
        "      { datum = \"A\", face = \"body.top\" },\n",
        "      { tolerance = \"position\", value = 0.2 mm, to = \"A\", face = \"body.front\", lower = { value = 0.2 mm, to = \"A\" } }\n",
        "    ]\n",
        "  }\n",
        "}\n",
    );
    assert!(
        issues(equal_composite)
            .iter()
            .any(|(rule, _)| *rule == "ISO-1101-13")
    );

    let larger_composite = concat!(
        "part sample {\n",
        "  body = block { length = 40 mm, width = 30 mm, height = 20 mm }\n",
        "  cad = {\n",
        "    marks = [\n",
        "      { datum = \"A\", face = \"body.top\" },\n",
        "      { tolerance = \"position\", value = 0.2 mm, to = \"A\", face = \"body.front\", second = { value = 0.3 mm, to = \"A\" } }\n",
        "    ]\n",
        "  }\n",
        "}\n",
    );
    assert!(
        issues(larger_composite)
            .iter()
            .any(|(rule, _)| *rule == "ISO-1101-13")
    );

    let unit_equal = concat!(
        "part sample {\n",
        "  body = block { length = 40 mm, width = 30 mm, height = 20 mm }\n",
        "  cad = {\n",
        "    marks = [\n",
        "      { datum = \"A\", face = \"body.top\" },\n",
        "      { tolerance = \"position\", value = 0.05 mm, to = \"A\", face = \"body.front\", lower = { value = \"50 um\", to = \"A\" } }\n",
        "    ]\n",
        "  }\n",
        "}\n",
    );
    assert!(
        issues(unit_equal)
            .iter()
            .any(|(rule, _)| *rule == "ISO-1101-13")
    );

    let stacked_violation = concat!(
        "part sample {\n",
        "  body = block { length = 40 mm, width = 30 mm, height = 20 mm }\n",
        "  cad = {\n",
        "    marks = [\n",
        "      { datum = \"A\", face = \"body.top\" },\n",
        "      { tolerance = \"position\", value = 0.1 mm, to = \"A\", face = \"body.front\" },\n",
        "      { tolerance = \"position\", value = 0.2 mm, to = \"A\", face = \"body.front\" }\n",
        "    ]\n",
        "  }\n",
        "}\n",
    );
    assert!(
        issues(stacked_violation)
            .iter()
            .any(|(rule, _)| *rule == "ISO-1101-13")
    );
    assert!(
        compose_notes(stacked_violation)
            .iter()
            .any(|note| note.contains("[ISO-1101-13]"))
    );

    let valid_stacked = concat!(
        "part sample {\n",
        "  body = block { length = 40 mm, width = 30 mm, height = 20 mm }\n",
        "  cad = {\n",
        "    marks = [\n",
        "      { datum = \"A\", face = \"body.top\" },\n",
        "      { tolerance = \"position\", value = 0.5 mm, to = \"A\", face = \"body.front\" },\n",
        "      { tolerance = \"position\", value = 0.1 mm, to = \"A\", face = \"body.front\" }\n",
        "    ]\n",
        "  }\n",
        "}\n",
    );
    assert!(issues(valid_stacked).is_empty());
}
