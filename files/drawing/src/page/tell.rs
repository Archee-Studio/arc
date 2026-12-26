use std::f64::consts::TAU;
use std::fmt::Write as _;

use arc_cad::{Ink, P2, Path2};
use serde::Serialize;

use super::{Body, Page, Seen, Thing, short};
use crate::ink::Kind;
use crate::ring::extent;

#[derive(Debug, Default, Serialize)]
pub struct Row {
    pub name: String,
    pub kind: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scale: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub origin: Option<[f64; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<[f64; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<&'static str>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub points: Vec<[f64; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub centre: Option<[f64; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub radius: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub angles: Option<[f64; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stated: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub drawn: Option<f64>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub on: Vec<String>,
    #[serde(skip)]
    pub shown: String,
}

fn tidy(value: f64) -> f64 {
    let value = (value * 1e3).round() / 1e3;
    if value == 0.0 { 0.0 } else { value }
}

fn pair(p: P2) -> [f64; 2] {
    [tidy(p.x), tidy(p.y)]
}

pub(crate) fn spot(p: P2) -> String {
    format!("[{}, {}]", short(p.x), short(p.y))
}

pub(crate) const fn ink(ink: Ink) -> &'static str {
    match ink {
        Ink::Outline => "visible",
        Ink::Hidden => "hidden",
        Ink::Center => "centre",
        Ink::Thin => "thin",
        _ => "other",
    }
}

fn turn(from: f64, sweep: f64) -> [f64; 2] {
    let (a, b) = if sweep < 0.0 {
        (from + sweep, from)
    } else {
        (from, from + sweep)
    };
    let low = a.rem_euclid(TAU).to_degrees();
    let low = if low > 360.0 - 1e-3 { 0.0 } else { low };
    [tidy(low), tidy(low + (b - a).to_degrees())]
}

pub(crate) fn path(path: &Path2) -> String {
    match path {
        Path2::Line(a, b) => format!("line {} to {}", spot(*a), spot(*b)),
        Path2::Arc {
            center,
            radius,
            sweep,
            ..
        } if sweep.abs() > TAU - 1e-6 => {
            format!("circle at {}, d = {}", spot(*center), short(2.0 * radius))
        }
        Path2::Arc {
            center,
            radius,
            from,
            sweep,
        } => {
            let [a, b] = turn(*from, *sweep);
            format!(
                "arc at {}, r = {}, {} to {} deg, {} to {}",
                spot(*center),
                short(*radius),
                short(a),
                short(b),
                spot(path.at(0.0)),
                spot(path.at(1.0))
            )
        }
        Path2::Ellipse {
            center,
            major,
            ratio,
            ..
        } => {
            let long = major.to(P2::default());
            format!(
                "ellipse at {}, {} x {}, {} to {}",
                spot(*center),
                short(2.0 * long),
                short(2.0 * long * ratio),
                spot(path.at(0.0)),
                spot(path.at(1.0))
            )
        }
        other => format!(
            "curve {} over {} to {}",
            spot(other.at(0.0)),
            spot(other.at(0.5)),
            spot(other.at(1.0))
        ),
    }
}

fn fill(row: &mut Row, own: &Path2) {
    match own {
        Path2::Line(a, b) => row.points = vec![pair(*a), pair(*b)],
        Path2::Arc {
            center,
            radius,
            from,
            sweep,
        } => {
            row.centre = Some(pair(*center));
            row.radius = Some(tidy(*radius));
            if sweep.abs() < TAU - 1e-6 {
                row.angles = Some(turn(*from, *sweep));
                row.points = vec![pair(own.at(0.0)), pair(own.at(1.0))];
            }
        }
        other => {
            row.points = (0..=16)
                .map(|step| pair(other.at(f64::from(step) / 16.0)))
                .collect();
        }
    }
}

fn row(seen: &Seen, thing: &Thing) -> Row {
    let mut out = Row {
        name: format!("{}.{}", seen.name, thing.name),
        on: thing.on.clone(),
        ..Row::default()
    };
    let on = if thing.on.is_empty() {
        String::new()
    } else {
        format!(" on {}", thing.on.join(" and "))
    };
    let said = match &thing.body {
        Body::Path(own) => {
            out.kind = match own {
                Path2::Line(..) => "line",
                Path2::Arc { .. } if own.closed() => "circle",
                Path2::Arc { .. } => "arc",
                Path2::Ellipse { .. } => "ellipse",
                _ => "curve",
            };
            out.line = Some(ink(thing.ink));
            fill(&mut out, own);
            path(own)
        }
        Body::Outline(paths) => {
            out.kind = "outline";
            out.points = paths.iter().map(|own| pair(own.at(0.0))).collect();
            let steps = paths.iter().map(|own| match own {
                Path2::Arc { radius, .. } if own.closed() => {
                    format!("circle d = {}", short(2.0 * radius))
                }
                Path2::Arc { radius, sweep, .. } => {
                    let way = if *sweep < 0.0 { "hollow " } else { "" };
                    format!("{} {way}r = {}", spot(own.at(0.0)), short(*radius))
                }
                _ => spot(own.at(0.0)),
            });
            format!("closed, {}", steps.collect::<Vec<_>>().join(" "))
        }
        Body::Size {
            kind,
            value,
            stated,
            spots,
        } => {
            out.kind = "size";
            out.text = Some(thing.text.clone());
            out.stated = *stated;
            out.drawn = Some(tidy(*value));
            out.points = spots.iter().map(|p| pair(*p)).collect();
            let ends: Vec<String> = spots.iter().map(|p| spot(*p)).collect();
            let along = match kind {
                Kind::Along(turn) if turn.sin().abs() < 1e-6 => " along x",
                Kind::Along(turn) if turn.cos().abs() < 1e-6 => " along y",
                Kind::Arc => " along the arc",
                _ => "",
            };
            let drawn = match stated {
                Some(own) if *kind != Kind::Angle && (own - value).abs() > 0.011 => {
                    format!(", drawn as {}", short(*value))
                }
                _ => String::new(),
            };
            format!("\"{}\"{along} {}{drawn}{on}", thing.text, ends.join(" to "))
        }
        Body::Note { at, pointed } => {
            out.kind = "note";
            out.text = Some(thing.text.clone());
            out.points = vec![pair(*at)];
            let word = if *pointed { "points at" } else { "near" };
            let text = thing.text.replace('\n', " / ");
            format!("\"{text}\" {word} {}{on}", spot(*at))
        }
    };
    out.shown = format!("{}  {said}", thing.name);
    out
}

fn counted(count: usize, word: &str) -> Option<String> {
    match count {
        0 => None,
        1 => Some(format!("1 {word}")),
        _ => Some(format!("{count} {word}s")),
    }
}

impl Page {
    fn beside(&self, index: usize) -> Option<String> {
        let own = &self.views.get(index)?.view.area;
        let near = |a: f64, b: f64| (a - b).abs() < 0.01 * (own.wide() + own.high());
        self.real()
            .filter(|(other, _)| *other < index)
            .find_map(|(_, seen)| {
                let one = seen.view.area;
                if near(one.low.x, own.low.x) && near(one.high.x, own.high.x) {
                    let word = if own.low.y < one.low.y {
                        "below"
                    } else {
                        "above"
                    };
                    return Some(format!("{word} {}, same x", seen.name));
                }
                if near(one.low.y, own.low.y) && near(one.high.y, own.high.y) {
                    let word = if own.low.x < one.low.x {
                        "left"
                    } else {
                        "right"
                    };
                    return Some(format!("{word} of {}, same y", seen.name));
                }
                None
            })
    }

