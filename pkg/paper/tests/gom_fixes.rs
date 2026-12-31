use arc_paper::{model, parts_list};

const SUB_SECTION: &str = r#"use std.mcad.shape.{block, cylinder, tube}
use std.paper.{Paper, View}

part SubUnit() {
    name = "Pump"
    material = "Aluminum-6061"
    housing = tube(d: 60 mm, bore: 28 mm, length: 40 mm)
    shaft = cylinder(d: 14 mm, length: 50 mm)
    join shaft on housing.start { centred = true, lift = -5 mm }
}

pub part Machine() {
    name = "Machine"
    material = "Multi-material"
    base = block(length: 140 mm, width: 80 mm, height: 16 mm)
    pump = SubUnit()
    join pump on base.top { left = 90 mm, front = 10 mm, lift = 30 mm }
    paper = Paper {
        size: "A3"
        views: [
            View { from: "front" }
            View { from: "right", of: "pump", cut: ["axis"] }
            View { from: "left", cut: ["axis"] }
        ]
    }
}
"#;

#[test]
fn subpart_right_and_left_axis_sections_render_strokes_and_hatches() {
    let drawn = model("machine.arcl", &|_| Some(SUB_SECTION.to_owned())).map(|m| m.draw());
    assert!(drawn.is_ok(), "{:?}", drawn.err());
    let Ok(drawing) = drawn else { return };
    let svg = drawing.svg();
    assert!(svg.contains("<pattern "), "expected cross-hatch patterns in SVG");
    assert!(svg.contains("Pump"), "expected sub-assembly section title");
    assert!(
        drawing.notes.iter().all(|n| !n.contains("cannot be cut")),
        "{:?}",
        drawing.notes
    );
    assert!(
        drawing.notes.iter().all(|n| !n.contains("is not drawn")),
        "{:?}",
        drawing.notes
    );
}

#[test]
fn explicit_parts_list_suppresses_duplicate_auto_bom() {
    let src = r#"use std.mcad.shape.{block, cylinder}
use std.paper.sheet.{Cad, Table}

pub part Pair() {
    name = "Pair"
    base = block(length: 60 mm, width: 40 mm, height: 10 mm)
    pin = cylinder(d: 10 mm, length: 25 mm)
    join pin on base.top { left = 25 mm, front = 15 mm }
    cad = Cad {
        sheet: "A3"
        views: ["front"]
        tables: [
            Table {
                title: "PARTS LIST"
                widths: [20, 40] mm
                rows: [["1", "Custom Base"], ["2", "Custom Pin"]]
            }
        ]
    }
}
"#;
    let drawn = model("pair.arcl", &|_| Some(src.to_owned())).map(|m| m.draw().svg());
    assert!(drawn.is_ok(), "{:?}", drawn.err());
    let svg = drawn.unwrap_or_default();
    assert!(svg.contains("PARTS LIST"));
    assert!(svg.contains("Custom Base"));
    assert!(!svg.contains(">QTY<"), "auto-BOM header should be suppressed");
    assert!(
        !svg.contains(">NAME<"),
        "auto-BOM NAME header should be suppressed"
    );
}

#[test]
fn notes_do_not_double_number_prefixed_lines() {
    let src = r#"use std.mcad.shape.{block}
use std.paper.sheet.{Cad}

pub part Noted() {
    name = "Noted"
    body = block(length: 40 mm, width: 20 mm, height: 10 mm)
    cad = Cad {
        sheet: "A4"
        views: ["front"]
        notes: [
            "1. First rule."
            "2. Second rule."
            "Third rule."
        ]
    }
}
"#;
    let drawn = model("noted.arcl", &|_| Some(src.to_owned())).map(|m| m.draw().svg());
    assert!(drawn.is_ok(), "{:?}", drawn.err());
    let svg = drawn.unwrap_or_default();
    assert!(svg.contains("1. First rule."));
    assert!(!svg.contains("1. 1. First rule."));
    assert!(svg.contains("2. Second rule."));
    assert!(!svg.contains("2. 2. Second rule."));
    assert!(svg.contains("3. Third rule."));
}

