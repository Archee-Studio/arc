use std::fs;

use arc_paper::model;

const DATA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/");

type Line = [f64; 4];

fn lines(file: &str, class: &str) -> Result<Vec<Line>, String> {
    let read = |file: &str| fs::read_to_string(format!("{DATA}{file}")).ok();
    let svg = model(file, &read)
        .map(|model| model.draw().svg())
        .map_err(|err| err.to_string())?;
    let paths = svg
        .split("<path class=\"")
        .filter_map(|rest| rest.strip_prefix(class)?.strip_prefix('"')?.split_once("d=\"M"))
        .filter_map(|(_, rest)| Some(rest.split_once('"')?.0));
    let line = |path: &str| {
        let parts: Vec<f64> = path.split(['L', ' ']).filter_map(|part| part.parse().ok()).collect();
        <Line>::try_from(parts).ok()
    };
    Ok(paths.filter_map(line).collect())
}

#[test]
fn an_axis_stands_over_its_own_part_and_not_over_the_whole_view() -> Result<(), String> {
    let chains = lines("stand.arcl", "c")?;
    let long = |line: &Line| (line[0] - line[2]).hypot(line[1] - line[3]);
    assert!(!chains.is_empty());
    assert!(chains.iter().all(|line| long(line) < 60.0), "{chains:?}");
    Ok(())
}
