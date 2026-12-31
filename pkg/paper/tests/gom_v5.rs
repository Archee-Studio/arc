use arc_paper::model;

#[test]
fn circle_balloons_distribute_across_multiple_views_and_allow_bottom() {
    let src = r#"use std.mcad.shape.{block, cylinder}
use std.paper.sheet.{Cad}

part Base() {
    name = "Base"
    b = block(length: 100 mm, width: 80 mm, height: 14 mm)
}

part TowerA() {
    name = "TowerA"
    p = cylinder(view: "top", d: 18 mm, length: 42 mm)
}

part TowerB() {
    name = "TowerB"
    p = cylinder(view: "top", d: 16 mm, length: 34 mm)
}

part SideBoss() {
    name = "SideBoss"
    p = cylinder(view: "right", d: 22 mm, length: 24 mm)
}

part BackBoss() {
    name = "BackBoss"
    p = cylinder(view: "front", d: 18 mm, length: 18 mm)
}

pub part MultiBalloon() {
    name = "MultiBalloon"
    base = Base()
    ta = TowerA()
    tb = TowerB()
    sb = SideBoss()
    bb = BackBoss()
    join ta on base.b { left = 25 mm, front = 40 mm, bottom = 14 mm }
    join tb on base.b { left = 75 mm, front = 40 mm, bottom = 14 mm }
    join sb on base.b { left = 100 mm, front = 40 mm, bottom = 14 mm }
    join bb on base.b { left = 50 mm, front = 80 mm, bottom = 14 mm }
    cad = Cad {
        sheet: "A3"
        scale: 1
        standard: "DIN"
        numbers: "circle"
        views: ["front", "top", "left", "back"]
    }
}
"#;
    let drawn = model("multi_balloon.arcl", &|_| Some(src.to_owned())).map(|m| m.draw());
    assert!(drawn.is_ok(), "{:?}", drawn.err());
    let Ok(drawing) = drawn else { return };
    let svg = drawing.svg();
    let circles = svg.matches("A4.0000 4.0000 0 0 0").count();
    assert!(
        circles >= 8,
        "expected >= 8 circular balloon half-arcs across views, got {circles}"
    );
    assert!(!svg.contains("NaN"));
}

#[test]
fn din_bolt_circle_emits_symmetric_crosses_and_continuous_cut_trace() {
    let src = r#"use std.mcad.shape.{block, cylinder}
use std.paper.sheet.{Cad}

part Hub() {
    name = "Hub"
    material = "Cast Iron"
    body = cylinder(view: "top", d: 54 mm, length: 30 mm)
}

part Screw() {
    name = "Screw"
    material = "Steel"
    s = cylinder(view: "top", d: 6 mm, length: 12 mm)
    cad = Cad { dims: false }
}

pub part FlangeTrace() {
    name = "FlangeTrace"
    material = "Multi-material"
    base = block(length: 120 mm, width: 120 mm, height: 10 mm)
    hub = Hub()
    s1 = Screw()
    s2 = Screw()
    s3 = Screw()
    s4 = Screw()
    join hub on base.top { centred = true, lift = 0 mm }
    join s1 on base.top { left = 82 mm, front = 60 mm, lift = 30 mm, overlap = [hub] }
    join s2 on base.top { left = 38 mm, front = 60 mm, lift = 30 mm, overlap = [hub] }
    join s3 on base.top { left = 60 mm, front = 82 mm, lift = 30 mm, overlap = [hub] }
    join s4 on base.top { left = 60 mm, front = 38 mm, lift = 30 mm, overlap = [hub] }
    cad = Cad {
        sheet: "A2"
        scale: 1
        standard: "DIN"
        numbers: "circle"
        views: ["front", "section_left", "top"]
    }
}
"#;
    let drawn = model("flange_trace.arcl", &|_| Some(src.to_owned())).map(|m| m.draw());
    assert!(drawn.is_ok(), "{:?}", drawn.err());
    let Ok(drawing) = drawn else { return };
    let svg = drawing.svg();
    let center_lines = svg
        .split("<path class=\"c\"")
        .skip(1)
        .filter(|s| s.split_once('>').is_some_and(|(tag, _)| tag.contains('L')))
        .count();
    let center_arcs = svg
        .split("<path class=\"c\"")
        .skip(1)
        .filter(|s| s.split_once('>').is_some_and(|(tag, _)| tag.contains('A')))
        .count();
    assert!(
        center_lines >= 4,
        "expected continuous centerlines and symmetric crosses on DIN sheet, got {center_lines}"
    );
    assert_eq!(
        center_arcs, 0,
        "expected zero curved polar bolt arcs on DIN sheet, got {center_arcs}"
    );
}

