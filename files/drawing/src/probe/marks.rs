use std::collections::BTreeMap;

use acadrust::EntityType;
use acadrust::entities::Dimension;
use arc_cad::P2;

use super::{Entry, Sheet, flat, hex, pair, tidy};
use crate::ink::{Kind, shape, stretch, worded};
use crate::label::labels;
use crate::page::{short, spot, stated};
use crate::review::more::broad;

const TEXT: f64 = 2.5;
const ARROW: f64 = 2.5;

fn kind(kind: Kind) -> (&'static str, String) {
    match kind {
        Kind::Along(turn) if turn.sin().abs() < 1e-6 => ("linear", " along x".to_owned()),
        Kind::Along(turn) if turn.cos().abs() < 1e-6 => ("linear", " along y".to_owned()),
        Kind::Along(_) => ("linear", String::new()),
        Kind::Radius => ("radius", String::new()),
        Kind::Diameter => ("diameter", String::new()),
        Kind::Angle => ("angle", String::new()),
        Kind::Arc => ("arc", " along the arc".to_owned()),
    }
}

fn span(kind: Kind, points: &[P2]) -> Option<f64> {
    let [a, b] = points else { return None };
    match kind {
        Kind::Along(turn) => Some(
            (b.x - a.x)
                .mul_add(turn.cos(), (b.y - a.y) * turn.sin())
                .abs(),
        ),
        Kind::Arc => Some(a.to(*b)),
        _ => None,
    }
}

struct Style {
    height: f64,
    arrow: f64,
}

fn style(sheet: &Sheet<'_>, name: &str) -> Style {
    let found = sheet
        .doc
        .dim_styles
        .iter()
        .find(|own| own.name.eq_ignore_ascii_case(name));
    let scale = found
        .map(|own| own.dimscale)
        .filter(|own| *own > 1e-9)
        .unwrap_or(1.0);
    let height = found.map(|own| own.dimtxt).filter(|own| *own > 1e-9);
    let arrow = found.map(|own| own.dimasz).filter(|own| *own > 1e-9);
    Style {
        height: height.unwrap_or(TEXT) * scale,
        arrow: arrow.unwrap_or(ARROW) * scale,
    }
}

fn dim(sheet: &Sheet<'_>, own: &Dimension) -> Option<Entry> {
    let (kind_is, points) = shape(own, flat)?;
    let base = own.base();
    let text = worded(own, kind_is, stretch(sheet.doc, &base.style_name));
    let real = own.measurement();
    let value = if kind_is == Kind::Angle {
        real
    } else {
        real * stretch(sheet.doc, &base.style_name)
    };
    let Style { height, arrow } = style(sheet, &base.style_name);
    let wide = broad(&text, height);
    let room = span(kind_is, &points);
    let fits = room.map(|room| wide + 2.0 * arrow <= room);
    let said = stated(&text);
    let (word, along) = kind(kind_is);
    let ends: Vec<String> = points.iter().map(|p| spot(*p)).collect();
    let other = said
        .filter(|own| kind_is != Kind::Angle && (own - value).abs() > 0.011)
        .map_or_else(String::new, |own| {
            format!(", says {} but measures {}", short(own), short(value))
        });
    let fit = match (fits, room) {
        (Some(true), _) => ", fits".to_owned(),
        (Some(false), Some(room)) => format!(
            ", crowded: text {} and arrows {} need more than the {} between",
            short(wide),
            short(2.0 * arrow),
            short(room)
        ),
        _ => String::new(),
    };
    let at = flat(base.text_middle_point);
    let layer = base.common.layer.clone();
    let handle = hex(base.common.handle);
    let shown = format!(
        "\"{text}\" {word}{along} {}, text at {}, h {}{other}{fit}, layer {layer}",
        ends.join(" to "),
        spot(at),
        short(height)
    );
    Some(Entry {
        kind: "dim",
        text: Some(text),
        at: Some(pair(at)),
        points: points.iter().map(|p| pair(*p)).collect(),
        height: Some(tidy(height)),
        value: Some(tidy(value)),
        stated: said.map(tidy),
        fits,
        layer: Some(layer),
        handle: Some(handle),
        shown,
        ..Entry::default()
    })
}

