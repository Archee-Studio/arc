use std::fs;

use arc_paper::model;

const DATA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/");

type Line = [f64; 4];

fn paths(file: &str, class: &str) -> Result<Vec<String>, String> {
    let read = |file: &str| fs::read_to_string(format!("{DATA}{file}")).ok();
    let svg = model(file, &read)
        .map(|model| model.draw().svg())
        .map_err(|err| err.to_string())?;
    let paths = svg
        .split("<path class=\"")
        .filter_map(|rest| rest.strip_prefix(class)?.strip_prefix('"')?.split_once("d=\"M"))
        .filter_map(|(_, rest)| Some(rest.split_once('"')?.0.to_owned()));
    Ok(paths.collect())
}

fn lines(file: &str, class: &str) -> Result<Vec<Line>, String> {
    let line = |path: String| {
        let parts: Vec<f64> = path.split(['L', ' ']).filter_map(|part| part.parse().ok()).collect();
        <Line>::try_from(parts).ok()
    };
    Ok(paths(file, class)?.into_iter().filter_map(line).collect())
}

fn check(ok: bool, msg: impl FnOnce() -> String) -> Result<(), String> {
    if ok { Ok(()) } else { Err(msg()) }
}

#[test]
fn an_axis_stands_over_its_own_part_and_not_over_the_whole_view() -> Result<(), String> {
    let chains = lines("stand.arcl", "c")?;
    let long = |line: &Line| (line[0] - line[2]).hypot(line[1] - line[3]);
    check(!chains.is_empty(), || "no chains".to_owned())?;
    check(chains.iter().all(|line| long(line) < 60.0), || format!("{chains:?}"))?;
    Ok(())
}

#[test]
fn a_named_wall_is_dashed_all_round_under_its_flange_in_the_cut_from_above() -> Result<(), String> {
    let dashes = lines("casing.arcl", "h")?;
    let size = |line: &Line| (line[0] - line[2]).hypot(line[1] - line[3]).round();
    let count = |want: f64| dashes.iter().filter(|line| (size(line) - want).abs() < 0.5).count();
    check((dashes.len(), count(80.0), count(92.0)) == (4, 2, 2), || format!("{dashes:?}"))?;
    Ok(())
}

#[test]
fn a_round_that_ends_at_a_corner_draws_no_line_across_its_end() -> Result<(), String> {
    let edges = lines("casing.arcl", "o")?;
    let short = |line: &&Line| line[0] < 260.0 && (line[0] - line[2]).abs() < 0.1 && (line[1] - line[3]).abs() < 7.0;
    let across: Vec<&Line> = edges.iter().filter(short).collect();
    check(across.is_empty(), || format!("{across:?}"))?;
    Ok(())
}

#[test]
fn a_tapped_hole_above_the_cut_leaves_no_thread_arc_on_the_part_below() -> Result<(), String> {
    let arcs = paths("jack.arcl", "t")?;
    let arcs: Vec<&String> = arcs.iter().filter(|path| path.contains('A')).collect();
    check(arcs.is_empty(), || format!("{arcs:?}"))?;
    Ok(())
}

#[test]
fn a_worm_opened_over_its_wheel_shows_one_root_line_and_its_teeth_below() -> Result<(), String> {
    let edges = lines("pair.arcl", "o")?;
    let level = |line: &&Line| (line[1] - line[3]).abs() < 0.01;
    let count = |want: f64| {
        let same = |line: &&Line| ((line[0] - line[2]).abs() - want).abs() < 0.1;
        edges.iter().filter(level).filter(same).count()
    };
    check((count(80.0), count(68.0)) == (1, 1), || format!("{edges:?}"))?;
    Ok(())
}

#[test]
fn the_gap_round_a_cut_screw_shows_nothing_of_the_washer_below() -> Result<(), String> {
    let rings = paths("clamp.arcl", "o")?;
    let round = |r: &str| rings.iter().filter(|path| path.contains(&format!("A{r} {r}"))).count();
    check(
        (round("8.0000"), round("8.1000"), round("9.0000")) == (1, 0, 1),
        || format!("{rings:?}"),
    )?;
    let slits = lines("clamp.arcl", "o")?;
    let short = |line: &&Line| (line[0] - line[2]).hypot(line[1] - line[3]) < 1.2;
    check(slits.iter().filter(short).count() == 0, || format!("{slits:?}"))?;
    Ok(())
}

#[test]
fn a_taper_pin_hidden_under_a_cover_leaves_no_axis_on_the_cover() -> Result<(), String> {
    let chains = lines("pegged.arcl", "c")?;
    let upright = |line: &&Line| (line[0] - line[2]).abs() < 0.1 && (line[1] - line[3]).abs() > 20.0;
    let stray: Vec<&Line> = chains.iter().filter(upright).collect();
    check(stray.is_empty(), || format!("{stray:?}"))?;
    Ok(())
}
