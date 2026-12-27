use super::{handed, numbered, paged};
use arc_design::{Design, Library, Value, design};

const TRAIN: &str = "arc 0.1.0\n\npart wheel {\n  in module = 2 mm\n  in teeth = 30\n  cad = { kind = \"toothed\" }\n  body = block { length = 10 mm, width = 10 mm, height = 10 mm }\n}\n\npart rate {\n  in module = 2 mm\n  in teeth = 30\n  in mate_teeth = 60\n  in grade = 8\n}\n\npart train {\n  cad = { title = { number = \"HG-17-07-00\" } }\n  pair = rate {}\n  pinion = wheel {}\n}\n";

fn read(text: &str) -> Design {
    let library = Library::load("test", &|_| Some(text.to_owned()));
    let library = library.unwrap_or_else(|_| panic!("the test design reads"));
    design(&library, None)
        .unwrap_or_else(|_| panic!("the test design works out"))
        .0
}

fn title(part: &Design) -> Option<&str> {
    part.root.hint("cad", "title")?.field("number")?.text()
}

#[test]
fn a_part_sheet_takes_its_number_from_the_assembly() {
    let whole = read(TRAIN);
    let Some(mut part) = whole.part("pinion") else {
        panic!("the pinion is a part of the train");
    };
    handed(&whole, &mut part);
    numbered(&whole, &mut part, || Some(2));
    assert_eq!(title(&part), Some("HG-17-07-02"));
}

#[test]
fn a_number_of_its_own_wins_and_none_is_invented() {
    let own = TRAIN.replace(
        "cad = { kind = \"toothed\" }",
        "cad = { kind = \"toothed\", title = { number = \"OWN-1\" } }",
    );
    let whole = read(&own);
    let Some(mut part) = whole.part("pinion") else {
        panic!("the pinion is a part of the train");
    };
    handed(&whole, &mut part);
    numbered(&whole, &mut part, || Some(2));
    assert_eq!(title(&part), Some("OWN-1"));
    let bare = read(&TRAIN.replace(" title = { number = \"HG-17-07-00\" } ", " "));
    let Some(mut part) = bare.part("pinion") else {
        panic!("the pinion is a part of the train");
    };
    handed(&bare, &mut part);
    numbered(&bare, &mut part, || Some(2));
    assert_eq!(title(&part), None);
    let whole = read(TRAIN);
    let Some(mut part) = whole.part("pinion") else {
        panic!("the pinion is a part of the train");
    };
    numbered(&whole, &mut part, || None);
    assert_eq!(title(&part), None);
}

#[test]
fn a_bare_count_in_a_numbered_assembly_gives_way_to_the_list() {
    let own = TRAIN.replace(
        "cad = { kind = \"toothed\" }",
        "cad = { kind = \"toothed\", title = { number = \"01\" } }",
    );
    let whole = read(&own);
    let Some(mut part) = whole.part("pinion") else {
        panic!("the pinion is a part of the train");
    };
    handed(&whole, &mut part);
    numbered(&whole, &mut part, || Some(2));
    assert_eq!(title(&part), Some("HG-17-07-02"));
}

#[test]
fn the_accuracy_grade_comes_from_the_sums_of_the_same_teeth() {
    let whole = read(TRAIN);
    let Some(mut part) = whole.part("pinion") else {
        panic!("the pinion is a part of the train");
    };
    handed(&whole, &mut part);
    let grade = part.root.hint("cad", "accuracy").and_then(Value::text);
    assert_eq!(grade, Some("8"));
    let other = read(&TRAIN.replace("in teeth = 30\n  in mate", "in teeth = 31\n  in mate"));
    let Some(mut part) = other.part("pinion") else {
        panic!("the pinion is a part of the train");
    };
    handed(&other, &mut part);
    assert_eq!(part.root.hint("cad", "accuracy"), None);
}

#[test]
fn a_grade_never_worked_out_is_left_owed() {
    let whole = read(&TRAIN.replace("in grade = 8", "in grade = 0"));
    let Some(mut part) = whole.part("pinion") else {
        panic!("the pinion is a part of the train");
    };
    handed(&whole, &mut part);
    assert_eq!(part.root.hint("cad", "accuracy"), None);
}