    fn head(&self, index: usize, seen: &Seen) -> Row {
        let low = seen.view.area.low;
        let lines = |ink: Ink| Self::count(seen, ink);
        let words = |word: &str| {
            let own = seen.things.iter();
            own.filter(|thing| thing.name.starts_with(word)).count()
        };
        let mut facts: Vec<String> = [
            counted(lines(Ink::Outline), "visible line"),
            counted(lines(Ink::Hidden), "hidden line"),
            counted(seen.view.centers.len(), "centre line"),
            counted(words("size"), "size"),
            counted(words("note"), "note"),
        ]
        .into_iter()
        .flatten()
        .collect();
        if lines(Ink::Hidden) == 0 && !seen.table {
            facts.push("no hidden lines".to_owned());
        }
        if !seen.view.fills.is_empty() {
            facts.push("hatched, so a section".to_owned());
        }
        facts.extend(self.beside(index).filter(|_| !seen.table));
        if (seen.scale - self.scale.unwrap_or(1.0)).abs() > 1e-9 {
            facts.push(format!("own scale, 1 unit = {} mm", short(seen.scale)));
        }
        Row {
            name: seen.name.clone(),
            kind: if seen.table { "table" } else { "view" },
            scale: Some(seen.scale),
            origin: Some(pair(low)),
            size: Some([tidy(seen.wide()), tidy(seen.high())]),
            shown: format!(
                "{}  {} x {} mm at {} on the sheet: {}",
                seen.name,
                short(seen.wide()),
                short(seen.high()),
                spot(low),
                facts.join(", ")
            ),
            ..Row::default()
        }
    }

