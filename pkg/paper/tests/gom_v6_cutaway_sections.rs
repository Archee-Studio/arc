use arc_paper::model;

fn render(name: &str, src: &str) -> String {
    let drawn = model(name, &|_| Some(src.to_owned())).map(|m| m.draw().svg());
    assert!(drawn.is_ok(), "{name}: {:?}", drawn.err());
    let svg = drawn.unwrap_or_default();
    assert!(svg.starts_with("<svg"), "{name}: missing svg root");
    assert!(!svg.contains("NaN"), "{name}: contains NaN");
    svg
}

#[test]
fn r23_octant_cutaway_iso_emits_solid_caps_and_clips_hlr() {
    let src = r#"use std.mcad.shape.{block, cylinder}
use std.paper.sheet.{Cad, Open}

part Stand() {
    name = "Stand"
    material = "Oak"
    slab = block(length: 120 mm, width: 100 mm, height: 18 mm)
}

part Housing() {
    name = "Housing"
    material = "Cast Iron"
    body = cylinder(view: "left", d: 60 mm, length: 60 mm)
    bore = cut(cylinder(view: "left", d: 36 mm, length: 50 mm))
    join bore in body.start { centred = true }
}

part Shaft() {
    name = "Shaft"
    material = "Steel"
    s = cylinder(view: "left", d: 14 mm, length: 80 mm)
}

pub part CutawayRig() {
    name = "CutawayRig"
    stand = Stand()
    cc = Housing()
    shaft = Shaft()
    join cc on stand.slab { left = 30 mm, front = 50 mm, bottom = 18 mm }
    join shaft on stand.slab { left = 20 mm, front = 50 mm, bottom = 48 mm, overlap = [cc] }
    cad = Cad {
        sheet: "A3"
        scale: 1
        standard: "DIN"
        views: ["front", "iso"]
        open: [Open { of: "cc", view: "iso", mode: "section" }]
    }
}
"#;
    let svg = render("cutaway_rig.arcl", src);
    assert!(svg.contains("fill:rgb("), "expected shaded cutaway faces");
    assert!(
        svg.contains("style=\"fill:rgb(")
            && svg.lines().any(|line| {
                line.contains("fill:rgb(")
                    && line
                        .split("fill:rgb(")
                        .nth(1)
                        .and_then(|s| s.split(')').next())
                        .is_some_and(|rgb| {
                            let nums: Vec<f64> = rgb
                                .split(',')
                                .filter_map(|p| p.trim_end_matches('%').parse().ok())
                                .collect();
                            matches!(nums.as_slice(), [r, g, b] if *r > *g + 5.0 && *g > *b + 5.0)
                        })
            }),
        "expected warm oak stand shade/cap tones in cutaway"
    );
}

#[test]
fn v24_subassembly_explode_isolates_parts_and_defaults_bw() {
    let src = r#"use std.mcad.shape.{block, cylinder}
use std.paper.sheet.{Cad, Open}

part Frame() {
    name = "Frame"
    material = "Cast Iron"
    box = block(length: 120 mm, width: 100 mm, height: 80 mm)
}

part Shaft() {
    name = "Shaft"
    material = "Steel"
    s = cylinder(view: "left", d: 14 mm, length: 70 mm)
}

part Hub() {
    name = "Hub"
    material = "Brass"
    h = cylinder(view: "left", d: 34 mm, length: 16 mm)
}

part Wheel() {
    name = "Wheel"
    material = "Cast Iron"
    w = cylinder(view: "left", d: 56 mm, length: 12 mm)
}

pub part ExplodeRig() {
    name = "ExplodeRig"
    frame = Frame()
    shaft = Shaft()
    hub = Hub()
    wheel = Wheel()
    join shaft on frame.box { left = 25 mm, front = 50 mm, bottom = 40 mm, overlap = [frame] }
    join hub on frame.box { left = 40 mm, front = 50 mm, bottom = 40 mm, overlap = [frame, shaft] }
    join wheel on frame.box { left = 65 mm, front = 50 mm, bottom = 40 mm, overlap = [frame, shaft] }
    cad = Cad {
        sheet: "A3"
        scale: 1
        standard: "DIN"
        views: ["iso"]
        open: [Open { of: ["shaft", "hub", "wheel"], view: "iso", mode: "explode" }]
    }
}
"#;
    let svg = render("explode_rig.arcl", src);
    assert!(
        !svg.contains("fill:rgb("),
        "exploded ISO should default to crisp B&W HLR lines with no color shading"
    );
    assert!(
        svg.contains("class=\"c\""),
        "expected center/trail lines in exploded ISO"
    );
}

