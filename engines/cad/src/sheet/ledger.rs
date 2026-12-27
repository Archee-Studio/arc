use arc_design::{Node, Value};

use super::level;
use super::note::ERROR;
use super::whole::{Gap, Lack};
use super::{Note, View};
use crate::camera::Camera;
use crate::check::Told;
use crate::marks::{Frame, Size, Written};
use crate::paper::{Drawing, Item, STACK};
use crate::signs::{Look, Mark, shown};
use crate::steer::Steer;

pub(super) type Owners = Vec<(String, Vec<String>)>;

fn head(label: &str) -> &str {
    label.split(STACK).next().unwrap_or(label).trim()
}

fn short<'p>(root: &str, path: &'p str) -> &'p str {
    path.strip_prefix(root)
        .map_or(path, |rest| rest.trim_start_matches('.'))
}

pub(super) fn named(size: &Size) -> &str {
    let (Size::Span { label, .. }
    | Size::Round { label, .. }
    | Size::Angle { label, .. }
    | Size::Note { label, .. }) = size;
    head(label)
}

pub(super) fn cut(extra: Option<&str>, mend: impl FnOnce() -> String) -> String {
    extra.map_or_else(mend, |name| {
        format!("the view `{name}` cuts along them and finds no room at this scale; add it to cad.views to draw them at a smaller scale")
    })
}

pub(super) fn told(
    unseated: &[String],
    lost: &[String],
    fix: &str,
) -> impl Iterator<Item = String> {
    let seats = (!unseated.is_empty()).then(|| {
        format!(
            "no cut runs along the fitted seats {}; {fix}",
            unseated.join(", ")
        )
    });
    let sizes = (!lost.is_empty()).then(|| {
        format!(
            "{} sizes fit no chosen view: {}; add a view to show them",
            lost.len(),
            lost.join(", ")
        )
    });
    seats.into_iter().chain(sizes)
}

pub(super) fn seats(unseated: &[String], owners: &Owners, root: &str, fix: &str) -> Vec<Gap> {
    let fix = fix.replace("them", "it");
    let fix = format!("{fix}, or name it in a `dims` record");
    let of = |label: &String| {
        let paths = owners.iter().find(|(known, _)| known == label);
        let paths = paths.map(|(_, paths)| paths.iter().map(|path| short(root, path)));
        paths.map(|paths| paths.collect::<Vec<_>>().join(", "))
    };
    let said = |label: &String| match of(label).filter(|of| !of.is_empty()) {
        Some(of) => format!("{label} of {of} not shown"),
        None => format!("{label} not shown"),
    };
    let gaps = unseated
        .iter()
        .map(|label| Gap::new(Lack::Fit, said(label), &fix));
    gaps.collect()
}

pub(super) fn sizes(lost: &[String]) -> Vec<Gap> {
    let fix = "add a view that shows it, or a `dims` record that places it";
    let said = |label: &String| format!("{label} fits no chosen view, so it is not shown");
    lost.iter()
        .map(|label| Gap::new(Lack::Size, said(label), fix))
        .collect()
}

fn texts<'i>(items: &'i [Item], out: &mut Vec<&'i str>) {
    for item in items {
        match item {
            Item::Dim(dim) => out.push(&dim.label),
            Item::Radius(radius) => out.push(&radius.label),
            Item::Angle(angle) => out.push(&angle.label),
            Item::Words(words) => out.push(&words.text),
            Item::Sign(sign) => texts(&sign.parts, out),
            _ => {}
        }
    }
}

pub(super) fn whole(sizes: &[Size], bodies: usize) -> Vec<String> {
    let many = sizes.iter().filter(|_| bodies > 1);
    many.map(|size| named(size).to_owned()).collect()
}

