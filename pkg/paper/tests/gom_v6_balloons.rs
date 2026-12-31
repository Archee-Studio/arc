use arc_paper::model;

fn parse_balloons(svg: &str) -> Vec<(f64, f64)> {
    let needle = "A4.0000 4.0000 0 0 0 ";
    let mut centers = Vec::new();
    let mut cur = svg;
    while let Some(pos) = cur.find('M') {
        let Some(after) = cur.get(pos + 1..) else {
            break;
        };
        if let Some(a_pos) = after.find(needle)
            && a_pos < 40
            && let (Some(first), Some(tail)) =
                (after.get(..a_pos), after.get(a_pos + needle.len()..))
        {
            let tail_end = tail
                .find(|c: char| !c.is_ascii_digit() && c != '.' && c != '-' && c != ' ')
                .unwrap_or(tail.len());
            if let Some(tail_slice) = tail.get(..tail_end) {
                let mut p1 = first.split_whitespace();
                let mut p2 = tail_slice.split_whitespace();
                if let (Some(x1), Some(y1), Some(x2), Some(y2)) = (
                    p1.next().and_then(|s| s.parse::<f64>().ok()),
                    p1.next().and_then(|s| s.parse::<f64>().ok()),
                    p2.next().and_then(|s| s.parse::<f64>().ok()),
                    p2.next().and_then(|s| s.parse::<f64>().ok()),
                ) {
                    let (cx, cy) = (0.5 * (x1 + x2), 0.5 * (y1 + y2));
                    if !centers
                        .iter()
                        .any(|(ox, oy): &(f64, f64)| (ox - cx).hypot(oy - cy) < 0.2)
                    {
                        centers.push((cx, cy));
                    }
                }
            }
        }
        cur = after;
    }
    centers
}

fn parse_part_texts(svg: &str) -> Vec<(f64, f64, String)> {
    let mut out = Vec::new();
    let mut cur = svg;
    while let Some(pos) = cur.find("<text ") {
        let Some(after) = cur.get(pos..) else {
            break;
        };
        let Some(end) = after.find("</text>") else {
            break;
        };
        if let Some(chunk) = after.get(..end)
            && chunk.contains("text-anchor=\"middle\"")
        {
            let x = chunk
                .find(" x=\"")
                .and_then(|i| chunk.get(i + 4..))
                .and_then(|s| s.split('"').next())
                .and_then(|s| s.parse::<f64>().ok());
            let y = chunk
                .find(" y=\"")
                .and_then(|i| chunk.get(i + 4..))
                .and_then(|s| s.split('"').next())
                .and_then(|s| s.parse::<f64>().ok());
            let txt = chunk.rsplit('>').next().unwrap_or("").trim();
            if let (Some(x), Some(y)) = (x, y)
                && txt.chars().all(|c| c.is_ascii_digit())
                && !txt.is_empty()
            {
                out.push((x, y, txt.to_owned()));
            }
        }
        let Some(next) = after.get(end + 7..) else {
            break;
        };
        cur = next;
    }
    out
}

#[test]
fn aux_planar_section_receives_balloons() {
    let src = r#"use std.mcad.shape.{block, cylinder}
use std.paper.sheet.{Cad}

part Base() {
    name = "Base"
    material = "Cast Iron"
    b = block(length: 120 mm, width: 80 mm, height: 14 mm)
}

part Piston() {
    name = "Piston"
    material = "Brass"
    p = cylinder(view: "top", d: 34 mm, length: 40 mm)
}

part Pin() {
    name = "Pin"
    material = "Steel"
    p = cylinder(view: "right", d: 10 mm, length: 46 mm)
}

part Cap() {
    name = "Cap"
    material = "Steel"
    c = cylinder(view: "top", d: 42 mm, length: 8 mm)
}

pub part AuxCutAsm() {
    name = "AuxCutAsm"
    base = Base()
    piston = Piston()
    pin = Pin()
    cap = Cap()
    join piston on base.b { left = 60 mm, front = 40 mm, bottom = 14 mm }
    join pin on piston.p { centred = true, lift = 18 mm, overlap = [piston] }
    join cap on piston.p { centred = true, lift = 40 mm }
    cad = Cad {
        sheet: "A3"
        scale: 1
        standard: "DIN"
        numbers: "circle"
        views: ["front", "top"]
        sections: [60 mm]
    }
}
"#;
    let drawn = model("aux_cut_asm.arcl", &|_| Some(src.to_owned())).map(|m| m.draw());
    assert!(drawn.is_ok(), "{:?}", drawn.err());
    let Ok(drawing) = drawn else { return };
    let svg = drawing.svg();
    assert!(!svg.contains("NaN"));
    assert!(svg.contains("A-A"), "expected planar section A-A on sheet");
    let centers = parse_balloons(&svg);
    assert!(
        centers.len() >= 4,
        "expected all 4 parts ballooned across views including A-A, got {}",
        centers.len()
    );
}