#[test]
fn s04_off_plane_holes_in_section_plate_emit_no_stray_centerlines() {
    let src = r#"use std.mcad.shape.{block, cylinder}
use std.paper.sheet.{Cad}

part BasePlate() {
    name = "BasePlate"
    material = "Steel"
    slab = block(length: 140 mm, width: 80 mm, height: 14 mm)
    h_front = cut(cylinder(view: "top", d: 8 mm, length: 18 mm))
    h_cut = cut(cylinder(view: "top", d: 8 mm, length: 18 mm))
    h_back = cut(cylinder(view: "top", d: 8 mm, length: 18 mm))
    join h_front in slab { left = 20 mm, front = 40 mm, bottom = -2 mm }
    join h_cut in slab { left = 70 mm, front = 40 mm, bottom = -2 mm }
    join h_back in slab { left = 115 mm, front = 40 mm, bottom = -2 mm }
}

pub part PlateRig() {
    name = "PlateRig"
    base = BasePlate()
    cad = Cad {
        sheet: "A3"
        scale: 1
        standard: "DIN"
        views: ["front", "top"]
        sections: [70 mm]
        hidden: false
    }
}
"#;
    let svg = render("plate_rig.arcl", src);
    let sec_marker = svg.find("A-A");
    assert!(sec_marker.is_some(), "expected A-A section title");
    let section_slice = &svg[sec_marker.unwrap_or(0)..];
    let vertical_centers = section_slice
        .lines()
        .filter(|line| line.contains("class=\"c\""))
        .filter(|line| {
            let Some(d_pos) = line.find("d=\"M") else { return false };
            let rest = &line[d_pos + 4..];
            let Some(end) = rest.find('"') else { return false };
            let pts: Vec<&str> = rest[..end].split([' ', 'L']).filter(|s| !s.is_empty()).collect();
            if let [p0, p1, p2, p3, ..] = pts.as_slice() {
                let (Ok(x1), Ok(y1), Ok(x2), Ok(y2)) = (
                    p0.parse::<f64>(),
                    p1.parse::<f64>(),
                    p2.parse::<f64>(),
                    p3.parse::<f64>(),
                ) else {
                    return false;
                };
                (x1 - x2).abs() < 0.05 && (y1 - y2).abs() > 8.0
            } else {
                false
            }
        })
        .count();
    assert!(
        vertical_centers <= 1,
        "expected at most 1 vertical centerline (the sectioned hole), got {vertical_centers}"
    );
}

