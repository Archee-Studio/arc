use std::fs;

use arc_paper::model;

const DATA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/");

type Placed = (f64, f64, String);

fn words(file: &str) -> Result<Vec<Placed>, String> {
    let read = |file: &str| fs::read_to_string(format!("{DATA}{file}")).ok();
    let svg = model(file, &read)
        .map(|model| model.draw().svg())
        .map_err(|err| err.to_string())?;
    let value = |text: &str, name: &str| {
        let (_, rest) = text.split_once(&format!("{name}=\""))?;
        rest.split_once('"')?.0.parse::<f64>().ok()
    };
    let word = |text: &str| {
        let (head, body) = text.split_once('>')?;
        Some((value(head, " x")?, value(head, " y")?, body.split_once('<')?.0.to_owned()))
    };
    Ok(svg.split("<text").skip(1).filter_map(word).collect())
}

fn at<'w>(words: &'w [Placed], start: &str) -> Result<&'w Placed, String> {
    let found = words.iter().find(|(_, _, text)| text.starts_with(start));
    found.ok_or_else(|| format!("`{start}` is not on the sheet: {words:?}"))
}

#[test]
fn a_cut_from_above_through_the_joint_has_no_title_by_itself() -> Result<(), String> {
    let words = words("box.arcl")?;
    let titled = words.iter().find(|(_, _, text)| text.contains("removed") || text.contains("SECTION"));
    titled.map_or(Ok(()), |found| Err(format!("{found:?}")))
}

fn check(ok: bool, msg: impl FnOnce() -> String) -> Result<(), String> {
    if ok { Ok(()) } else { Err(msg()) }
}

#[test]
fn bought_parts_bring_a_column_for_their_standard() -> Result<(), String> {
    let words = words("box.arcl")?;
    let (head, bolt, washer) = (at(&words, "STANDARD")?, at(&words, "ISO 4014")?, at(&words, "DIN 127")?);
    check(
        (head.0 - bolt.0).abs() < 1e-6 && (head.0 - washer.0).abs() < 1e-6,
        || format!("{head:?} {bolt:?} {washer:?}"),
    )?;
    Ok(())
}

#[test]
fn a_note_goes_on_under_its_text_and_not_under_its_number() -> Result<(), String> {
    let words = words("box.arcl")?;
    let (first, second) = (at(&words, "1. Fill")?, at(&words, "before the first")?);
    check(second.0 > first.0 + 2.0, || format!("{first:?} {second:?}"))?;
    Ok(())
}

#[test]
fn a_table_asked_for_at_the_top_right_stands_there() -> Result<(), String> {
    let words = words("box.arcl")?;
    let table = at(&words, "Power, kW")?;
    check(table.0 > 500.0 && table.1 < 30.0, || format!("{table:?}"))?;
    Ok(())
}
