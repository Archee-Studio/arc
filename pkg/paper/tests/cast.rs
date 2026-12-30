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
