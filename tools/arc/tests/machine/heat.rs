use std::fs;
use std::process::Command;

use arc::Record;

fn design(body: &str) -> arc::Design {
    let record = Record {
        files: [(
            "heat.arcl".into(),
            format!("arc 0.1.0\nuse std/material\npart sample {{\n  {body}\n}}\n"),
        )]
        .into(),
        ..Record::default()
    };
    record.design("heat.arcl", None).unwrap()
}

fn found(item: &str, name: &str) -> arc::Value {
    let design = design(&format!("item = {item}\n  found = item.{name}"));
    design.root.fact("found").cloned().unwrap()
}

fn text(item: &str, name: &str) -> String {
    found(item, name).text().unwrap().to_owned()
}

fn number(item: &str, name: &str) -> f64 {
    found(item, name).number().unwrap().base
}

#[test]
fn each_grade_has_the_treatment_its_source_gives() {
    for (name, state, words) in [
        ("C45", "normalised", "normalised, 165÷220 HB"),
        ("40Cr", "tempered", "quenched and tempered, 235÷280 HB"),
        ("S235JR", "rolled", "as rolled"),
        ("GG20", "cast", "as cast"),
        ("CuSn10P", "cast", "as cast"),
    ] {
        let item = format!("treatment {{ name = \"{name}\" }}");
        assert_eq!(text(&item, "chosen"), state, "{name}");
        assert_eq!(text(&item, "words"), words, "{name}");
    }
}

#[test]
fn a_part_may_give_its_own_treatment() {
    let item = "treatment { name = \"C45\", state = \"tempered\" }";
    assert_eq!(text(item, "words"), "quenched and tempered, 185÷240 HB");
    assert_eq!(number(item, "least"), 185.0);
    assert_eq!(number(item, "most"), 240.0);
}

#[test]
fn steel_strength_and_treatment_give_the_same_hardness() {
    for (name, state) in [
        ("C45", "normalised"),
        ("C45", "tempered"),
        ("40Cr", "tempered"),
    ] {
        let steel = format!("steel_strength {{ name = \"{name}\", state = \"{state}\" }}");
        let heat = format!("treatment {{ name = \"{name}\", state = \"{state}\" }}");
        assert_eq!(number(&steel, "hardness"), number(&heat, "least"), "{name}");
        assert_eq!(number(&steel, "most"), number(&heat, "most"), "{name}");
    }
}

fn spot(name: &str) -> String {
    let path = crate::place::own(module_path!()).join(name);
    path.to_str().unwrap().to_owned()
}

#[test]
fn a_part_sheet_states_the_treatment_the_part_holds() {
    let text = "arc 0.1.0\n\nuse std/material\n\npart axle {\n  in state = \"usual\"\n  material = \"C45\"\n  heat = treatment { name = \"C45\", state = state }\n  cad = { kind = \"turned\" }\n  body = cylinder { d = 30 mm k6, length = 90 mm }\n}\n\npart line {\n  cad = { title = { project = \"P-1\" } }\n  plain = axle {}\n  tough = axle { state = \"tempered\" }\n  join tough on plain.body { at = 90 mm }\n}\n";
    let file = spot("heat_sheet.arcl");
    fs::write(&file, text).unwrap();
    for (part, wanted) in [
        ("line.plain", "normalised, 165÷220 HB"),
        ("line.tough", "quenched and tempered, 185÷240 HB"),
    ] {
        let out = spot(&format!("heat_{part}.dxf"));
        let run = Command::new(env!("CARGO_BIN_EXE_arc"))
            .args(["render", &file, "--part", part, "-o", &out])
            .output()
            .unwrap();
        let said = String::from_utf8([run.stdout, run.stderr].concat()).unwrap();
        let sheet = fs::read_to_string(&out).unwrap_or_default();
        assert!(sheet.contains(wanted), "{part}: {said}");
    }
}

#[test]
fn a_worm_sheet_keeps_its_tooth_data_beside_a_treatment() {
    let text = "arc 0.1.0\n\nuse std/material\n\npart pitch {\n  in module = 6 mm\n  in starts = 2\n}\n\npart screw {\n  cad = { whole = true }\n  heat = treatment { name = \"40Cr\" }\n  size = pitch {}\n  thread = cylinder { d = 60 mm, length = 90 mm, cad = { kind = \"worm\" } }\n}\n";
    let file = spot("heat_worm.arcl");
    fs::write(&file, text).unwrap();
    let out = spot("heat_worm.dxf");
    let run = Command::new(env!("CARGO_BIN_EXE_arc"))
        .args(["render", &file, "-o", &out])
        .output()
        .unwrap();
    let said = String::from_utf8([run.stdout, run.stderr].concat()).unwrap();
    let sheet = fs::read_to_string(&out).unwrap_or_default();
    assert!(sheet.contains("Starts"), "{said}");
    assert!(
        !sheet.contains("EN 10083"),
        "a helper list of the grade leaked into the tooth data"
    );
}

#[test]
fn a_material_cites_the_standard_that_covers_it() {
    for (name, standard) in [
        ("C45", "EN 10083-2"),
        ("S355", "EN 10025-2"),
        ("EN-GJL-200", "EN 1561"),
    ] {
        let item = format!("treatment {{ name = \"{name}\" }}");
        assert!(text(&item, "source").starts_with(standard), "{name}");
    }
    let steel = "steel_strength { name = \"C45\", state = \"normalised\" }";
    assert!(!text(steel, "source").contains("EN 10025-2"));
}

#[test]
fn grey_iron_answers_to_its_old_and_its_current_name() {
    for (old, new) in [
        ("GG15", "EN-GJL-150"),
        ("GG20", "EN-GJL-200"),
        ("GG25", "EN-GJL-250"),
    ] {
        for (part, name) in [("material", "density"), ("material", "stiffness")] {
            let item = |grade: &str| format!("{part} {{ name = \"{grade}\" }}");
            assert_eq!(number(&item(old), name), number(&item(new), name), "{old}");
        }
        let item = |grade: &str| format!("treatment {{ name = \"{grade}\" }}");
        assert_eq!(
            text(&item(old), "words"),
            text(&item(new), "words"),
            "{old}"
        );
    }
}
