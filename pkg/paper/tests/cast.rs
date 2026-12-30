use std::fs;

use arc_paper::model;

const DATA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/");
const WANDERS: usize = 4;
const NEAR: f64 = 0.02;
const CURLS: f64 = 80.0 - 2.0 * 14.0 + 2.0 * 4.0;
const RIB: std::ops::Range<f64> = 150.0..170.0;

#[test]
fn no_line_is_drawn_where_two_cast_rounds_meet() -> Result<(), String> {
    let read = |file: &str| fs::read_to_string(format!("{DATA}{file}")).ok();
    let svg = model("rib.arcl", &read)
        .map(|model| model.draw().svg())
        .map_err(|err| err.to_string())?;
    let outlines = svg.split("<path class=\"o\"").skip(1);
    let paths = outlines.filter_map(|rest| Some(rest.split_once("d=\"")?.1.split_once('"')?.0));
    let start = |path: &str| {
        path.strip_prefix('M')?
            .split(' ')
            .next()?
            .parse::<f64>()
            .ok()
    };
    let seams: Vec<&str> = paths
        .filter(|path| path.matches('A').count() >= WANDERS)
        .filter(|path| start(path).is_some_and(|x| RIB.contains(&x)))
        .collect();
    if seams.is_empty() {
        Ok(())
    } else {
        Err(format!("{seams:?}"))
    }
}

#[test]
fn a_casting_with_its_rounds_is_one_closed_solid() -> Result<(), String> {
    let read = |file: &str| fs::read_to_string(format!("{DATA}{file}")).ok();
    let model = model("rib.arcl", &read).map_err(|err| err.to_string())?;
    model.skins().map(|_| ()).map_err(|err| err.to_string())
}

#[test]
fn the_top_line_of_a_flange_ends_where_it_curls_up_into_a_boss() -> Result<(), String> {
    let read = |file: &str| fs::read_to_string(format!("{DATA}{file}")).ok();
    let svg = model("lug.arcl", &read)
        .map(|model| model.draw().svg())
        .map_err(|err| err.to_string())?;
    let outlines = svg.split("<path class=\"o\"").skip(1);
    let paths = outlines.filter_map(|rest| Some(rest.split_once("d=\"")?.1.split_once('"')?.0));
    let level = |path: &str| -> Option<[f64; 3]> {
        let (from, to) = path.strip_prefix('M')?.split_once('L')?;
        let spot = |raw: &str| {
            let (x, y) = raw.trim().split_once(' ')?;
            Some((x.parse::<f64>().ok()?, y.parse::<f64>().ok()?))
        };
        let ((a, high), (b, low)) = (spot(from)?, spot(to)?);
        ((high - low).abs() < NEAR).then_some([a.min(b), a.max(b), high])
    };
    let lines: Vec<[f64; 3]> = paths.filter_map(level).collect();
    let open = lines.iter().any(|[_, end, high]| {
        let mut after = lines.iter();
        after.any(|[start, _, at]| (at - high).abs() < NEAR && (start - end - CURLS).abs() < NEAR)
    });
    if open {
        Ok(())
    } else {
        Err(format!("{lines:?}"))
    }
}

#[test]
fn a_casting_keeps_one_hatch_in_every_view_however_thin_the_cut() -> Result<(), String> {
    let source = r#"use std.mcad.shape.{block}

use std.paper.sheet.{Cad}

pub part Main() {
    name = "Base"
    material = "GG20"
    cad = Cad { sheet: "A2", scale: 1, kind: "cast", views: ["section", "section_top", "section_left"] }
    slab = block(length: 240 mm, width: 160 mm, height: 60 mm)
    fin = block(length: 8 mm, width: 160 mm, height: 80 mm)
    join fin on slab.top {
        left = 100 mm
        front = 0 mm
        round = 0 mm
    }
}
"#;
    let svg = model("base.arcl", &|_| Some(source.to_owned()))
        .map(|model| model.draw().svg())
        .map_err(|err| err.to_string())?;
    let looks: Vec<(&str, &str)> = svg
        .split("<pattern ")
        .skip(1)
        .filter_map(|rest| {
            let gap = rest.split_once("width=\"")?.1.split_once('"')?.0;
            let turn = rest.split_once("rotate(")?.1.split_once(')')?.0;
            Some((gap, turn))
        })
        .collect();
    match looks.as_slice() {
        [first, others @ ..] if !others.is_empty() && others.iter().all(|own| own == first) => {
            Ok(())
        }
        _ => Err(format!("{looks:?}")),
    }
}

#[test]
fn a_plate_on_a_slope_has_an_open_foot_between_its_two_rounds() -> Result<(), String> {
    let read = |file: &str| fs::read_to_string(format!("{DATA}{file}")).ok();
    let svg = model("eye.arcl", &read)
        .map(|model| model.draw().svg())
        .map_err(|err| err.to_string())?;
    let outlines = svg.split("<path class=\"o\"").skip(1);
    let paths = outlines.filter_map(|rest| Some(rest.split_once("d=\"M")?.1.split_once('"')?.0));
    let level = |path: &str| {
        let (from, to) = path.split_once('L')?;
        let read = |p: &str| {
            let (x, y) = p.split_once(' ')?;
            Some((x.parse::<f64>().ok()?, y.parse::<f64>().ok()?))
        };
        let ((x0, y0), (x1, y1)) = (read(from)?, read(to)?);
        ((y0 - y1).abs() < 0.01 && (x0 - x1).abs() < 45.0).then_some((x0, x1))
    };
    let feet: Vec<(f64, f64)> = paths.filter_map(level).collect();
    if feet.is_empty() { Ok(()) } else { Err(format!("{feet:?}")) }
}

#[test]
fn no_line_is_drawn_where_two_rounds_of_one_casting_cross() -> Result<(), String> {
    let source = fs::read_to_string(format!("{DATA}hollow.arcl")).map_err(|err| err.to_string())?;
    let outlines = |kind: &str| {
        let source = source.replace("kind: \"cast\"", &format!("kind: \"{kind}\""));
        model("hollow.arcl", &|_| Some(source.clone()))
            .map(|model| model.draw().svg().matches("<path class=\"o\"").count())
            .map_err(|err| err.to_string())
    };
    let (cast, machined) = (outlines("cast")?, outlines("part")?);
    if cast < machined { Ok(()) } else { Err(format!("{cast} lines of the casting, {machined} of the machined part")) }
}
