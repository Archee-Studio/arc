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

fn dashes(svg: &str) -> Vec<Line> {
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
        .filter(|[ax, ay, bx, by]| (ay - by).abs() < 1e-6 && (ax - bx).abs() < 3.25)
        .map(|[ax, ay, bx, _]| [ax.min(bx) - left, floor - ay, ax.max(bx) - left, floor - ay])
        .filter(|[from, y, to, _]| *y > 0.0 && *y < 120.0 && *to > -50.0 && *from < 200.0)
        .collect()
}

fn wall(y: f64) -> f64 {
    if y > 34.0 { 10.0 - (y - 34.0) } else { 10.0 }
}

fn stick(y: f64) -> (f64, f64) {
    let slope = 73.0 / 62.0;
    (36.0 - (y - 28.0) * slope, 40.0 - (y - 31.0) * slope)
}

#[test]
fn water_fills_the_empty_space_up_to_wall_floor_and_stick() -> Result<(), String> {
    let found = dashes(&sheet(|text| text)?);
    let mut rows: Vec<f64> = found.iter().map(|line| line[1]).collect();
    rows.sort_by(f64::total_cmp);
    rows.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
    assert!(rows.len() > 12, "{rows:?}");
    assert!(rows.iter().all(|y| *y < 70.0 - 1.2 && (y - 58.0).abs() > 1.2), "{rows:?}");
    assert!(rows.windows(2).all(|pair| pair[1] - pair[0] < 8.1), "{rows:?}");
    for [from, y, to, _] in &found {
        let floor = 16.0 + (to - 10.0) * 8.0 / 180.0;
        assert!(*from > wall(*y) - 1e-3 && *y > floor, "{from} {y} {to}");
        assert!(to - from > 1.0 - 1e-3, "a stump at {from} {y}");
        let (near, far) = stick(*y);
        assert!(*y < 31.0 || *to < near + 1e-2 || *from > far - 1e-2, "{from} {y} {to} in the stick");
    }
    for y in rows.iter().filter(|y| **y > 31.0) {
        let own = found.iter().filter(|line| (line[1] - y).abs() < 1e-6);
        let (left, right): (Vec<&Line>, Vec<&Line>) = own.partition(|line| line[2] < stick(*y).1);
        let (near, far) = stick(*y);
        let first = |lines: &[&Line]| lines.iter().map(|line| line[0]).fold(f64::MAX, f64::min);
        let last = left.iter().map(|line| line[2]).fold(f64::MIN, f64::max);
        assert!(first(&left) - wall(*y) < REACH, "{y}: a gap at the wall");
        assert!(near - last < REACH, "{y}: a gap before the stick");
        assert!(first(&right) - far < REACH, "{y}: a gap behind the stick");
    }
    let exact = found.iter().filter(|line| (line[0] - wall(line[1])).abs() < 1e-3).count();
    assert!(exact > 1, "{exact}");
    let lowest = rows.first().copied().unwrap_or(f64::MAX);
    assert!(lowest < 16.0 + 4.2, "{lowest}");
    Ok(())
}

#[test]
fn a_tank_without_its_plug_holds_no_water() -> Result<(), String> {
    let dry = |text: String| {
        let kept = text.split_once("    join plug on tank").map_or("", |(kept, _)| kept);
        format!("{}}}\n", kept.replace("    plug = Plug()\n", ""))
    };
    let found = dashes(&sheet(dry)?);
    assert!(found.is_empty(), "{found:?}");
    Ok(())
}

#[test]
fn the_words_of_both_levels_stand_on_one_line_each() -> Result<(), String> {
    let svg = sheet(|text| text)?;
    for words in ["Highest water level", "Lowest water level"] {
        assert_eq!(svg.matches(words).count(), 1, "{words}");
    }
    Ok(())
}