#[test]
fn multi_material_mass_rollup_uses_per_part_material_density() {
    let asm = |part_mat: &str| {
        format!(
            r#"use std.mcad.shape.{{block}}
use std.paper.sheet.{{Cad, Title}}

part A() {{
    name = "A"
    material = "Aluminum-6061"
    body = block(length: 100 mm, width: 100 mm, height: 100 mm)
}}

part B() {{
    name = "B"
    material = "{part_mat}"
    body = block(length: 100 mm, width: 100 mm, height: 100 mm)
}}

pub part Multi() {{
    name = "Multi"
    density = 2700 kg/m^3
    a = A()
    b = B()
    join b on a.top {{ left = 0 mm, front = 0 mm }}
    cad = Cad {{
        sheet: "A3"
        standard: "ISO"
        views: ["front"]
        title: Title {{ name: "Multi", number: "01" }}
    }}
}}
"#
        )
    };
    let same = model("multi.arcl", &|_| Some(asm("Aluminum-6061")))
        .map(|m| m.draw().svg())
        .unwrap_or_default();
    let mixed = model("multi.arcl", &|_| Some(asm("Steel")))
        .map(|m| m.draw().svg())
        .unwrap_or_default();
    assert!(same.contains("5.4 kg"), "expected 5.4 kg for 2x Al-6061");
    assert!(mixed.contains("10.6 kg"), "expected 10.6 kg for Al-6061 + Steel");
}

#[test]
fn bom_rows_dedup_repeated_thread_size_suffix() {
    let src = r#"use std.mcad.fasteners.bolt.{bolt}
use std.mcad.shape.{block}

pub part Fastened() {
    name = "Fastened"
    base = block(length: 50 mm, width: 40 mm, height: 10 mm)
    s1 = bolt(size: .M3, length: 6 mm, title: "DIN 912 - M3 x 8 Cylinder Head Cap Screw", metal: "Steel")
    s2 = bolt(size: .M6, length: 20 mm, metal: "Steel")
    join s1 on base.top { left = 10 mm, front = 10 mm }
    join s2 on base.top { left = 30 mm, front = 10 mm }
}
"#;
    let built = arc_machine::machine("fastened.arcl", &|_| Some(src.to_owned()), None);
    assert!(built.is_ok(), "{:?}", built.err());
    let Ok(m) = built else { return };
    let bom = parts_list(&m);
    assert!(
        bom.iter()
            .any(|row| row.name == "DIN 912 - M3 x 8 Cylinder Head Cap Screw"),
        "{bom:?}"
    );
    assert!(
        bom.iter().any(|row| row.name == "Bolt M6 x 20"),
        "{bom:?}"
    );
}

#[test]
fn single_section_left_keeps_title_and_trace_with_multiple_axles() {
    let src = r#"use std.mcad.shape.{block, cylinder}
use std.paper.sheet.{Cad}

pub part MultiAxle() {
    name = "MultiAxle"
    material = "Steel"
    base = block(length: 80 mm, width: 60 mm, height: 12 mm)
    s1 = cylinder(view: "top", d: 10 mm, length: 50 mm)
    s2 = cylinder(view: "front", d: 10 mm, length: 60 mm)
    join s1 on base.top { centred = true, lift = 10 mm }
    join s2 on base.top { centred = true, front = 0 mm, lift = 0 mm, overlap = true }
    cad = Cad {
        sheet: "A3"
        scale: 1
        views: ["front", "section_left", "top"]
    }
}
"#;
    let drawn = model("multi_axle.arcl", &|_| Some(src.to_owned())).map(|m| m.draw().svg());
    assert!(drawn.is_ok(), "{:?}", drawn.err());
    let svg = drawn.unwrap_or_default();
    assert!(svg.contains(">A-A<"), "expected A-A section title on section_left");
    assert!(svg.contains(">A<"), "expected A cutting-plane arrows on front");
}

#[test]
fn dual_section_views_both_receive_sequential_labels_and_hosts() {
    let src = r#"use std.mcad.shape.{block, cylinder}
use std.paper.sheet.{Cad}

pub part DualCut() {
    name = "DualCut"
    material = "Steel"
    base = block(length: 80 mm, width: 60 mm, height: 20 mm)
    bore = cut(cylinder(view: "top", d: 24 mm, length: 24 mm))
    shaft = cylinder(view: "front", d: 12 mm, length: 60 mm)
    join bore in base { centred = true, lift = -2 mm }
    join shaft on base.top { centred = true, front = 0 mm, lift = 10 mm, overlap = true }
    cad = Cad {
        sheet: "A3"
        scale: 1
        views: ["section_right", "section_front", "top"]
    }
}
"#;
    let drawn = model("dual_cut.arcl", &|_| Some(src.to_owned())).map(|m| m.draw().svg());
    assert!(drawn.is_ok(), "{:?}", drawn.err());
    let svg = drawn.unwrap_or_default();
    assert!(svg.contains(">A-A<"), "expected A-A title for section_front");
    assert!(svg.contains(">B-B<"), "expected B-B title for section_right");
    assert!(svg.contains(">A<"), "expected A cutting-plane arrows");
    assert!(svg.contains(">B<"), "expected B cutting-plane arrows");
}