#[test]
fn a_worm_wheel_and_its_worm_take_the_grade_of_their_sum() {
    let text = "arc 0.1.0\n\npart wheel {\n  in module = 6 mm\n  in teeth = 40\n  cad = { kind = \"worm wheel\" }\n  body = block { length = 10 mm, width = 10 mm, height = 10 mm }\n}\n\npart screw {\n  in module = 6 mm\n  in starts = 2\n  thread = block { length = 10 mm, width = 10 mm, height = 10 mm, cad = { kind = \"worm\" } }\n}\n\npart rate {\n  in module = 6 mm\n  in teeth = 40\n  in starts = 2\n  in grade = 7\n}\n\npart drive {\n  pair = rate {}\n  big = wheel {}\n  small = screw {}\n  join small on big\n}\n";
    let whole = read(text);
    for name in ["big", "small"] {
        let Some(mut part) = whole.part(name) else {
            panic!("{name} is a part of the drive");
        };
        handed(&whole, &mut part);
        let grade = part.root.hint("cad", "accuracy").and_then(Value::text);
        assert_eq!(grade, Some("7"), "{name}");
    }
}

#[test]
fn child_sheet_inherits_parent_defaults_and_respects_overrides() {
    let text = "arc 0.1.0\n\npart plate {\n  material = \"C45\"\n  body = block { length = 40 mm, width = 20 mm, height = 5 mm }\n}\n\npart custom {\n  material = \"C45\"\n  cad = { roughness = \"Ra 3.2\" }\n  body = block { length = 40 mm, width = 20 mm, height = 5 mm }\n}\n\npart asm {\n  cad = { standard = \"DIN\", language = \"vi\", general = \"ISO 2768-mK\", roughness = \"Ra 6.3\", sheets = [{ of = \"overridden\", general = \"ISO 2768-fH\" }] }\n  plain = plate {}\n  own = custom {}\n  overridden = plate {}\n  join own on plain.body.top\n  join overridden on own.body.top\n}\n";
    let whole = read(text);

    let mut plain = whole.part("plain").expect("plain child");
    handed(&whole, &mut plain);
    assert_eq!(
        plain.root.hint("cad", "standard").and_then(Value::text),
        Some("DIN")
    );
    assert_eq!(
        plain.root.hint("cad", "language").and_then(Value::text),
        Some("vi")
    );
    assert_eq!(
        plain.root.hint("cad", "general").and_then(Value::text),
        Some("ISO 2768-mK")
    );
    assert_eq!(
        plain.root.hint("cad", "roughness").and_then(Value::text),
        Some("Ra 6.3")
    );
    assert!(crate::sheet::whole::gaps(&plain, &[]).is_empty());

    let mut own = whole.part("own").expect("own child");
    handed(&whole, &mut own);
    assert_eq!(
        own.root.hint("cad", "standard").and_then(Value::text),
        Some("DIN")
    );
    assert_eq!(
        own.root.hint("cad", "language").and_then(Value::text),
        Some("vi")
    );
    assert_eq!(
        own.root.hint("cad", "general").and_then(Value::text),
        Some("ISO 2768-mK")
    );
    assert_eq!(
        own.root.hint("cad", "roughness").and_then(Value::text),
        Some("Ra 3.2")
    );
    assert!(crate::sheet::whole::gaps(&own, &[]).is_empty());

    let mut overridden = whole.part("overridden").expect("overridden child");
    handed(&whole, &mut overridden);
    assert_eq!(
        overridden.root.hint("cad", "general").and_then(Value::text),
        Some("ISO 2768-fH")
    );
    assert_eq!(
        overridden
            .root
            .hint("cad", "roughness")
            .and_then(Value::text),
        Some("Ra 6.3")
    );
    assert!(crate::sheet::whole::gaps(&overridden, &[]).is_empty());
}