pub(super) fn dims(sheet: &Sheet<'_>) -> Vec<Entry> {
    let mut out = Vec::new();
    for (entity, space) in sheet.shown() {
        let EntityType::Dimension(own) = entity else {
            continue;
        };
        let Some(mut entry) = dim(sheet, own) else {
            continue;
        };
        entry.name = format!("dim{}", out.len() + 1);
        entry.layout = Some(space.name.clone());
        entry.shown = format!(
            "{}  {}, {}, #{}",
            entry.name,
            entry.shown,
            space.name,
            entry.handle.as_deref().unwrap_or("")
        );
        out.push(entry);
    }
    out
}

pub(super) fn balloons(sheet: &Sheet<'_>) -> Vec<Entry> {
    let found = labels(sheet.doc);
    let listed = |number: usize| {
        (!found.list.is_empty()).then(|| found.list.iter().any(|line| line.number == number))
    };
    let mut out = Vec::new();
    for own in &found.balloons {
        let layout = sheet.spaces.iter().find(|space| space.record == own.owner);
        let layout = layout.map_or_else(String::new, |space| space.name.clone());
        let key = own.key();
        let layer = sheet
            .doc
            .get_entity(key)
            .map_or_else(String::new, |entity| entity.common().layer.clone());
        let tips: Vec<String> = own.tips.iter().map(|p| spot(*p)).collect();
        let pointing = if tips.is_empty() {
            ", points at nothing".to_owned()
        } else {
            format!(", points at {}", tips.join(" and "))
        };
        let list = match listed(own.number) {
            Some(true) => ", in the parts list",
            Some(false) => ", not in the parts list",
            None => "",
        };
        let name = format!("balloon{}", own.number);
        let shown = format!(
            "{name}  at {}, h {}{pointing}{list}, layer {layer}, {layout}, #{}",
            spot(own.at),
            short(own.height),
            hex(key)
        );
        out.push(Entry {
            name,
            kind: "balloon",
            text: Some(own.number.to_string()),
            at: Some(pair(own.at)),
            points: own.tips.iter().map(|p| pair(*p)).collect(),
            height: Some(tidy(own.height)),
            number: Some(own.number),
            listed: listed(own.number),
            layer: Some(layer),
            layout: Some(layout),
            handle: Some(hex(key)),
            shown,
            ..Entry::default()
        });
    }
    out.sort_by_key(|entry| entry.number);
    out
}

fn joined(numbers: &[usize]) -> String {
    let words: Vec<String> = numbers.iter().map(ToString::to_string).collect();
    words.join(", ")
}

pub(super) fn gaps(rows: &[Entry]) -> String {
    let mut seen: BTreeMap<usize, usize> = BTreeMap::new();
    for number in rows.iter().filter_map(|entry| entry.number) {
        *seen.entry(number).or_default() += 1;
    }
    let Some(top) = seen.keys().next_back().copied() else {
        return String::new();
    };
    let missing: Vec<usize> = (1..=top).filter(|own| !seen.contains_key(own)).collect();
    let twice: Vec<usize> = seen
        .iter()
        .filter(|(_, count)| **count > 1)
        .map(|(own, _)| *own)
        .collect();
    let unlisted: Vec<usize> = rows
        .iter()
        .filter(|entry| entry.listed == Some(false))
        .filter_map(|entry| entry.number)
        .collect();
    let parts = [
        ("missing", missing),
        ("twice", twice),
        ("not in the parts list", unlisted),
    ];
    let said = parts
        .iter()
        .filter(|(_, numbers)| !numbers.is_empty())
        .map(|(word, numbers)| format!(", {word} {}", joined(numbers)));
    format!(", numbered 1 to {top}{}", said.collect::<String>())
}

fn named(rows: &[Entry], keep: impl Fn(&Entry) -> bool) -> Vec<&str> {
    rows.iter()
        .filter(|entry| keep(entry))
        .map(|entry| entry.name.as_str())
        .collect()
}

pub(super) fn tight(rows: &[Entry]) -> String {
    let crowded = named(rows, |entry| entry.fits == Some(false));
    let other = named(rows, |entry| {
        entry
            .stated
            .zip(entry.value)
            .is_some_and(|(said, real)| (said - real).abs() > 0.011)
            && entry
                .text
                .as_deref()
                .is_some_and(|text| !text.ends_with('\u{b0}'))
    });
    [("crowded", crowded), ("saying another value", other)]
        .iter()
        .filter(|(_, names)| !names.is_empty())
        .map(|(word, names)| format!(", {word} {}", names.join(", ")))
        .collect()
}