    fn sheet(&self) -> Vec<Row> {
        let scale = match self.scale {
            Some(scale) if (scale - 1.0).abs() < 1e-9 => {
                "drawn full size, as its sizes say".to_owned()
            }
            Some(scale) => format!(
                "1 unit on the sheet is {} mm, as its sizes say",
                short(scale)
            ),
            None => "no size says the scale, so 1 unit was taken as 1 mm".to_owned(),
        };
        let mut out = vec![Row {
            name: "sheet".to_owned(),
            kind: "sheet",
            scale: Some(self.scale.unwrap_or(1.0)),
            shown: format!(
                "{}: {}, {scale}; places are mm from the lower left corner of each view",
                self.file,
                counted(self.real().count(), "view").unwrap_or_else(|| "no views".to_owned()),
            ),
            ..Row::default()
        }];
        let views = self.views.iter().enumerate();
        out.extend(views.map(|(index, seen)| self.head(index, seen)));
        for (index, word) in self.words.iter().enumerate() {
            let place = if word.paper { " on the paper" } else { "" };
            out.push(Row {
                name: format!("word{}", index + 1),
                kind: "word",
                text: Some(word.text.clone()),
                points: vec![pair(word.at)],
                shown: format!(
                    "word{}  \"{}\" at {}{place}",
                    index + 1,
                    word.text.replace('\n', " / "),
                    spot(word.at)
                ),
                ..Row::default()
            });
        }
        for (name, count) in &self.drawing.other {
            out.push(Row {
                name: "unread".to_owned(),
                kind: "unread",
                text: Some((*name).to_owned()),
                shown: format!("not listed: {count} {}", name.to_lowercase()),
                ..Row::default()
            });
        }
        out
    }

    pub(crate) fn pick(&self, name: &str) -> Result<(usize, &Seen), String> {
        let found = self.views.iter().enumerate();
        let mut found = found.filter(|(_, seen)| seen.name == name);
        found.next().ok_or_else(|| {
            let known: Vec<&str> = self.views.iter().map(|seen| seen.name.as_str()).collect();
            format!(
                "{} has no `{name}`\n    fix: use one of {}\n",
                self.file,
                known.join(", ")
            )
        })
    }

    pub fn ask(&self, about: &str) -> Result<Vec<Row>, String> {
        if about == "views" || about == "sheet" {
            return Ok(self.sheet());
        }
        if let Some((view, place)) = about.split_once('@') {
            let (index, seen) = self.pick(view)?;
            let (p, reach) = place_of(place, seen)?;
            let mut near: Vec<(f64, &Thing)> = seen
                .things
                .iter()
                .filter(|thing| thing.name != "outline")
                .map(|thing| (thing.far(p), thing))
                .filter(|(far, _)| *far <= reach)
                .collect();
            near.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut out = vec![self.head(index, seen)];
            out.extend(near.into_iter().map(|(far, thing)| {
                let mut row = row(seen, thing);
                if write!(row.shown, "  ({} mm away)", short(far)).is_err() {
                    row.shown.clear();
                }
                row
            }));
            return Ok(out);
        }
        let Some((view, name)) = about.split_once('.') else {
            let (index, seen) = self.pick(about)?;
            let mut out = vec![self.head(index, seen)];
            out.extend(seen.things.iter().map(|thing| row(seen, thing)));
            return Ok(out);
        };
        let (_, seen) = self.pick(view)?;
        let thing = seen.things.iter().find(|thing| thing.name == name);
        let thing = thing.ok_or_else(|| {
            format!(
                "{view} has no `{name}`\n    fix: run `arc read {} {view}` to list its names\n",
                self.file
            )
        })?;
        let mut out = vec![row(seen, thing)];
        let touching = |other: &&Thing| {
            other.name != thing.name
                && other.name != "outline"
                && (other.on.contains(&thing.name)
                    || thing.on.contains(&other.name)
                    || meet(thing, other))
        };
        out.extend(
            seen.things
                .iter()
                .filter(touching)
                .map(|other| row(seen, other)),
        );
        Ok(out)
    }

    #[must_use]
    pub fn all(&self) -> Vec<Row> {
        let mut out = self.sheet();
        for seen in &self.views {
            out.extend(seen.things.iter().map(|thing| row(seen, thing)));
        }
        out
    }
}

fn meet(a: &Thing, b: &Thing) -> bool {
    let (Body::Path(one), Body::Path(two)) = (&a.body, &b.body) else {
        return false;
    };
    let touch = |from: &Path2, to: &Thing| {
        !from.closed() && [0.0, 1.0].iter().any(|t| to.far(from.at(*t)) < 0.02)
    };
    let around = |path: &Path2| extent([path]).map(|own| own.middle());
    let same = one.closed()
        && two.closed()
        && around(one)
            .zip(around(two))
            .is_some_and(|(p, q)| p.to(q) < 0.02);
    touch(one, b) || touch(two, a) || same
}

pub(crate) fn place_of(text: &str, seen: &Seen) -> Result<(P2, f64), String> {
    let numbers: Option<Vec<f64>> = text
        .split(',')
        .map(|part| part.trim().parse::<f64>().ok().filter(|n| n.is_finite()))
        .collect();
    let reach = 0.05 * seen.wide().hypot(seen.high());
    match numbers.as_deref() {
        Some([x, y]) => Ok((P2::new(*x, *y), reach)),
        Some([x, y, r]) if *r > 0.0 => Ok((P2::new(*x, *y), *r)),
        _ => Err(format!(
            "`{text}` is no place\n    fix: write {}@40,20 or {}@40,20,5 for all within 5 mm\n",
            seen.name, seen.name
        )),
    }
}