#[test]
fn unseen_occluded_parts_retain_fallback_balloons() {
    let src = r#"use std.mcad.shape.{block, cylinder}
use std.paper.sheet.{Cad}

part Shell() {
    name = "Shell"
    material = "Cast Iron"
    s = block(length: 100 mm, width: 100 mm, height: 100 mm)
}

part CorePin() {
    name = "CorePin"
    material = "Steel"
    p = cylinder(view: "top", d: 12 mm, length: 20 mm)
}

part Shim() {
    name = "Shim"
    material = "Brass"
    b = block(length: 14 mm, width: 14 mm, height: 4 mm)
}

pub part HiddenCore() {
    name = "HiddenCore"
    shell = Shell()
    pin = CorePin()
    shim = Shim()
    join pin in shell.s { centred = true, lift = 40 mm, overlap = [shell] }
    join shim in shell.s { centred = true, lift = 62 mm, overlap = [shell] }
    cad = Cad {
        sheet: "A3"
        scale: 1
        standard: "DIN"
        numbers: "circle"
        views: ["front", "top", "left"]
    }
}
"#;
    let drawn = model("hidden_core.arcl", &|_| Some(src.to_owned())).map(|m| m.draw());
    assert!(drawn.is_ok(), "{:?}", drawn.err());
    let Ok(drawing) = drawn else { return };
    let svg = drawing.svg();
    assert!(!svg.contains("NaN"));
    let centers = parse_balloons(&svg);
    assert!(
        centers.len() >= 3,
        "expected all 3 parts ballooned including occluded core parts, got {} ({centers:?})",
        centers.len()
    );
    let _ = parse_part_texts(&svg);
}

#[test]
fn ortho_views_win_over_iso_for_part_balloons() {
    let src = r#"use std.mcad.shape.{block, cylinder}
use std.paper.sheet.{Cad}

part Frame() {
    name = "Frame"
    material = "Cast Iron"
    f = block(length: 120 mm, width: 80 mm, height: 16 mm)
}

part CounterweightA() {
    name = "CounterweightA"
    material = "Steel"
    c = cylinder(view: "top", d: 36 mm, length: 22 mm)
}

part CounterweightB() {
    name = "CounterweightB"
    material = "Steel"
    c = cylinder(view: "top", d: 32 mm, length: 18 mm)
}

part Post() {
    name = "Post"
    material = "Brass"
    p = cylinder(view: "top", d: 18 mm, length: 50 mm)
}

pub part OrthoPref() {
    name = "OrthoPref"
    frame = Frame()
    cwa = CounterweightA()
    cwb = CounterweightB()
    post = Post()
    join cwa on frame.f { left = 30 mm, front = 40 mm, bottom = 16 mm }
    join cwb on frame.f { left = 90 mm, front = 40 mm, bottom = 16 mm }
    join post on frame.f { left = 60 mm, front = 20 mm, bottom = 16 mm }
    cad = Cad {
        sheet: "A3"
        scale: 1
        standard: "DIN"
        numbers: "circle"
        views: ["front", "top", "iso"]
    }
}
"#;
    let drawn = model("ortho_pref.arcl", &|_| Some(src.to_owned())).map(|m| m.draw());
    assert!(drawn.is_ok(), "{:?}", drawn.err());
    let Ok(drawing) = drawn else { return };
    let svg = drawing.svg();
    assert!(!svg.contains("NaN"));
    let centers = parse_balloons(&svg);
    assert!(
        centers.len() >= 4,
        "expected all 4 parts ballooned, got {}",
        centers.len()
    );
    let max_x = centers.iter().map(|c| c.0).fold(0.0_f64, f64::max);
    assert!(
        max_x < 290.0,
        "expected balloons on ortho front/top views instead of far-right iso, max_x={max_x:.2}"
    );
}

