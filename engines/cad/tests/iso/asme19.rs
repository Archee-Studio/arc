use arc_cad::{compose, gdt_issues};

use crate::load;

const ADVISORY: &str =
    "ASME Y14.5-2018 withdrew concentricity and symmetry; use position, run-out, or profile";

fn asme19_issues(src: &str) -> Vec<String> {
    let (built, _) = load(src);
    gdt_issues(&built.root)
        .into_iter()
        .filter(|issue| issue.rule == "ASME-19")
        .map(|issue| issue.message)
        .collect()
}

fn asme19_notes(src: &str) -> Vec<String> {
    let (built, made) = load(src);
    let (_, notes) = compose(&built, &made, &|| Vec::new());
    notes
        .into_iter()
        .map(|note| note.0)
        .filter(|text| text.contains("[ASME-19]"))
        .collect()
}

#[test]
fn asme_and_ansi_flag_concentricity_and_symmetry() {
    for std_name in ["ASME", "ANSI"] {
        for tol in ["concentricity", "symmetry"] {
            let src = format!(
                "part shaft {{\n  a = cylinder {{ d = 30 mm, length = 40 mm }}\n  b = cylinder {{ d = 20 mm, length = 25 mm }}\n  join b on a.end\n  cad = {{\n    standard = \"{std_name}\",\n    marks = [\n      {{ datum = \"A\", face = \"a.side\" }},\n      {{ tolerance = \"{tol}\", value = 0.05 mm, to = \"A\", face = \"b.side\" }}\n    ]\n  }}\n}}\n"
            );
            let found = asme19_issues(&src);
            assert_eq!(found.len(), 1, "{std_name}/{tol}: {found:?}");
            assert!(
                found.iter().any(|msg| msg.contains(ADVISORY)),
                "{std_name}/{tol}: {found:?}"
            );
            let notes = asme19_notes(&src);
            assert_eq!(notes.len(), 1, "{std_name}/{tol}: {notes:?}");
        }
    }
}

#[test]
fn iso_family_standards_allow_concentricity_and_symmetry() {
    for std_name in ["ISO", "TCVN", "DIN", "GOST", "JIS", "GB"] {
        for tol in ["concentricity", "symmetry"] {
            let src = format!(
                "part shaft {{\n  a = cylinder {{ d = 30 mm, length = 40 mm }}\n  b = cylinder {{ d = 20 mm, length = 25 mm }}\n  join b on a.end\n  cad = {{\n    standard = \"{std_name}\",\n    marks = [\n      {{ datum = \"A\", face = \"a.side\" }},\n      {{ tolerance = \"{tol}\", value = 0.05 mm, to = \"A\", face = \"b.side\" }}\n    ]\n  }}\n}}\n"
            );
            let found = asme19_issues(&src);
            assert!(found.is_empty(), "{std_name}/{tol}: {found:?}");
            let notes = asme19_notes(&src);
            assert!(notes.is_empty(), "{std_name}/{tol}: {notes:?}");
        }
    }
}

#[test]
fn asme_replacements_pass_without_asme19_advisory() {
    for std_name in ["ASME", "ANSI"] {
        let src = format!(
            "part shaft {{\n  a = cylinder {{ d = 30 mm, length = 40 mm }}\n  b = cylinder {{ d = 20 mm, length = 25 mm }}\n  join b on a.end\n  cad = {{\n    standard = \"{std_name}\",\n    marks = [\n      {{ datum = \"A\", face = \"a.side\" }},\n      {{ tolerance = \"position\", value = 0.05 mm, to = \"A\", face = \"b.side\" }},\n      {{ tolerance = \"run-out\", value = 0.03 mm, to = \"A\", face = \"b.side\" }},\n      {{ tolerance = \"surface profile\", value = 0.04 mm, to = \"A\", face = \"b.side\" }}\n    ]\n  }}\n}}\n"
        );
        assert!(asme19_issues(&src).is_empty(), "{std_name}");
    }
}

#[test]
fn child_node_inherits_root_standard_and_respects_local_override() {
    let inherited = concat!(
        "part sub_inherited {\n",
        "  body = cylinder { d = 20 mm, length = 30 mm }\n",
        "  cad = { marks = [{ datum = \"A\", face = \"body.side\" }, { tolerance = \"concentricity\", value = 0.02 mm, to = \"A\", face = \"body.side\" }] }\n",
        "}\n",
        "part unit {\n",
        "  sub = sub_inherited {}\n",
        "  cad = { standard = \"ASME\" }\n",
        "}\n",
    );
    assert_eq!(asme19_issues(inherited).len(), 1);

    let overridden = concat!(
        "part sub_iso {\n",
        "  body = cylinder { d = 20 mm, length = 30 mm }\n",
        "  cad = { standard = \"ISO\", marks = [{ datum = \"A\", face = \"body.side\" }, { tolerance = \"concentricity\", value = 0.02 mm, to = \"A\", face = \"body.side\" }] }\n",
        "}\n",
        "part unit {\n",
        "  sub = sub_iso {}\n",
        "  cad = { standard = \"ASME\" }\n",
        "}\n",
    );
    assert!(asme19_issues(overridden).is_empty());
}