#[test]
fn sheets_aliases_part_treatment_number_and_warns_on_unknown_keys() {
    let text = "arc 0.1.0\n\npart plate {\n  material = \"C45\"\n  body = block { length = 40 mm, width = 20 mm, height = 5 mm }\n}\n\npart asm {\n  cad = {\n    sheets = [\n      { part = \"plate_one\", number = \"PA7-CT-06\", accuracy = \"8\", treatment = \"Quenched 280 HB\" }\n    ]\n  }\n  plate_one = plate {}\n}\n";
    let whole = read(text);
    assert!(super::unknown_keys(&whole.root).is_empty());
    let mut part = whole.part("plate_one").expect("plate_one child");
    handed(&whole, &mut part);
    assert_eq!(title(&part), Some("PA7-CT-06"));
    assert_eq!(
        part.root.hint("cad", "accuracy").and_then(Value::text),
        Some("8")
    );
    assert_eq!(
        part.root.hint("cad", "heat").and_then(Value::text),
        Some("Quenched 280 HB")
    );

    let bad = "arc 0.1.0\n\npart plate {\n  material = \"C45\"\n  body = block { length = 40 mm, width = 20 mm, height = 5 mm }\n}\n\npart asm {\n  cad = { sheets = [{ of = \"plate_one\", bogus_key = \"x\" }] }\n  plate_one = plate {}\n  plate_two = plate {}\n  join plate_two on plate_one.body.top\n}\n";
    let bad_whole = read(bad);
    let bad_bodies = arc_design::bodies(&bad_whole.root).expect("bad bodies");
    let gaps = crate::sheet::whole::gaps(&bad_whole, &bad_bodies);
    assert!(
        gaps.iter()
            .any(|g| g.what.contains("unknown key `bogus_key`")),
        "{gaps:?}"
    );
    let missing = "arc 0.1.0\n\npart plate {\n  material = \"C45\"\n  body = block { length = 40 mm, width = 20 mm, height = 5 mm }\n}\n\npart asm {\n  cad = { sheets = [{ accuracy = \"8\" }] }\n  plate_one = plate {}\n  plate_two = plate {}\n  join plate_two on plate_one.body.top\n}\n";
    let missing_whole = read(missing);
    let missing_bodies = arc_design::bodies(&missing_whole.root).expect("missing bodies");
    let gaps = crate::sheet::whole::gaps(&missing_whole, &missing_bodies);
    assert!(
        gaps.iter().any(|g| g.what.contains("missing `of`")),
        "{gaps:?}"
    );
}

#[test]
fn sheets_duplicate_aliases_emit_gap_diagnostics() {
    let dup_of = "arc 0.1.0\n\npart plate {\n  material = \"C45\"\n  body = block { length = 40 mm, width = 20 mm, height = 5 mm }\n}\n\npart asm {\n  cad = { sheets = [{ of = \"plate_one\", part = \"plate_two\" }] }\n  plate_one = plate {}\n  plate_two = plate {}\n  join plate_two on plate_one.body.top\n}\n";
    let whole_of = read(dup_of);
    let bodies_of = arc_design::bodies(&whole_of.root).expect("bodies_of");
    let gaps_of = crate::sheet::whole::gaps(&whole_of, &bodies_of);
    assert!(
        gaps_of
            .iter()
            .any(|g| g.what.contains("both `of` and alias `part`")),
        "{gaps_of:?}"
    );

    let dup_heat = "arc 0.1.0\n\npart plate {\n  material = \"C45\"\n  body = block { length = 40 mm, width = 20 mm, height = 5 mm }\n}\n\npart asm {\n  cad = { sheets = [{ of = \"plate_one\", heat = \"240 HB\", treatment = \"280 HB\" }] }\n  plate_one = plate {}\n  plate_two = plate {}\n  join plate_two on plate_one.body.top\n}\n";
    let whole_heat = read(dup_heat);
    let bodies_heat = arc_design::bodies(&whole_heat.root).expect("bodies_heat");
    let gaps_heat = crate::sheet::whole::gaps(&whole_heat, &bodies_heat);
    assert!(
        gaps_heat
            .iter()
            .any(|g| g.what.contains("both `heat` and alias `treatment`")),
        "{gaps_heat:?}"
    );
}

#[test]
fn a_sheet_of_a_set_says_which_one_it_is() {
    let of = |part: &Design, name: &str| {
        let title = part.root.hint("cad", "title")?;
        title.field(name)?.text().map(str::to_owned)
    };
    let mut part = read(TRAIN);
    paged(&mut part, 2, 3);
    assert_eq!(of(&part, "page").as_deref(), Some("2"));
    assert_eq!(of(&part, "pages").as_deref(), Some("3"));
    assert_eq!(title(&part), Some("HG-17-07-00"));
    let own = TRAIN.replace("number = \"HG-17-07-00\"", "page = \"7\", pages = \"9\"");
    let mut part = read(&own);
    paged(&mut part, 2, 3);
    assert_eq!(of(&part, "page").as_deref(), Some("7"));
    assert_eq!(of(&part, "pages").as_deref(), Some("9"));
    let mut part = read(&TRAIN.replace("{ number = \"HG-17-07-00\" }", "false"));
    paged(&mut part, 2, 3);
    assert_eq!(of(&part, "page"), None);
}
