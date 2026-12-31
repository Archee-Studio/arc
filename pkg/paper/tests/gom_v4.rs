use arc_paper::model;

#[test]
fn sections_at_projects_background_and_names_both_cuts() {
    let src = r#"use std.mcad.shape.{block, cylinder}
use std.paper.sheet.{Cad}

part StandLeg() {
    name = "StandLeg"
    material = "Steel"
    leg = block(length: 12 mm, width: 20 mm, height: 60 mm)
}

part Rotor() {
    name = "Rotor"
    material = "Aluminum-6061"
    hub = cylinder(view: "right", d: 36 mm, length: 40 mm)
}

pub part Rig() {
    name = "Rig"
    material = "Multi-material"
    base = block(length: 120 mm, width: 80 mm, height: 10 mm)
    leg = StandLeg()
    rotor = Rotor()
    join leg on base.top { left = 20 mm, front = 30 mm, lift = 0 mm }
    join rotor on base.top { left = 52 mm, front = 40 mm, lift = 60 mm }
    cad = Cad {
        sheet: "A3"
        scale: 1
        standard: "DIN"
        views: ["section_front", "top"]
        sections: [72 mm]
    }
}
"#;
    let drawn = model("rig.arcl", &|_| Some(src.to_owned())).map(|m| m.draw());
    assert!(drawn.is_ok(), "{:?}", drawn.err());
    let Ok(drawing) = drawn else { return };
    let svg = drawing.svg();
    assert!(
        svg.contains(">A-A ( 1 : 1 )<"),
        "expected A-A ( 1 : 1 ) title for sections: [72 mm]"
    );
    assert!(
        svg.contains(">B-B ( 1 : 1 )<"),
        "expected B-B ( 1 : 1 ) title for section_front when sections is present"
    );
    assert!(svg.contains(">B<"), "expected B cutting-plane arrows on top view");
    assert!(
        svg.matches("<path class=\"o\"").count() >= 6,
        "expected background StandLeg outlines projected in A-A section"
    );
}

#[test]
fn title_plain_draws_iso_projection_symbol_inside_block() {
    let src = r#"use std.mcad.shape.{block}
use std.paper.sheet.{Cad, Title}

pub part Sym() {
    name = "Sym"
    material = "Steel"
    b = block(length: 60 mm, width: 40 mm, height: 20 mm)
    cad = Cad {
        sheet: "A3"
        scale: 1
        standard: "DIN"
        views: ["front", "top"]
        title: Title {
            project: "Demo"
            name: "Demo Part"
            number: "0001"
            drawn: "A. Engineer"
            approved: "B. Lead"
            organisation: "Archee Studio"
        }
    }
}
"#;
    let drawn = model("sym.arcl", &|_| Some(src.to_owned())).map(|m| m.draw().svg());
    assert!(drawn.is_ok(), "{:?}", drawn.err());
    let svg = drawn.unwrap_or_default();
    assert!(svg.contains("APPROVED"), "expected APPROVED header in title block");
    assert!(svg.contains("B. Lead"), "expected approved value in title block");
    let rings = svg.matches("A3.5000 3.5000 0 0 0").count();
    assert!(
        rings >= 2,
        "expected ISO projection concentric outer circle (2 half-arcs) inside title block, got {rings}"
    );
    let floating = svg.matches("A4.0000 4.0000 0 0 0").count();
    assert_eq!(
        floating, 0,
        "expected no duplicate floating projection symbol outside title block"
    );
}