pub(super) fn overall(sizes: &[String], items: &[Item]) -> Option<String> {
    let mut said = Vec::new();
    texts(items, &mut said);
    let mut lost: Vec<&str> = Vec::new();
    for label in sizes {
        if !lost.contains(&label.as_str()) && !said.iter().any(|text| text.contains(label.as_str()))
        {
            lost.push(label);
        }
    }
    (!lost.is_empty()).then(|| {
        format!(
            "{ERROR}the overall size {} of this assembly is on no view; add a view that shows it, a larger sheet, or a `dims` record that places it",
            lost.join(", ")
        )
    })
}

pub(super) fn dropped(views: &[View], items: &[Item]) -> Vec<Gap> {
    let mut said = Vec::new();
    texts(items, &mut said);
    let mut out: Vec<Gap> = Vec::new();
    let mut seen: Vec<&str> = Vec::new();
    for view in views {
        for size in &view.sizes {
            let label = named(size);
            if label.is_empty() || seen.contains(&label) {
                continue;
            }
            seen.push(label);
            if said.iter().any(|text| text.contains(label)) {
                continue;
            }
            out.push(Gap::new(
                Lack::Size,
                format!(
                    "{label} was given to the view `{}`, and the layout left it off",
                    view.name
                ),
                "give it room: a larger sheet, another scale, or a `dims` record that places it",
            ));
        }
    }
    out
}

fn height(words: &str) -> Option<&str> {
    let mut tokens = words.split([' ', '\u{a0}']);
    tokens.rfind(|token| token.chars().any(|c| c.is_ascii_digit()))
}

pub(super) fn media(root: &Node, items: &[Item], written: &Written) -> Vec<Gap> {
    let Ok(media) = level::read(root) else {
        return Vec::new();
    };
    if media.is_empty() {
        return Vec::new();
    }
    let chosen: Vec<&str> = match crate::wrap::sheet_hint(root, "views") {
        Some(Value::Text(name)) => vec![name],
        Some(Value::List(items)) => items.iter().filter_map(Value::text).collect(),
        _ => vec!["front", "top", "left"],
    };
    let mut said = Vec::new();
    texts(items, &mut said);
    let mut out = Vec::new();
    for medium in media {
        let noun = medium.noun();
        let pairs = medium.said();
        let drawn = |words: &str| {
            said.iter()
                .any(|text| text.len() > 2 && words.contains(text))
        };
        if !pairs.iter().any(|(words, _)| drawn(words)) {
            let has_across = chosen.iter().any(|name| {
                medium.shows(name)
                    && Camera::named(name).is_some_and(|cam| medium.across(&cam).is_some())
            });
            if has_across {
                out.push(Gap::new(
                    Lack::Oil,
                    format!(
                        "the {noun} levels are not drawn: a view looks across the room, but the level lines or labels were occluded or clipped"
                    ),
                    "widen or add a `cad.open` breakout over the chamber, or add a `section_front` view",
                ));
            } else {
                out.push(Gap::new(
                    Lack::Oil,
                    format!(
                        "the {noun} levels are not drawn: no chosen view looks across the room"
                    ),
                    "add a `front` or `section_front` view",
                ));
            }
            continue;
        }
        let near = |value: f64| {
            let dim = |item: &Item| matches!(item, Item::Dim(dim) if (dim.value - value.abs()).abs() < 0.05);
            items.iter().any(dim)
        };
        let shown = |words: &str| {
            let number = height(words);
            number.is_some_and(|number| said.iter().any(|text| text.contains(number)))
        };
        let bare: Vec<String> = pairs
            .iter()
            .filter(|(words, at)| !shown(words) && !near(*at))
            .map(|(_, at)| written.length(*at))
            .collect();
        if !bare.is_empty() {
            out.push(Gap::new(
                Lack::Oil,
                format!(
                    "{noun} level lines have no height ({} mm)",
                    bare.join(" and ")
                ),
                "give the levels room in a `front` or `section_front` view, or a `dims` record for each height",
            ));
        }
    }
    out
}

