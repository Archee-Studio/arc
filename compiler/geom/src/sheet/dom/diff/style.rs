use std::collections::{HashMap, HashSet};

use super::super::super::{Layer, Look, Sheet, Viewport};
use super::super::say::{self, EXACT, count, num, quote};
use super::super::{TEXT_MOST, layer};
use super::{Change, SAME, Side};

pub(super) fn restyled(
    was: &Side<'_>,
    now: &Side<'_>,
    own: &Change<'_>,
    renamed: &HashMap<&str, &str>,
) -> Vec<String> {
    let mut out = Vec::new();
    let (old, new) = (layer(was.sheet, own.was), layer(now.sheet, own.now));
    if old != new && renamed.get(old) != Some(&new) {
        out.push(format!(
            "layer {} => {}",
            quote(old, TEXT_MOST),
            quote(new, TEXT_MOST)
        ));
    }
    let Look {
        handle: _,
        layer: _,
        color,
        linetype,
        lineweight,
        stretch,
    } = &own.was.look;
    let look = &own.now.look;
    if *color != look.color {
        out.push(format!(
            "color {} => {}",
            say::color(color.as_ref()),
            say::color(look.color.as_ref())
        ));
    }
    if *linetype != look.linetype {
        let told = |name: &Option<String>| {
            name.as_ref()
                .map_or_else(|| "by layer".to_owned(), |name| quote(name, TEXT_MOST))
        };
        out.push(format!(
            "linetype {} => {}",
            told(linetype),
            told(&look.linetype)
        ));
    }
    if *lineweight != look.lineweight {
        out.push(format!(
            "weight {} => {}",
            say::weight(*lineweight),
            say::weight(look.lineweight)
        ));
    }
    let (old, new) = (stretch.unwrap_or(1.0), look.stretch.unwrap_or(1.0));
    if (old - new).abs() > SAME {
        out.push(format!(
            "linetype scale {} => {}",
            num(old, EXACT),
            num(new, EXACT)
        ));
    }
    out
}

pub(super) fn renamed<'a>(was: &'a Sheet, now: &'a Sheet) -> HashMap<&'a str, &'a str> {
    let names = |sheet: &'a Sheet| -> HashSet<&'a str> {
        sheet.layers.iter().map(|own| own.name.as_str()).collect()
    };
    let (old, new) = (names(was), names(now));
    if was.layers.len() != now.layers.len() {
        return HashMap::new();
    }
    was.layers
        .iter()
        .zip(&now.layers)
        .filter(|(a, b)| !new.contains(a.name.as_str()) && !old.contains(b.name.as_str()))
        .map(|(a, b)| (a.name.as_str(), b.name.as_str()))
        .collect()
}

fn styled(own: &Layer) -> [String; 5] {
    let Layer {
        name: _,
        color,
        linetype,
        lineweight,
        off,
        locked,
    } = own;
    let told = |yes: bool, a: &str, b: &str| if yes { a } else { b }.to_owned();
    [
        format!("color {}", say::color(Some(color))),
        format!("linetype {}", quote(linetype, TEXT_MOST)),
        lineweight.map_or_else(
            || "weight by default".to_owned(),
            |own| format!("weight {}", say::weight(Some(own))),
        ),
        told(*off, "off", "on"),
        told(*locked, "locked", "unlocked"),
    ]
}

pub(super) fn layers(was: &Sheet, now: &Sheet, names: &HashMap<&str, &str>) -> Vec<String> {
    let mut out = Vec::new();
    let find = |sheet: &'_ Sheet, name: &str| -> Option<Layer> {
        sheet.layers.iter().find(|own| own.name == name).cloned()
    };
    for old in &was.layers {
        let name = quote(&old.name, TEXT_MOST);
        let next = names.get(old.name.as_str()).copied();
        if let Some(next) = next {
            out.push(format!(
                "~ layer {name} is now named {}",
                quote(next, TEXT_MOST)
            ));
        }
        let Some(new) = find(now, next.unwrap_or(&old.name)) else {
            out.push(format!("- layer {name}"));
            continue;
        };
        let steps: Vec<String> = styled(old)
            .into_iter()
            .zip(styled(&new))
            .filter(|(a, b)| a != b)
            .map(|(a, b)| format!("{a} => {b}"))
            .collect();
        if !steps.is_empty() {
            let name = quote(&new.name, TEXT_MOST);
            out.push(format!("~ layer {name}: {}", steps.join("; ")));
        }
    }
    let known: HashSet<&str> = names.values().copied().collect();
    for new in &now.layers {
        if find(was, &new.name).is_none() && !known.contains(new.name.as_str()) {
            out.push(format!(
                "+ layer {}: {}",
                quote(&new.name, TEXT_MOST),
                styled(new).join(", ")
            ));
        }
    }
    out
}

fn windows(sheet: &Sheet, names: &HashMap<&str, &str>) -> Vec<(Viewport, Vec<String>)> {
    let named = |index: &u32| -> String {
        let own = usize::try_from(*index).ok();
        let own = own.and_then(|index| sheet.layers.get(index));
        let own = own.map_or("", |own| own.name.as_str());
        names.get(own).copied().unwrap_or(own).to_owned()
    };
    sheet
        .viewports
        .iter()
        .map(|port| {
            let mut frozen: Vec<String> = port.frozen.iter().map(named).collect();
            frozen.sort_unstable();
            let bare = Viewport {
                frozen: Vec::new(),
                ..port.clone()
            };
            (bare, frozen)
        })
        .collect()
}

pub(super) fn settings(was: &Sheet, now: &Sheet, names: &HashMap<&str, &str>) -> Vec<String> {
    let mut out = Vec::new();
    for (word, old, new) in [
        ("units", &was.units, &now.units),
        ("layout", &was.layout, &now.layout),
    ] {
        if old != new {
            out.push(format!(
                "~ {word} {} => {}",
                quote(old, TEXT_MOST),
                quote(new, TEXT_MOST)
            ));
        }
    }
    let joined = |all: &[String]| -> String {
        let all: Vec<String> = all.iter().map(|own| quote(own, TEXT_MOST)).collect();
        all.join(" ")
    };
    if was.views != now.views {
        out.push(format!(
            "~ layouts {} => {}",
            joined(&was.views),
            joined(&now.views)
        ));
    }
    let (old, new) = (windows(was, names), windows(now, &HashMap::new()));
    if old != new {
        out.push(format!(
            "~ {} changed",
            count(was.viewports.len().max(now.viewports.len()), "viewport")
        ));
    }
    if was.linetypes != now.linetypes || was.paper_dashes != now.paper_dashes {
        out.push("~ the file's linetype patterns changed".to_owned());
    }
    if was.skipped != now.skipped {
        let many = |sheet: &Sheet| -> u64 {
            let all = sheet.skipped.iter().map(|(_, many)| u64::from(*many));
            all.fold(0, u64::saturating_add)
        };
        out.push(format!(
            "~ entities the reader could not read: {} => {}",
            many(was),
            many(now)
        ));
    }
    out
}