#[test]
fn half_section_left_and_right_render_cleanly() {
    let src = r#"use std.mcad.shape.{block, cylinder}
use std.paper.{Paper, View}

pub part HalfLeft() {
    name = "HalfLeft"
    material = "Cast Iron"
    base = block(length: 80 mm, width: 60 mm, height: 20 mm)
    bore = cut(cylinder(view: "top", d: 28 mm, length: 24 mm))
    join bore in base { centred = true, lift = -2 mm }
    paper = Paper {
        size: "A3"
        views: [
            View { from: "front" }
            View { from: "left", cut: "half" }
            View { from: "right", cut: "half" }
        ]
    }
}
"#;
    let drawn = model("half_left.arcl", &|_| Some(src.to_owned())).map(|m| m.draw());
    assert!(drawn.is_ok(), "{:?}", drawn.err());
    let Ok(drawing) = drawn else { return };
    let svg = drawing.svg();
    assert!(
        drawing.notes.iter().all(|n| !n.contains("cannot be cut")),
        "{:?}",
        drawing.notes
    );
    assert!(
        svg.contains("<pattern "),
        "expected cross-hatch patterns on half_left/half_right"
    );
}

#[test]
fn iso_cutaway_and_explode_render_with_rich_material_palette() {
    let make = |mode: &str| {
        format!(
            r#"use std.mcad.shape.{{block, cylinder, tube}}
use std.paper.sheet.{{Cad, Open}}

part Housing() {{
    name = "Housing"
    material = "Cast Iron (Green Enamel)"
    body = tube(d: 70 mm, bore: 42 mm, length: 48 mm)
}}

part Piston() {{
    name = "Piston"
    material = "Copper"
    body = cylinder(view: "right", d: 38 mm, length: 30 mm)
}}

part Crank() {{
    name = "Crank"
    material = "Brass"
    body = block(length: 12 mm, width: 32 mm, height: 32 mm)
}}

pub part Engine() {{
    name = "Engine"
    housing = Housing()
    piston = Piston()
    crank = Crank()
    join piston on housing {{ left = 10 mm, front = 0 mm, bottom = 0 mm, overlap = [housing] }}
    join crank on housing {{ left = 26 mm, front = 0 mm, bottom = 0 mm, overlap = [housing, piston] }}
    cad = Cad {{
        sheet: "A3"
        scale: 1
        standard: "DIN"
        views: ["front", "iso"]
        open: [Open {{ of: "housing", view: "iso", mode: "{mode}" }}]
    }}
}}
"#
        )
    };
    for mode in ["section", "explode"] {
        let drawn = model(&format!("eng_{mode}.arcl"), &|_| Some(make(mode))).map(|m| m.draw());
        assert!(drawn.is_ok(), "{mode}: {:?}", drawn.err());
        let Ok(drawing) = drawn else { return };
        let svg = drawing.svg();
        assert!(!svg.contains("NaN"), "{mode}: SVG contains NaN");
        assert!(
            drawing.notes.iter().all(|n| !n.contains("knows no")),
            "{mode}: {:?}",
            drawing.notes
        );
        assert!(
            svg.contains("fill=\"#"),
            "{mode}: expected shaded material colors in ISO"
        );
    }
}