#[test]
fn boxed_housing_with_end_bosses_is_cut_and_hatched_on_section_left() {
    let src = r#"use std.mcad.shape.{block, cylinder}
use std.paper.sheet.{Cad}

part BoxHousing() {
    name = "Housing"
    material = "Cast Iron"
    bot_slab = block(length: 36 mm, width: 16 mm, height: 7 mm)
    top_slab = block(length: 36 mm, width: 16 mm, height: 7 mm)
    wall_l = block(length: 8 mm, width: 16 mm, height: 26 mm)
    wall_r = block(length: 8 mm, width: 16 mm, height: 26 mm)
    top_boss = cylinder(view: "top", d: 8 mm, length: 10 mm)
    bot_boss = cylinder(view: "top", d: 14 mm, length: 8 mm)
    join wall_l on bot_slab { left = 0 mm, front = 0 mm, bottom = 7 mm }
    join wall_r on bot_slab { left = 28 mm, front = 0 mm, bottom = 7 mm }
    join top_slab on bot_slab { left = 0 mm, front = 0 mm, bottom = 33 mm }
    join top_boss on top_slab { centred = true, bottom = 7 mm }
    join bot_boss on bot_slab { centred = true, bottom = -8 mm }
}

part ValveRod() {
    name = "Rod"
    material = "Brass, Soft Yellow"
    rod = cylinder(view: "top", d: 4 mm, length: 40 mm)
}

part ValveBlock() {
    name = "Valve"
    material = "Bronze, Soft Tin"
    body = block(length: 10 mm, width: 8 mm, height: 12 mm)
}

pub part ChestAsm() {
    name = "ChestAsm"
    material = "Multi-material"
    stand = block(length: 80 mm, width: 40 mm, height: 10 mm)
    chest = BoxHousing()
    rod = ValveRod()
    valve = ValveBlock()
    join chest on stand.top { centred = true, lift = 8 mm }
    join rod on stand.top { centred = true, lift = 10 mm, overlap = [chest] }
    join valve on stand.top { centred = true, lift = 22 mm, overlap = [chest, rod] }
    cad = Cad {
        sheet: "A3"
        scale: 1
        views: ["front", "section_left"]
    }
}
"#;
    let drawn = model("chest_asm.arcl", &|_| Some(src.to_owned())).map(|m| m.draw().svg());
    assert!(drawn.is_ok(), "{:?}", drawn.err());
    let svg = drawn.unwrap_or_default();
    let patterns = svg.matches("<pattern ").count();
    assert!(
        patterns >= 2,
        "expected housing and internal valve hatched on section_left, got {patterns} patterns"
    );
}

#[test]
fn engineering_polymers_and_bearing_steel_populate_title_mass() {
    let src = r#"use std.mcad.shape.{block}
use std.paper.sheet.{Cad, Title}

part Cap() {
    name = "Cap"
    material = "PVC-U"
    b = block(length: 100 mm, width: 100 mm, height: 100 mm)
}

part Gear() {
    name = "Gear"
    material = "Acetal Resin, White"
    b = block(length: 100 mm, width: 100 mm, height: 100 mm)
}

part Race() {
    name = "Race"
    material = "100Cr6"
    b = block(length: 100 mm, width: 100 mm, height: 100 mm)
}

pub part Mix() {
    name = "Mix"
    material = "Multi-material"
    c = Cap()
    g = Gear()
    r = Race()
    join g on c.b { left = 110 mm, front = 0 mm, bottom = 0 mm }
    join r on c.b { left = 220 mm, front = 0 mm, bottom = 0 mm }
    cad = Cad {
        sheet: "A3"
        standard: "ISO"
        views: ["front"]
        title: Title { name: "Mix", number: "01" }
    }
}
"#;
    let svg = model("mix.arcl", &|_| Some(src.to_owned()))
        .map(|m| m.draw().svg())
        .unwrap_or_default();
    assert!(svg.contains("10.6 kg"), "expected 10.6 kg mass in title block");
}