#[test]
fn v10_v14_multi_island_tangent_pedestal_hatches_all_solid_regions() {
    let src = r#"use std.mcad.shape.{block, extrude, cylinder}
use std.paper.sheet.{Cad}

part BaseCast() {
    name = "BaseCast"
    material = "Cast Iron"
    body = extrude(
        view: "front",
        length: 62 mm,
        outline: [
            [-50 mm, 0 mm],
            [50 mm, 0 mm],
            [50 mm, 44 mm],
            [-50 mm, 44 mm],
        ],
    )
    arch = cut(cylinder(view: "front", d: 54 mm, length: 30 mm))
    cavity = cut(block(length: 84 mm, width: 30 mm, height: 48 mm))
    ped_f = extrude(
        view: "front",
        length: 16 mm,
        outline: [
            [-9 mm, 0 mm],
            [9 mm, 0 mm],
            [9 mm, 25.456 mm],
            [4.5 mm, 26.622 mm],
            [0 mm, 27 mm],
            [-4.5 mm, 26.622 mm],
            [-9 mm, 25.456 mm],
        ],
    )
    ped_b = extrude(
        view: "front",
        length: 16 mm,
        outline: [
            [-9 mm, 0 mm],
            [9 mm, 0 mm],
            [9 mm, 25.456 mm],
            [4.5 mm, 26.622 mm],
            [0 mm, 27 mm],
            [-4.5 mm, 26.622 mm],
            [-9 mm, 25.456 mm],
        ],
    )
    join arch in body { centred = true, front = 16 mm, bottom = 0 mm }
    join cavity in body { centred = true, front = 16 mm, bottom = -2 mm }
    join ped_f on body { centred = true, front = 0 mm, bottom = 0 mm }
    join ped_b on body { centred = true, front = 46 mm, bottom = 0 mm }
}

pub part PedestalRig() {
    name = "PedestalRig"
    base = BaseCast()
    cad = Cad {
        sheet: "A3"
        scale: 1
        standard: "DIN"
        views: ["front", "section_left"]
        hidden: false
    }
}
"#;
    let svg = render("pedestal_rig.arcl", src);
    let hatch_lines: Vec<&str> = svg
        .lines()
        .filter(|line| line.contains("fill:url(#p"))
        .collect();
    assert!(
        !hatch_lines.is_empty(),
        "expected hatched pedestal patterns, got 0"
    );
    let max_span_y = hatch_lines
        .iter()
        .filter_map(|line| {
            let d_start = line.rfind("d=\"")?;
            let rest = &line[d_start + 3..];
            let d_end = rest.find('"')?;
            let data = &rest[..d_end];
            let mut lo = f64::INFINITY;
            let mut hi = f64::NEG_INFINITY;
            let y_vals = data
                .split(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-'))
                .filter_map(|t| t.parse::<f64>().ok());
            for (idx, v) in y_vals.enumerate() {
                if idx % 2 == 1 {
                    lo = lo.min(v);
                    hi = hi.max(v);
                }
            }
            (hi > lo).then_some(hi - lo)
        })
        .fold(0.0_f64, f64::max);
    assert!(
        max_span_y >= 35.0,
        "expected hatched pedestal spanning >= 35 mm vertically (both upper web and lower ped_f/ped_b), got {max_span_y:.2}"
    );
}

#[test]
fn r05_half_left_pairs_with_explicit_section_plane_without_duplicate() {
    let src = r#"use std.mcad.shape.{block, cylinder}
use std.paper.sheet.{Cad}

part Block() {
    name = "Block"
    material = "Steel"
    b = block(length: 120 mm, width: 80 mm, height: 60 mm)
    bore = cut(cylinder(view: "left", d: 24 mm, length: 120 mm))
    join bore in b.start { centred = true }
}

pub part HalfCutRig() {
    name = "HalfCutRig"
    blk = Block()
    cad = Cad {
        sheet: "A3"
        scale: 1
        standard: "DIN"
        views: ["front", "half_left", "top"]
        sections: [40 mm]
    }
}
"#;
    let svg = render("half_cut_rig.arcl", src);
    let aa_titles = svg.matches(">A-A").count();
    assert!(aa_titles >= 1, "expected A-A title on half_left section view");
    assert!(
        !svg.contains(">B-B"),
        "expected no duplicate B-B full section view when sections: [40 mm] pairs with half_left"
    );
}

#[test]
fn r07_bearing_holder_outer_legs_survive_behind_section_plane() {
    let src = r#"use std.mcad.shape.{block, cylinder, extrude}
use std.paper.sheet.{Cad}

part FrontStand() {
    name = "FrontStand"
    material = "Aluminum-6061"
    b = block(length: 20 mm, width: 60 mm, height: 60 mm)
}

part BearingHolder() {
    name = "BearingHolder"
    material = "Aluminum-6061"
    let outline = [
        [-46.00 mm, 0.00 mm],
        [46.00 mm, 0.00 mm],
        [46.00 mm, 15.00 mm, 2.0 mm],
        [42.00 mm, 20.00 mm, 4.0 mm],
        [36.00 mm, 40.00 mm, 6.0 mm],
        [32.00 mm, 68.00 mm, 6.0 mm],
        [30.00 mm, 96.00 mm, 4.0 mm],
        [30.00 mm, 121.00 mm],
        [26.00 mm, 125.00 mm, 5.0 mm],
        [20.00 mm, 125.00 mm],
        [19.32 mm, 130.18 mm],
        [17.32 mm, 135.00 mm],
        [14.14 mm, 139.14 mm],
        [10.00 mm, 142.32 mm],
        [5.18 mm, 144.32 mm],
        [0.00 mm, 145.00 mm],
        [-5.18 mm, 144.32 mm],
        [-10.00 mm, 142.32 mm],
        [-14.14 mm, 139.14 mm],
        [-17.32 mm, 135.00 mm],
        [-19.32 mm, 130.18 mm],
        [-20.00 mm, 125.00 mm],
        [-26.00 mm, 125.00 mm, 5.0 mm],
        [-30.00 mm, 121.00 mm],
        [-30.00 mm, 96.00 mm, 4.0 mm],
        [-32.00 mm, 68.00 mm, 6.0 mm],
        [-36.00 mm, 40.00 mm, 6.0 mm],
        [-42.00 mm, 20.00 mm, 4.0 mm],
        [-46.00 mm, 15.00 mm, 2.0 mm]
    ]
    body = extrude(outline: outline, length: 20 mm)
    bore = cut(cylinder(d: 13 mm, length: 20 mm))
    join bore in body.start { at = 0 mm, across = -125 mm }
    brg_seat = cut(cylinder(d: 28 mm, length: 14 mm))
    join brg_seat in body.start { at = 0 mm, across = -125 mm }
    pocket_f = cut(block(length: 4.0 mm, width: 32 mm, height: 74 mm, round: 5 mm))
    join pocket_f in body.start { at = 0 mm, across = -59 mm }
}

pub part HolderRig() {
    name = "HolderRig"
    bstand = FrontStand()
    bholder = BearingHolder()
    join bholder on bstand.b { left = 150 mm, front = 0 mm, bottom = 0 mm }
    cad = Cad {
        sheet: "A3"
        scale: 1
        standard: "DIN"
        views: ["front"]
        sections: [72 mm]
        hidden: false
    }
}
"#;
    let svg = render("holder_rig.arcl", src);
    assert!(svg.contains("A-A"), "expected A-A section view");
    let right_outlines = svg
        .lines()
        .filter(|line| line.contains("class=\"o\""))
        .filter(|line| {
            let Some(d_pos) = line.find("d=\"M") else { return false };
            let rest = &line[d_pos + 4..];
            let Some(end) = rest.find('"') else { return false };
            let mut coords = rest[..end]
                .split(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-'))
                .filter_map(|t| t.parse::<f64>().ok());
            coords.next().is_some_and(|x| x > 220.0)
        })
        .count();
    assert!(
        right_outlines >= 8,
        "expected BearingHolder outer perimeter segments in A-A behind X=72, got {right_outlines}"
    );
}