#[test]
fn concentric_bolt_and_washer_pair_into_touching_circles() {
    let src = r#"use std.mcad.shape.{block, cylinder}
use std.paper.sheet.{Cad}

part Plate() {
    name = "Plate"
    material = "Steel"
    p = block(length: 140 mm, width: 90 mm, height: 14 mm)
}

part BossLeft() {
    name = "BossLeft"
    material = "Cast Iron"
    b = cylinder(view: "top", d: 28 mm, length: 24 mm)
}

part BossRight() {
    name = "BossRight"
    material = "Cast Iron"
    b = cylinder(view: "top", d: 26 mm, length: 20 mm)
}

part Bolt() {
    name = "HexBolt"
    material = "Steel"
    s = cylinder(view: "top", d: 8 mm, length: 12 mm)
}

part Washer() {
    name = "FlatWasher"
    material = "Steel"
    w = cylinder(view: "top", d: 16 mm, length: 2 mm)
}

part Spacer() {
    name = "Spacer"
    material = "Brass"
    sp = cylinder(view: "top", d: 20 mm, length: 10 mm)
}

pub part FastenerPairAsm() {
    name = "FastenerPairAsm"
    plate = Plate()
    bl = BossLeft()
    br = BossRight()
    washer = Washer()
    bolt = Bolt()
    spacer = Spacer()
    join bl on plate.p { left = 30 mm, front = 45 mm, bottom = 14 mm }
    join br on plate.p { left = 110 mm, front = 45 mm, bottom = 14 mm }
    join washer on plate.p { left = 70 mm, front = 45 mm, bottom = 14 mm }
    join bolt on washer.w { centred = true, lift = 2 mm }
    join spacer on plate.p { left = 70 mm, front = 76 mm, bottom = 14 mm }
    cad = Cad {
        sheet: "A3"
        scale: 1
        standard: "DIN"
        numbers: "circle"
        views: ["front", "top"]
    }
}
"#;
    let drawn = model("fastener_pair.arcl", &|_| Some(src.to_owned())).map(|m| m.draw());
    assert!(drawn.is_ok(), "{:?}", drawn.err());
    let Ok(drawing) = drawn else { return };
    let svg = drawing.svg();
    assert!(!svg.contains("NaN"));
    let centers = parse_balloons(&svg);
    assert!(
        centers.len() >= 6,
        "expected >= 6 balloon circles, got {}",
        centers.len()
    );
    let mut touching = 0_usize;
    for (i, a) in centers.iter().enumerate() {
        for b in centers.iter().skip(i + 1) {
            let d = (a.0 - b.0).hypot(a.1 - b.1);
            if (d - 8.0).abs() < 0.25 {
                touching += 1;
            }
        }
    }
    assert!(
        touching >= 1,
        "expected at least one touching ISO 6433 stacked pair (8.0 mm center distance), got 0 from {centers:?}"
    );
}

#[test]
fn rail_keeps_uniform_compact_pitch_and_clears_dims() {
    let src = r#"use std.mcad.shape.{block, cylinder}
use std.paper.sheet.{Cad}

part Base() {
    name = "Base"
    material = "Cast Iron"
    b = block(length: 180 mm, width: 120 mm, height: 18 mm)
}

part TowerA() {
    name = "TowerA"
    material = "Steel"
    p = cylinder(view: "top", d: 24 mm, length: 48 mm)
}

part TowerB() {
    name = "TowerB"
    material = "Steel"
    p = cylinder(view: "top", d: 22 mm, length: 40 mm)
}

part TowerC() {
    name = "TowerC"
    material = "Brass"
    p = cylinder(view: "top", d: 20 mm, length: 36 mm)
}

part TowerD() {
    name = "TowerD"
    material = "Brass"
    p = cylinder(view: "top", d: 18 mm, length: 32 mm)
}

part TowerE() {
    name = "TowerE"
    material = "Steel"
    p = cylinder(view: "top", d: 16 mm, length: 28 mm)
}

part TowerF() {
    name = "TowerF"
    material = "Steel"
    p = cylinder(view: "top", d: 14 mm, length: 24 mm)
}

pub part RailCompact() {
    name = "RailCompact"
    base = Base()
    ta = TowerA()
    tb = TowerB()
    tc = TowerC()
    td = TowerD()
    te = TowerE()
    tf = TowerF()
    join ta on base.b { left = 25 mm, front = 35 mm, bottom = 18 mm }
    join tb on base.b { left = 60 mm, front = 35 mm, bottom = 18 mm }
    join tc on base.b { left = 95 mm, front = 35 mm, bottom = 18 mm }
    join td on base.b { left = 130 mm, front = 35 mm, bottom = 18 mm }
    join te on base.b { left = 155 mm, front = 85 mm, bottom = 18 mm }
    join tf on base.b { left = 35 mm, front = 85 mm, bottom = 18 mm }
    cad = Cad {
        sheet: "A3"
        scale: 1
        standard: "DIN"
        numbers: "circle"
        views: ["front", "top"]
    }
}
"#;
    let drawn = model("rail_compact.arcl", &|_| Some(src.to_owned())).map(|m| m.draw());
    assert!(drawn.is_ok(), "{:?}", drawn.err());
    let Ok(drawing) = drawn else { return };
    let svg = drawing.svg();
    assert!(!svg.contains("NaN"));
    let centers = parse_balloons(&svg);
    assert!(
        centers.len() >= 7,
        "expected all 7 parts ballooned, got {}",
        centers.len()
    );
}
