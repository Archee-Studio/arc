use std::fs;

use arc_paper::{PaperError, drawable, model};

const KIT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../std/kits/gearbox/");

const FLANGE: &str = "use std.mcad.shape.{cylinder, tube}

use std.paper.sheet.{Cad}

pub part Flange(outer: Length = 120 mm, bore: Length = 40 mm) {
    require outer > bore && bore > 10 mm, \"the bore leaves a wall\"
    disc = tube(d: outer, bore: bore, length: 18 mm)
    bolt_hole = cut(cylinder(d: 11 mm, length: 18 mm))
    join bolt_hole on disc { across = 40 mm, count = 6 }
    cad = Cad { sheet: \"A3\", standard: \"TCVN\", language: \"en\" }
}
";

fn text(source: &str) -> Result<String, PaperError> {
    let read = |_: &str| Some(source.to_owned());
    let bytes = model("flange.arcl", &read)?.draw().dxf()?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn gear(swap: (&str, &str)) -> Result<String, PaperError> {
    let read = |file: &str| {
        let source = fs::read_to_string(format!("{KIT}{file}")).ok()?;
        Some(source.replacen(swap.0, swap.1, 1))
    };
    let bytes = model("golden_gear.arcl", &read)?.draw().dxf()?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

#[test]
fn sheet_carries_the_sizes_of_the_source() {
    let sheet = text(FLANGE).unwrap_or_default();
    assert!(sheet.contains("%%c120") && sheet.contains("6x"));
    let wider = text(&FLANGE.replace("120 mm", "134 mm")).unwrap_or_default();
    assert!(wider.contains("%%c134") && !sheet.contains("%%c134"));
}

#[test]
fn broken_rule_names_the_source_line() {
    let said = text(&FLANGE.replace("bore: Length = 40 mm", "bore: Length = 8 mm")).err();
    let said = said.map(|err| err.to_string()).unwrap_or_default();
    assert!(
        said.contains("flange.arcl:6") && said.contains("the bore leaves a wall"),
        "{said}"
    );
}

#[test]
fn unknown_member_is_refused_with_its_line() {
    let source = FLANGE.replace("    cad =", "    x: Length\n    cad =");
    let said = text(&source)
        .err()
        .map(|err| err.to_string())
        .unwrap_or_default();
    assert!(said.contains("flange.arcl:10"), "{said}");
}

#[test]
fn design_without_a_solid_is_refused() {
    let source =
        "pub part Note(d: Length = 40 mm) {\n    require d > 1 mm, \"size\"\n}\n";
    assert!(!drawable(source));
    assert!(matches!(
        text(source),
        Err(PaperError::Machine(_))
    ));
}

#[test]
fn gear_sheet_follows_its_teeth() {
    let sheet = gear(("", "")).unwrap_or_default();
    for word in ["479,02", "489,02", "109 kg", "Number of teeth"] {
        assert!(sheet.contains(word), "{word}");
    }
    let said = gear(("gear_teeth: 92", "gear_teeth: 90")).err();
    let said = said.map(|err| err.to_string()).unwrap_or_default();
    assert!(
        said.contains("do not add up to the centre distance"),
        "{said}"
    );
}

#[test]
fn empty_teeth_are_computed() {
    let given = "pinion_teeth: 29, gear_teeth: 92, helix: 16.2 deg, ";
    let sheet = gear((given, "")).unwrap_or_default();
    assert!(sheet.contains("477,58") && !sheet.contains("479,02"));
}

#[test]
fn missing_choice_is_named() {
    let said = gear((" module: 5 mm,", "")).err();
    let said = said.map(|err| err.to_string()).unwrap_or_default();
    assert!(said.contains("needs `module`"), "{said}");
}

#[test]
fn second_duty_builds_a_different_gearbox() {
    let read = |file: &str| fs::read_to_string(format!("{KIT}{file}")).ok();
    let drawn = model("second_duty.arcl", &read).map(|model| model.draw());
    assert!(drawn.is_ok(), "second_duty: {:?}", drawn.err());
    if let Ok(drawing) = drawn {
        let svg = drawing.svg();
        assert!(svg.contains("<svg") && svg.len() > 10_000, "empty svg");
        assert!(svg.contains("1450"), "missing second duty motor speed");
        assert!(svg.contains("5,65"), "missing second duty motor power");
    }
}

#[test]
fn a_part_is_found_by_its_path_and_not_by_the_parts_list() {
    let read = |file: &str| fs::read_to_string(format!("{KIT}{file}")).ok();
    let drawing = model("golden.arcl", &read).map(arc_paper::Model::draw);
    let region = |name: &str| drawing.as_ref().ok().and_then(|sheet| sheet.region(name));
    let wide = region("mid.pinion").map_or(0.0, |own| own.bbox_mm.2 - own.bbox_mm.0);
    assert!(wide > 20.0 && wide < 400.0, "{wide}");
    assert!(region("pinion.mid").is_none());
}

#[test]
fn a_view_too_large_for_its_sheet_is_drawn_smaller() {
    let wide = FLANGE
        .replace("outer: Length = 120 mm", "outer: Length = 600 mm")
        .replace("sheet: \"A3\"", "sheet: \"A4\", scale: 1");
    let read = |_: &str| Some(wide.clone());
    let drawing = model("flange.arcl", &read).map(arc_paper::Model::draw);
    let notes = drawing.as_ref().map(|sheet| sheet.notes.join("\n")).unwrap_or_default();
    assert!(notes.contains("1:1 does not fit the A4"), "{notes}");
    assert!(drawing.is_ok_and(|sheet| sheet.faults().is_empty()));
}

const LAP: &str = r#"use std.mcad.shape.{tube}

part Hub() {
    body = tube(d: 90 mm, bore: 40 mm, length: 49 mm)
    lip = tube(d: 90 mm, bore: 40 mm, length: 1 mm)
    join lip on body.end
}

part Collar() {
    body = tube(d: 60 mm, bore: 40 mm, length: 30 mm)
}

pub part Lap() {
    hub = Hub()
    collar = Collar()
    join collar.start on hub.body.end
}
"#;

#[test]
fn two_parts_that_run_into_each_other_are_named() {
    let read = |_: &str| Some(LAP.to_owned());
    let drawing = model("lap.arcl", &read).map(arc_paper::Model::draw);
    let notes = drawing.map(|sheet| sheet.notes).unwrap_or_default();
    let told = "lap.hub and lap.collar run into each other";
    assert!(notes.iter().any(|note| note == told), "{notes:?}");
}
