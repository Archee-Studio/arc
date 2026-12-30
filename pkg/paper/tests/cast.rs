use std::fs;

use arc_paper::model;

const DATA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/");
const WANDERS: usize = 4;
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