#[test]
fn back_orthographic_view_works_in_cad_and_paper_form() {
    let cad_src = r#"use std.mcad.shape.{block, cylinder}
use std.paper.sheet.{Cad}

pub part RearCad() {
    name = "RearCad"
    material = "Steel"
    base = block(length: 60 mm, width: 40 mm, height: 20 mm)
    lug = cylinder(view: "front", d: 14 mm, length: 12 mm)
    join lug on base { left = 23 mm, front = 40 mm, bottom = 3 mm }
    cad = Cad {
        sheet: "A3"
        scale: 1
        views: ["front", "left", "back"]
    }
}
"#;
    let drawn = model("rear_cad.arcl", &|_| Some(cad_src.to_owned())).map(|m| m.draw());
    assert!(drawn.is_ok(), "{:?}", drawn.err());
    let Ok(drawing) = drawn else { return };
    assert!(
        drawing.notes.iter().all(|n| !n.contains("no view `back`")),
        "{:?}",
        drawing.notes
    );
    let paper_src = r#"use std.mcad.shape.{block}
use std.paper.{Paper, View}

pub part RearPaper() {
    name = "RearPaper"
    material = "Steel"
    base = block(length: 60 mm, width: 40 mm, height: 20 mm)
    paper = Paper {
        size: "A3"
        views: [
            View { from: "front" }
            View { from: "back" }
        ]
    }
}
"#;
    let drawn = model("rear_paper.arcl", &|_| Some(paper_src.to_owned())).map(|m| m.draw());
    assert!(drawn.is_ok(), "{:?}", drawn.err());
    let Ok(drawing) = drawn else { return };
    assert!(
        drawing.notes.iter().all(|n| !n.contains("no side `back`")),
        "{:?}",
        drawing.notes
    );
}

#[test]
fn circle_balloons_render_circular_arcs_with_dot_leaders() {
    let src = r#"use std.mcad.shape.{block, cylinder}
use std.paper.sheet.{Cad}

part Base() {
    name = "Base"
    b = block(length: 60 mm, width: 40 mm, height: 12 mm)
}

part Pin() {
    name = "Pin"
    p = cylinder(view: "top", d: 12 mm, length: 24 mm)
}

pub part Circled() {
    name = "Circled"
    base = Base()
    pin = Pin()
    join pin on base.b { centred = true, bottom = 12 mm }
    cad = Cad {
        sheet: "A3"
        scale: 1
        numbers: "circle"
        views: ["front", "top"]
    }
}
"#;
    let drawn = model("circled.arcl", &|_| Some(src.to_owned())).map(|m| m.draw());
    assert!(drawn.is_ok(), "{:?}", drawn.err());
    let Ok(drawing) = drawn else { return };
    let svg = drawing.svg();
    assert!(
        drawing.notes.iter().all(|n| !n.contains("not ``")),
        "{:?}",
        drawing.notes
    );
    let circle_arcs = svg.matches("A4.0000 4.0000 0 0 0").count();
    assert!(
        circle_arcs >= 3,
        "expected Ø8mm circular balloon arcs (plus projection symbol), got {circle_arcs}; notes={:?}",
        drawing.notes
    );
    assert!(
        svg.contains("r=\".5\""),
        "expected dot leader marker in SVG; notes={:?}",
        drawing.notes
    );
}

#[test]
fn parts_list_supports_top_order_title_banner_and_mass_column() {
    let src = r#"use std.mcad.shape.{block}
use std.paper.sheet.{Cad, Column, Parts}

part AlBlock() {
    name = "AlBlock"
    material = "Aluminum-6061"
    b = block(length: 100 mm, width: 100 mm, height: 100 mm)
}

part StBlock() {
    name = "StBlock"
    material = "Steel"
    b = block(length: 50 mm, width: 50 mm, height: 50 mm)
}

pub part TopBom() {
    name = "TopBom"
    material = "Multi-material"
    a = AlBlock()
    s = StBlock()
    join s on a.b { left = 120 mm, front = 0 mm, bottom = 0 mm }
    cad = Cad {
        sheet: "A2"
        scale: 1
        views: ["front"]
        parts: Parts {
            title: "PARTS LIST"
            order: "top"
            row: 7 mm
            text: 2.5 mm
            columns: [
                Column { head: "NO", show: "number", width: 12 mm }
                Column { head: "NAME", show: "name", width: 45 mm }
                Column { head: "QTY", show: "count", width: 14 mm }
                Column { head: "UNIT MASS", show: "mass", width: 28 mm }
            ]
        }
    }
}
"#;
    let drawn = model("top_bom.arcl", &|_| Some(src.to_owned())).map(|m| m.draw());
    assert!(drawn.is_ok(), "{:?}", drawn.err());
    let Ok(drawing) = drawn else { return };
    let svg = drawing.svg();
    let y_of = |needle: &str| -> Option<f64> {
        let pos = svg.find(needle)?;
        let head = svg.get(..pos)?;
        let y_start = head.rfind(" y=\"")? + 4;
        let y_rest = head.get(y_start..)?;
        let y_end = y_rest.find('"')?;
        y_rest.get(..y_end)?.parse::<f64>().ok()
    };
    let title_y = y_of(">PARTS LIST<");
    let head_y = y_of(">UNIT MASS<");
    let al_y = y_of(">2.70 kg<");
    let st_y = y_of(">0.981 kg<");
    assert!(
        title_y.is_some() && head_y.is_some() && al_y.is_some() && st_y.is_some(),
        "missing PARTS LIST / MASS / computed masses in SVG: {title_y:?} {head_y:?} {al_y:?} {st_y:?}"
    );
    if let (Some(ty), Some(hy), Some(ay)) = (title_y, head_y, al_y) {
        assert!(
            ty < hy && hy < ay,
            "expected banner above headers above data rows (SVG y increases downward): ty={ty} hy={hy} ay={ay}"
        );
    }
}

