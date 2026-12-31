use std::fs;

use arc_paper::model;

const DATA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/");

const REACH: f64 = 3.2 + 1.2 * 73.0 / 62.0 + 1e-3;

type Line = [f64; 4];

fn lines(svg: &str, class: &str) -> Vec<Line> {
    svg.split("<path class=\"")
        .filter_map(|rest| rest.strip_prefix(class)?.split_once("d=\"M"))
        .filter_map(|(_, rest)| {
            let (path, _) = rest.split_once('"')?;
            let (from, to) = path.split_once('L')?;
            let pair = |text: &str| {
                let (x, y) = text.trim().split_once(' ')?;
                Some((x.parse::<f64>().ok()?, y.parse::<f64>().ok()?))
            };
            let ((ax, ay), (bx, by)) = (pair(from)?, pair(to)?);
            Some([ax, ay, bx, by])
        })
        .collect()
}

fn sheet(edit: impl Fn(String) -> String) -> Result<String, String> {
    let read = |file: &str| fs::read_to_string(format!("{DATA}{file}")).ok().map(&edit);
    model("station.arcl", &read)
        .map(|model| model.draw().svg())
        .map_err(|err| err.to_string())
}

fn thin_lines(svg: &str) -> Vec<Line> {
    let outline = lines(svg, "o\"");
    let base = outline
        .iter()
        .filter(|[ax, ay, bx, by]| (ay - by).abs() < 1e-6 && ((ax - bx).abs() - 200.0).abs() < 1e-3)
        .max_by(|a, b| a[1].total_cmp(&b[1]));
    let Some([ax, floor, bx, _]) = base else {
        return Vec::new();
    };
    let left = ax.min(*bx);
    lines(svg, "t\"")
        .into_iter()
        .filter(|[_, ay, _, by]| (ay - by).abs() < 1e-6)
        .map(|[ax, ay, bx, _]| [ax.min(bx) - left, floor - ay, ax.max(bx) - left, floor - ay])
        .filter(|[from, y, to, _]| *y > 0.0 && *y < 120.0 && *to > -50.0 && *from < 200.0)
        .collect()
}

fn level_dashes(svg: &str) -> Vec<Line> {
    thin_lines(svg)
        .into_iter()
        .filter(|[from, _, to, _]| to - from >= 5.0)
        .collect()
}

fn is_level_stub(line: &Line, longs: &[Line]) -> bool {
    longs.iter().any(|long| {
        (long[1] - line[1]).abs() < 1e-6
            && ((line[0] - (long[2] + 1.2)).abs() < 1e-3
                || (long[0] - (line[2] + 1.2)).abs() < 1e-3)
    })
}

fn dashes(svg: &str) -> Vec<Line> {
    let all = thin_lines(svg);
    let longs: Vec<Line> = all
        .iter()
        .copied()
        .filter(|[from, _, to, _]| to - from >= 5.0)
        .collect();
    all.into_iter()
        .filter(|line| line[2] - line[0] < 4.2 && !is_level_stub(line, &longs))
        .collect()
}

fn wall(y: f64) -> f64 {
    if y > 34.0 { 10.0 - (y - 34.0) } else { 10.0 }
}

fn stick(y: f64) -> (f64, f64) {
    let slope = 73.0 / 62.0;
    (36.0 - (y - 28.0) * slope, 40.0 - (y - 31.0) * slope)
}

fn check(ok: bool, msg: impl FnOnce() -> String) -> Result<(), String> {
    if ok { Ok(()) } else { Err(msg()) }
}

#[test]
fn water_fills_the_empty_space_up_to_wall_floor_and_stick() -> Result<(), String> {
    let svg = sheet(|text| text)?;
    let found = dashes(&svg);
    let longs = level_dashes(&svg);
    let mut rows: Vec<f64> = found.iter().map(|line| line[1]).collect();
    rows.sort_by(f64::total_cmp);
    rows.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
    check(rows.len() > 12, || format!("{rows:?}"))?;
    check(rows.iter().all(|y| *y < 70.0 - 1.2 && (y - 58.0).abs() > 1.2), || format!("{rows:?}"))?;
    for level in [58.0, 70.0] {
        check(
            longs.iter().any(|line| (line[1] - level).abs() < 1e-6),
            || format!("missing long level dash at {level}: {longs:?}"),
        )?;
    }
    check(rows.windows(2).all(|pair| matches!(pair, [a, b] if b - a < 8.1)), || format!("{rows:?}"))?;
    for [from, y, to, _] in &found {
        let floor = 16.0 + (to - 10.0) * 8.0 / 180.0;
        check(*from > wall(*y) - 1e-3 && *y > floor, || format!("{from} {y} {to}"))?;
        check(to - from > 0.35 - 1e-3, || format!("a stump at {from} {y}"))?;
        let (near, far) = stick(*y);
        check(*y < 31.0 || *to < near + 1e-2 || *from > far - 1e-2, || format!("{from} {y} {to} in the stick"))?;
    }
    for y in rows.iter().filter(|y| **y > 31.0) {
        let own = found.iter().filter(|line| (line[1] - y).abs() < 1e-6);
        let (left, right): (Vec<&Line>, Vec<&Line>) = own.partition(|line| line[2] < stick(*y).1);
        let (near, far) = stick(*y);
        let first = |lines: &[&Line]| lines.iter().map(|line| line[0]).fold(f64::MAX, f64::min);
        let last = left.iter().map(|line| line[2]).fold(f64::MIN, f64::max);
        check(first(&left) - wall(*y) < REACH, || format!("{y}: a gap at the wall"))?;
        check(near - last < REACH, || format!("{y}: a gap before the stick"))?;
        check(first(&right) - far < REACH, || format!("{y}: a gap behind the stick"))?;
    }
    let exact = found.iter().filter(|line| (line[0] - wall(line[1])).abs() < 1e-3).count();
    check(exact > 1, || format!("{exact}"))?;
    let lowest = rows.first().copied().unwrap_or(f64::MAX);
    check(lowest < 16.0 + 4.2, || format!("{lowest}"))?;
    Ok(())
}

#[test]
fn a_tank_without_its_plug_holds_no_water() -> Result<(), String> {
    let dry = |text: String| {
        let kept = text.split_once("    join plug on tank").map_or("", |(kept, _)| kept);
        format!("{}}}\n", kept.replace("    plug = Plug()\n", ""))
    };
    let found = dashes(&sheet(dry)?);
    check(found.is_empty(), || format!("{found:?}"))?;
    Ok(())
}

#[test]
fn the_words_of_both_levels_stand_on_one_line_each() -> Result<(), String> {
    let svg = sheet(|text| text)?;
    for words in ["Highest water level", "Lowest water level"] {
        check(svg.matches(words).count() == 1, || words.to_owned())?;
    }
    Ok(())
}