pub(super) fn rows(lost: &[String], root: &str) -> Vec<Gap> {
    let fix = "give it a part of the design, or join it to one";
    lost.iter()
        .map(|path| {
            let what = format!("parts list: no row for {}", short(root, path));
            Gap::new(Lack::Row, what, fix)
        })
        .collect()
}

pub(super) fn unseen(numbers: &[String], root: &str) -> Option<(Told, Gap)> {
    if numbers.is_empty() {
        return None;
    }
    let fix = "lay one open in an outside view with cad = { views = [\"front\"], open = [{ of = \"part\", view = \"front\" }] }, or cut through it with cad.sections";
    let said = format!(
        "no chosen view shows the parts numbered {}, so they have no number",
        numbers.join(", ")
    );
    let told = Told::fault(root, format!("{said}; {fix}"));
    Some((told, Gap::new(Lack::Number, said, fix)))
}

pub(super) fn part_layers(root: &Node, parts: &mut [Drawing]) -> Vec<Note> {
    let mut notes = Vec::new();
    let mut checked = Vec::new();
    for part in parts {
        let stripped: Vec<&str> = part
            .part
            .split('.')
            .map(|seg| seg.split('#').next().unwrap_or(seg))
            .collect();
        let full = stripped.join(".");
        let local = full
            .strip_prefix(root.path.as_str())
            .unwrap_or(full.as_str())
            .trim_start_matches('.');
        let mut cursor = local;
        let mut found = None;
        loop {
            let node = if cursor.is_empty() {
                Some(root)
            } else {
                root.find(cursor)
            };
            if let Some(node) = node
                && let Some(cad) = node.fact("cad")
                && cad.field("layer").is_some()
            {
                match Steer::read(cad) {
                    Ok(steer) => {
                        found = steer.layer;
                        break;
                    }
                    Err(err) => {
                        if !checked.contains(&node.path) {
                            checked.push(node.path.clone());
                            notes.push(Note(format!("{}.cad.layer: {err}", node.path)));
                        }
                        break;
                    }
                }
            }
            let Some((parent, _)) = cursor.rsplit_once('.') else {
                if !cursor.is_empty() {
                    cursor = "";
                    continue;
                }
                break;
            };
            cursor = parent;
        }
        part.layer = found;
    }
    notes
}

pub(super) fn share(views: &mut [View], marks: Vec<Mark>, turn: f64) -> (Vec<Note>, Vec<Gap>) {
    let mut lost = Vec::new();
    let mut gaps = Vec::new();
    for mark in marks {
        let pinned = mark.steer.view.as_deref();
        let best = views
            .iter_mut()
            .filter(|view| view.name != "iso")
            .filter(|view| pinned.is_none_or(|wanted| wanted == view.name))
            .map(|view| {
                let frame = Frame {
                    camera: view.camera,
                    scale: 1.0,
                    turn,
                };
                let strokes = frame.strokes(&view.strokes);
                let score = shown(&frame, &strokes, &mark);
                let detail = pinned.is_none()
                    && view.name.starts_with("detail ")
                    && !matches!(mark.look, Look::Datum(_))
                    && score >= 3;
                let cut = view.at.is_none_or(|at| mark.site.crosses(at));
                ((cut, score, detail), view)
            })
            .filter(|((_, score, _), _)| *score > 0)
            .reduce(|a, b| if b.0 > a.0 { b } else { a });
        match best {
            Some((_, view)) => view.marks.push(mark),
            None => {
                let what = match pinned {
                    Some(wanted) => format!(
                        "view `{wanted}` does not show {}, so its mark is left out",
                        mark.name
                    ),
                    None => format!(
                        "no chosen view shows {}, so its mark is left out",
                        mark.name
                    ),
                };
                lost.push(Note(format!("{what}; add a view")));
                gaps.push(Gap::new(
                    Lack::Mark,
                    what,
                    "add a view that shows the surface",
                ));
            }
        }
    }
    (lost, gaps)
}

#[cfg(test)]
#[path = "ledger.test.rs"]
mod tests;
