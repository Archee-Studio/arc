use super::check;
use arc_design::{Design, Library, design};

fn solve(text: &str) -> Design {
    let library = Library::load("test", &|_| Some(text.to_owned()))
        .unwrap_or_else(|errs| panic!("load failed: {errs:?}"));
    design(&library, None)
        .unwrap_or_else(|errs| panic!("solve failed: {errs:?}"))
        .0
}

#[test]
fn valid_gdt_marks_emit_no_notes() {
    let text = concat!(
        "arc 0.1.0\n\n",
        "part shaft {\n",
        "  a = cylinder { d = 30 mm, length = 40 mm }\n",
        "  b = cylinder { d = 25 mm, length = 30 mm }\n",
        "  join b on a.end\n",
        "  cad = {\n",
        "    marks = [\n",
        "      { datum = \"A\", face = \"a.side\" },\n",
        "      { datum = \"B\", face = \"a.start\" },\n",
        "      { tolerance = \"flatness\", value = 0.01 mm, face = \"a.start\" },\n",
        "      { tolerance = \"straightness\", value = 0.02 mm, material = \"most\", face = \"a.side\" },\n",
        "      { tolerance = \"run-out\", value = 0.02 mm, to = \"A\", face = \"b.side\" },\n",
        "      { tolerance = \"position\", value = 0.5 mm, material = \"most\", to = [\"A\", \"B\"], face = \"b.side\", lower = { value = 0.1 mm, to = \"A\" } }\n",
        "    ]\n",
        "  }\n",
        "}\n",
    );
    let notes = check(&solve(text));
    assert!(notes.is_empty(), "{notes:?}");
}

#[test]
fn all_five_iso1101_rules_report_in_verify() {
    let cases = [
        (
            "{ tolerance = \"flatness\", value = 0.02 mm, to = \"A\", face = \"a.start\" }",
            "ISO-1101-03",
        ),
        (
            "{ tolerance = \"flatness\", value = 0.02 mm, material = \"most\", face = \"a.start\" }",
            "ISO-1101-08",
        ),
        (
            "{ tolerance = \"run-out\", value = 0.02 mm, material = \"least\", to = \"A\", face = \"a.side\" }",
            "ISO-1101-09",
        ),
        (
            "{ tolerance = \"total run-out\", value = 0.02 mm, face = \"a.side\" }",
            "ISO-1101-09",
        ),
        (
            "{ tolerance = \"position\", value = 0.2 mm, to = [\"A\", \"B\", \"A\"], face = \"a.side\" }",
            "ISO-1101-16",
        ),
        (
            "{ tolerance = \"position\", value = 0.2 mm, to = \"A\", face = \"a.side\", lower = { value = 0.2 mm, to = \"A\" } }",
            "ISO-1101-13",
        ),
    ];
    for (mark, rule) in cases {
        let text = format!(
            "arc 0.1.0\n\npart shaft {{\n  a = cylinder {{ d = 30 mm, length = 40 mm }}\n  cad = {{ marks = [{mark}] }}\n}}\n"
        );
        let notes = check(&solve(&text));
        assert!(
            notes.iter().any(|note| note.message.starts_with(rule)),
            "expected {rule} for {mark}, got {notes:?}"
        );
    }
}