#[test]
fn repeat_dim_and_assembly_vertical_chain_appear_on_din_sheet() {
    let src = r#"use std.mcad.shape.{block, cylinder}
use std.paper.sheet.{Cad, Dim}

part Base() {
    name = "Base"
    material = "Cast Iron"
    b = block(length: 100 mm, width: 80 mm, height: 120 mm)
}

part ShaftLow() {
    name = "ShaftLow"
    material = "Steel"
    s = cylinder(view: "front", d: 18 mm, length: 90 mm)
}

part ShaftHigh() {
    name = "ShaftHigh"
    material = "Steel"
    s = cylinder(view: "front", d: 16 mm, length: 90 mm)
}

pub part StackedAxes() {
    name = "StackedAxes"
    base = Base()
    s1 = ShaftLow()
    s2 = ShaftHigh()
    join s1 on base.b { left = 50 mm, front = 0 mm, bottom = 36 mm, overlap = [base] }
    join s2 on base.b { left = 50 mm, front = 0 mm, bottom = 84 mm, overlap = [base] }
    cad = Cad {
        sheet: "A3"
        scale: 1
        standard: "DIN"
        views: ["front", "top", "back"]
        dims: [
            Dim { view: "top", label: "100", side: "below" }
            Dim { view: "back", label: "120", side: "right" }
        ]
    }
}
"#;
    let drawn = model("stacked_axes.arcl", &|_| Some(src.to_owned())).map(|m| m.draw());
    assert!(drawn.is_ok(), "{:?}", drawn.err());
    let Ok(drawing) = drawn else { return };
    let svg = drawing.svg();
    let hundred = svg.matches(">100<").count();
    let one_twenty = svg.matches(">120<").count();
    assert!(hundred >= 1, "expected 100 overall dim repeated onto top view");
    assert!(one_twenty >= 1, "expected 120 overall dim repeated onto back view");
    assert!(!svg.contains("NaN"));
}

#[test]
fn per_view_turn_rolls_only_target_view_basis() {
    let src = r#"use std.mcad.shape.{block}
use std.paper.sheet.{Cad}

pub part TurnDemo() {
    name = "TurnDemo"
    material = "Steel"
    b = block(length: 80 mm, width: 30 mm, height: 20 mm)
    cad = Cad {
        sheet: "A3"
        scale: 1
        standard: "DIN"
        views: ["front", "top"]
        turn: ["top:90"]
    }
}
"#;
    let drawn = model("turn_demo.arcl", &|_| Some(src.to_owned())).map(|m| m.draw());
    assert!(drawn.is_ok(), "{:?}", drawn.err());
    let Ok(drawing) = drawn else { return };
    let svg = drawing.svg();
    assert!(!svg.contains("NaN"));
    let plain_src = src.replace("turn: [\"top:90\"]", "");
    let plain = model("turn_plain.arcl", &|_| Some(plain_src.clone()))
        .map(|m| m.draw().svg())
        .unwrap_or_default();
    assert_ne!(svg, plain, "expected turn: [\"top:90\"] to roll the top view");
}

#[test]
fn whole_and_hatch_false_pin_stays_unhatched_in_assembly_section() {
    let src = r#"use std.mcad.shape.{block, cylinder}
use std.paper.sheet.{Cad}

part Housing() {
    name = "Housing"
    material = "Cast Iron"
    b = block(length: 60 mm, width: 40 mm, height: 40 mm)
}

part PistonPin() {
    name = "PistonPin"
    material = "Steel"
    p = cylinder(view: "front", d: 10 mm, length: 44 mm)
    cad = Cad { whole: true, hatch: false }
}

pub part PinAsm() {
    name = "PinAsm"
    h = Housing()
    pin = PistonPin()
    join pin on h.b { left = 30 mm, front = 0 mm, bottom = 20 mm, overlap = [h] }
    cad = Cad {
        sheet: "A3"
        scale: 1
        standard: "DIN"
        views: ["front", "section_left"]
    }
}
"#;
    let drawn = model("pin_asm.arcl", &|_| Some(src.to_owned())).map(|m| m.draw());
    assert!(drawn.is_ok(), "{:?}", drawn.err());
    let Ok(drawing) = drawn else { return };
    let svg = drawing.svg();
    let patterns = svg.matches("<pattern ").count();
    assert_eq!(
        patterns, 1,
        "expected only Housing hatched while PistonPin (whole: true, hatch: false) stays unhatched, got {patterns}"
    );
}