#[test]
fn din_and_asme_section_titles_append_spaced_scale_suffix() {
    let make = |std_name: &str, scale: &str| {
        format!(
            r#"use std.mcad.shape.{{block, cylinder}}
use std.paper.sheet.{{Cad}}

pub part ScaledCut() {{
    name = "ScaledCut"
    material = "Steel"
    base = block(length: 80 mm, width: 60 mm, height: 20 mm)
    bore = cut(cylinder(view: "top", d: 24 mm, length: 24 mm))
    join bore in base {{ centred = true, lift = -2 mm }}
    cad = Cad {{
        sheet: "A3"
        standard: "{std_name}"
        scale: {scale}
        views: ["front", "section_left"]
    }}
}}
"#
        )
    };
    let din_svg = model("din_cut.arcl", &|_| Some(make("DIN", "0.5")))
        .map(|m| m.draw().svg())
        .unwrap_or_default();
    assert!(
        din_svg.contains(">A-A ( 1 : 2 )<"),
        "expected DIN section title with ( 1 : 2 ) suffix"
    );
    let asme_svg = model("asme_cut.arcl", &|_| Some(make("ASME", "1")))
        .map(|m| m.draw().svg())
        .unwrap_or_default();
    assert!(
        asme_svg.contains(">A-A ( 1 : 1 )<"),
        "expected ASME section title with ( 1 : 1 ) suffix"
    );
    let iso_svg = model("iso_cut.arcl", &|_| Some(make("ISO", "1")))
        .map(|m| m.draw().svg())
        .unwrap_or_default();
    assert!(
        iso_svg.contains(">A-A<") && !iso_svg.contains(">A-A ("),
        "expected ISO section title to remain plain A-A"
    );
}

#[test]
fn whole_rods_along_any_axis_stay_unhatched_in_parallel_sections() {
    let src = r#"use std.mcad.shape.{block, cylinder}
use std.paper.sheet.{Cad}

part RodZ() {
    name = "RodZ"
    material = "Steel"
    rod = cylinder(view: "top", d: 6 mm, length: 40 mm)
    cad = Cad { whole: true }
}

part RodX() {
    name = "RodX"
    material = "Steel"
    rod = cylinder(view: "right", d: 6 mm, length: 40 mm)
    cad = Cad { whole: true }
}

part RodY() {
    name = "RodY"
    material = "Steel"
    rod = cylinder(view: "front", d: 6 mm, length: 40 mm)
    cad = Cad { whole: true }
}

pub part ThreeRods() {
    name = "ThreeRods"
    material = "Multi-material"
    base = block(length: 80 mm, width: 60 mm, height: 10 mm)
    rz = RodZ()
    rx = RodX()
    ry = RodY()
    join rz on base.top { centred = true, lift = 0 mm }
    join rx on base.top { centred = true, lift = 20 mm, overlap = [rz] }
    join ry on base.top { centred = true, lift = 30 mm, overlap = [rz, rx] }
    cad = Cad {
        sheet: "A3"
        scale: 1
        views: ["front", "section_left", "section_front"]
    }
}
"#;
    let drawn = model("three_rods.arcl", &|_| Some(src.to_owned())).map(|m| m.draw().svg());
    assert!(drawn.is_ok(), "{:?}", drawn.err());
    let svg = drawn.unwrap_or_default();
    let patterns = svg.matches("<pattern ").count();
    assert!(
        patterns <= 4,
        "expected only base/cross-cut rods hatched, got {patterns} patterns"
    );
}