#[test]
fn eight_bolt_circle_does_not_spam_chord_dimensions() {
    let src = r#"use std.mcad.shape.{block, cylinder}
use std.paper.sheet.{Cad, Style}

part Hub() {
    name = "Hub"
    material = "Cast Iron"
    body = cylinder(view: "top", d: 54 mm, length: 30 mm)
}

part Screw() {
    name = "Screw"
    material = "Steel"
    s = cylinder(view: "top", d: 4 mm, length: 12 mm)
    cad = Cad { dims: false }
}

pub part Flange() {
    name = "Flange"
    material = "Multi-material"
    base = block(length: 120 mm, width: 120 mm, height: 10 mm)
    hub = Hub()
    s1 = Screw()
    s2 = Screw()
    s3 = Screw()
    s4 = Screw()
    s5 = Screw()
    s6 = Screw()
    s7 = Screw()
    s8 = Screw()
    join hub on base.top { centred = true, lift = 0 mm }
    join s1 on base.top { left = 82 mm, front = 60 mm, lift = 30 mm, overlap = [hub] }
    join s2 on base.top { left = 38 mm, front = 60 mm, lift = 30 mm, overlap = [hub] }
    join s3 on base.top { left = 60 mm, front = 82 mm, lift = 30 mm, overlap = [hub] }
    join s4 on base.top { left = 60 mm, front = 38 mm, lift = 30 mm, overlap = [hub] }
    join s5 on base.top { left = 75.556 mm, front = 75.556 mm, lift = 30 mm, overlap = [hub] }
    join s6 on base.top { left = 44.444 mm, front = 75.556 mm, lift = 30 mm, overlap = [hub] }
    join s7 on base.top { left = 75.556 mm, front = 44.444 mm, lift = 30 mm, overlap = [hub] }
    join s8 on base.top { left = 44.444 mm, front = 44.444 mm, lift = 30 mm, overlap = [hub] }
    cad = Cad {
        sheet: "A2"
        scale: 1
        standard: "DIN"
        style: Style { comma: true }
        views: ["front", "top"]
    }
}
"#;
    let drawn = model("flange.arcl", &|_| Some(src.to_owned())).map(|m| m.draw().svg());
    assert!(drawn.is_ok(), "{:?}", drawn.err());
    let svg = drawn.unwrap_or_default();
    let chords = svg.matches(">16,84<").count();
    assert!(
        chords <= 1,
        "expected at most 1 chord dim on symmetric 8-bolt circle, got {chords}"
    );
}

#[test]
fn iso2768_table_includes_ra_row_and_sits_near_bottom_beside_title() {
    let src = r#"use std.mcad.shape.{block}
use std.paper.sheet.{Cad, Title}

part ItemA() {
    name = "ItemA"
    b = block(length: 20 mm, width: 20 mm, height: 10 mm)
}

part ItemB() {
    name = "ItemB"
    b = block(length: 20 mm, width: 20 mm, height: 10 mm)
}

part ItemC() {
    name = "ItemC"
    b = block(length: 20 mm, width: 20 mm, height: 10 mm)
}

pub part IsoSheet() {
    name = "IsoSheet"
    material = "Steel"
    a = ItemA()
    b = ItemB()
    c = ItemC()
    join b on a.b { left = 30 mm, front = 0 mm, bottom = 0 mm }
    join c on a.b { left = 60 mm, front = 0 mm, bottom = 0 mm }
    cad = Cad {
        sheet: "A2"
        scale: 1
        standard: "ISO"
        iso2768: "m"
        views: ["front"]
        title: Title {
            project: "ISO Demo"
            name: "ISO Sheet"
            number: "001"
        }
    }
}
"#;
    let drawn = model("iso_sheet.arcl", &|_| Some(src.to_owned())).map(|m| m.draw().svg());
    assert!(drawn.is_ok(), "{:?}", drawn.err());
    let svg = drawn.unwrap_or_default();
    assert!(svg.contains(">ISO 2768-m<"));
    assert!(svg.contains(">ISO 1302 Ra<"));
    let y_of = |needle: &str| -> Option<f64> {
        let pos = svg.find(needle)?;
        let head = svg.get(..pos)?;
        let y_start = head.rfind(" y=\"")? + 4;
        let y_rest = head.get(y_start..)?;
        let y_end = y_rest.find('"')?;
        y_rest.get(..y_end)?.parse::<f64>().ok()
    };
    let iso_y = y_of(">ISO 2768-m<");
    assert!(
        iso_y.is_some_and(|y| y > 300.0),
        "expected ISO 2768-m table near bottom of A2 sheet (420mm tall), got y={iso_y:?}"
    );
}

#[test]
fn cad_lines_etch_draws_strokes_on_visible_face() {
    let src = r#"use std.mcad.shape.{block}
use std.paper.sheet.{Cad, Etch}

pub part Plaque() {
    name = "Plaque"
    material = "Brass, Soft Yellow"
    plate = block(length: 6 mm, width: 50 mm, height: 20 mm)
    cad = Cad {
        sheet: "A4"
        scale: 1
        views: ["left"]
        lines: [
            Etch {
                outline: [[-10, -4], [10, -4], [10, 4], [-10, 4]] mm
                thin: true
            }
        ]
    }
}
"#;
    let drawn = model("plaque.arcl", &|_| Some(src.to_owned())).map(|m| m.draw());
    assert!(drawn.is_ok(), "{:?}", drawn.err());
    let Ok(drawing) = drawn else { return };
    assert!(
        drawing.notes.iter().all(|n| !n.contains("left out")),
        "{:?}",
        drawing.notes
    );
}
