use serde::{Deserialize, Serialize};

use arc_design::{Node, Value};

use super::kind::Kind;
use super::{add, cad, drive, finish, pass, put, teeth, text, told};
use crate::figure::Figure;
use crate::standard::{default_of, shows};
use crate::tongue::Tongue;

const ITEMS: [&str; 6] = ["oil", "run", "play", "mesh", "seal", "paint"];
const CAST: &str = "Unmarked casting radii";
const CAVITY_NAMES: [&str; 6] = ["room", "sump", "cavity", "bath", "reservoir", "tank"];

fn has_medium_hint(root: &Node) -> bool {
    root.walk()
        .any(|node| node.hint("cad", "medium").is_some() || node.hint("cad", "oil").is_some())
}

fn has_fluid_space(root: &Node) -> bool {
    root.walk().any(|node| {
        if node.cut && CAVITY_NAMES.contains(&node.name.as_str()) {
            return true;
        }
        if matches!(
            node.hint("cad", "kind").and_then(Value::text),
            Some("toothed" | "bevel" | "worm" | "worm wheel")
        ) {
            return true;
        }
        node.hint("cad", "wet").and_then(Value::flag) == Some(true)
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Lack {
    Note,
    Fit,
    Size,
    Mark,
    Number,
    Oil,
    Row,
    Wrong,
}

impl Lack {
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Note => "note",
            Self::Fit => "fit",
            Self::Size => "size",
            Self::Mark => "mark",
            Self::Number => "number",
            Self::Oil => "oil",
            Self::Row => "row",
            Self::Wrong => "wrong",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Gap {
    pub lack: Lack,
    pub what: String,
    pub fix: String,
}

impl Gap {
    pub(crate) fn new(lack: Lack, what: impl Into<String>, fix: impl Into<String>) -> Self {
        Self {
            lack,
            what: what.into(),
            fix: fix.into(),
        }
    }
}

fn gap(what: impl Into<String>, fix: impl Into<String>) -> Option<Gap> {
    Some(Gap::new(Lack::Note, what, fix))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Owed {
    Shafts,
    Requirements,
    Medium,
    Sheets,
    Teeth,
    Accuracy,
    Material,
    Heat,
    Cast,
    Seats,
    Limits,
    Finish,
    General,
    Number,
}

fn fix(root: &Node, words: &str) -> String {
    root.path.split_once('.').map_or_else(
        || format!("add {words} inside cad = {{ ... }}"),
        |(head, rest)| {
            format!(
                "in `{head}`: add sheets = [{{ of = \"{rest}\", {words} }}] inside cad = {{ ... }}"
            )
        },
    )
}

fn once(root: &Node, words: &str) -> String {
    let plain = format!("add {words} inside cad = {{ ... }}");
    match root.path.split_once('.') {
        Some((head, _)) => format!("once for all sheets, in `{head}`: {plain}"),
        None => plain,
    }
}

fn given(root: &Node, name: &str) -> Option<String> {
    let value = crate::wrap::sheet_hint(root, name)?;
    let text = value
        .text()
        .map_or_else(|| value.to_string(), str::to_owned);
    Some(text).filter(|text| !text.is_empty())
}

fn noted(root: &mut Node, name: &str, head: &str) -> bool {
    let Some(words) = given(root, name) else {
        return false;
    };
    let tongue = Tongue::of(root);
    let line = Figure::of(root).text(&format!("{}: {}", tongue.say(head), tongue.say(&words)));
    add(root, "notes", vec![Value::Text(line)]);
    true
}

fn unseated(root: &Node) -> Option<Gap> {
    let fitted = |size: f64| {
        let facts = root.walk().flat_map(|node| &node.facts);
        let mut sizes = facts.filter(|fact| ["d", "bore"].contains(&fact.name.as_str()));
        sizes.any(|fact| {
            let size = fact
                .value
                .number()
                .filter(|own| (own.base - size).abs() < 1e-9);
            size.is_some_and(|size| size.fit.is_some())
        })
    };
    root.walk().find_map(|node| {
        let class = node.hint("cad", "tolerances")?.field("d")?.text()?;
        let size = node.fact("d").and_then(Value::number)?;
        if fitted(size.base) {
            return None;
        }
        let wide = size.shown().0;
        Some(Gap::new(
            Lack::Fit,
            format!("the {wide} mm seat with the slot has no fit"),
            format!("where the part gets this size: fit(SIZE, \"{class}\")"),
        ))
    })
}

impl Owed {
    const fn hint(self) -> Option<&'static str> {
        match self {
            Self::Shafts => Some("shafts"),
            Self::Requirements => Some("requirements"),
            Self::Medium => Some("medium"),
            Self::Teeth => Some("teeth"),
            Self::Accuracy => Some("accuracy"),
            Self::Heat => Some("heat"),
            Self::Cast => Some("cast"),
            Self::Finish => Some("roughness"),
            Self::General => Some("general"),
            Self::Sheets | Self::Material | Self::Seats | Self::Limits | Self::Number => None,
        }
    }

    fn dropped(self, root: &mut Node) -> bool {
        let Some((name, fields)) = self.hint().zip(cad(root)) else {
            return false;
        };
        let before = fields.len();
        fields.retain(|(known, value)| {
            let matches = known == name || (self == Self::Medium && known == "oil");
            !matches || value.flag() != Some(false)
        });
        fields.len() < before
    }

    pub(super) fn settle(self, root: &mut Node) -> Option<Gap> {
        if self.dropped(root) {
            return None;
        }
        match self {
            Self::Shafts => shafts(root),
            Self::Requirements => {
                requirements(root);
                None
            }
            Self::Medium => {
                let set = has_medium_hint(root);
                let dry = !drive::drive(root) || set || !has_fluid_space(root);
                (!dry).then(|| {
                    Gap::new(
                        Lack::Oil,
                        "no oil level marked",
                        "add medium = [{ of = \"PART.room\", kind = \"oil\", high = -150 mm, low = -180 mm }] inside cad = { ... }, or medium = false for a drive that runs dry",
                    )
                })
            }
            Self::Sheets => {
                if let Some(lost) = pass::strangers(root).into_iter().next() {
                    return gap(
                        format!("`cad.sheets` names `{lost}`, and this design has no such part"),
                        "add sheets = [{ of = \"frame.post\", ... }] inside cad = { ... } matching `arc render FILE --parts`",
                    );
                }
                if let Some((msg, fix)) = pass::duplicate_aliases(root).into_iter().next() {
                    return gap(msg, fix);
                }
                let (key, fix) = pass::unknown_keys(root).into_iter().next()?;
                if key == "of" {
                    return gap("`cad.sheets` entry is missing `of` (or `part`)", fix);
                }
                gap(format!("`cad.sheets` has unknown key `{key}`"), fix)
            }
            Self::Teeth => teeth::fill(root),
            Self::Accuracy => match given(root, "accuracy") {
                Some(_) => None,
                None => gap(
                    "no accuracy grade for the teeth",
                    fix(root, "accuracy = \"8\""),
                ),
            },
            Self::Material => material(root),
            Self::Heat => {
                if noted(root, "heat", "Heat treatment") {
                    return None;
                }
                gap(
                    "no heat treatment or hardness",
                    format!(
                        "{}, or `heat = false` for none",
                        fix(root, "heat = \"241 to 286 HB\"")
                    ),
                )
            }
            Self::Cast => {
                if noted(root, "cast", CAST) {
                    return None;
                }
                gap(
                    "no radius or draft for the unmarked cast corners",
                    fix(root, "cast = \"R5, draft 1.5\u{b0}\""),
                )
            }
            Self::Seats => unseated(root),
            Self::Limits => {
                if crate::wrap::sheet_hint(root, "limits").is_none() {
                    put(cad(root)?, "limits", Value::Flag(true));
                }
                None
            }
            Self::Finish => {
                finish::mark(root);
                let words = if super::audit::fitted_or_slotted(root) {
                    "roughness = \"Ra 6.3\" (and bore Ra/datum)"
                } else {
                    "roughness = \"Ra 6.3\""
                };
                let fix = || once(root, words);
                given(root, "roughness").map_or_else(
                    || gap("no roughness for the other surfaces", fix()),
                    |_| None,
                )
            }
            Self::General => {
                let sample = default_of(root, "general").unwrap_or("ISO 2768-mK");
                let fix = || once(root, &format!("general = \"{sample}\""));
                given(root, "general").map_or_else(|| gap("no general tolerance", fix()), |_| None)
            }
            Self::Number => {
                let place = crate::wrap::sheet_hint(root, "corner");
                let place = place.is_some_and(|corner| shows(corner, "number"));
                let title = crate::wrap::sheet_hint(root, "title");
                if !place || title.and_then(|title| title.field("number")).is_some() {
                    return None;
                }
                gap(
                    "title block: no drawing number",
                    format!(
                        "{} from the brief; leave names and dates the brief does not give empty",
                        fix(root, "title = { number = \"...\" }")
                    ),
                )
            }
        }
    }
}

fn setup(root: &Node, name: &str) -> Value {
    let given = crate::wrap::sheet_hint(root, name).cloned();
    given.unwrap_or(Value::Record(Vec::new()))
}

fn shafts(root: &mut Node) -> Option<Gap> {
    let rows = drive::columns(root);
    if rows.len() > 1 {
        let made = drive::table(
            (&rows, arc_design::at_peak(root)),
            &setup(root, "shafts"),
            Figure::of(root),
        );
        add(root, "tables", vec![made]);
        return None;
    }
    let turns = root.walk().any(|node| node.fact("torque").is_some());
    if !turns {
        return None;
    }
    gap(
        "no table of speeds and torques: fewer than two parts give a `speed` and a `torque`",
        "add shafts = [{ speed = fast_speed, torque = fast_torque }, { speed = out_speed, torque = out_torque }] inside cad = { ... }, values of the design",
    )
}

fn requirements(root: &mut Node) {
    if !drive::drive(root) {
        return;
    }
    let (setup, tongue, figure) = (
        setup(root, "requirements"),
        Tongue::of(root),
        Figure::of(root),
    );
    let worm = Kind::WormWheel.seat(root).is_some();
    let items = ITEMS.iter().filter(|name| worm || **name != "mesh");
    let lines = items.map(|name| text(&setup, name, ""));
    let lines = lines.filter(|line| !line.is_empty());
    let lines = lines.map(|line| Value::Text(figure.text(&tongue.say(&line))));
    let mut lines: Vec<Value> = lines.collect();
    for (words, names) in casts(root) {
        let names: Vec<String> = names.iter().map(|name| tongue.say(name)).collect();
        let line = format!(
            "{} ({}): {}",
            tongue.say(CAST),
            names.join(", "),
            tongue.say(&words)
        );
        lines.push(Value::Text(figure.text(&line)));
    }
    add(root, "notes", lines);
}

fn casts(root: &Node) -> Vec<(String, Vec<String>)> {
    let mut out: Vec<(String, Vec<String>)> = Vec::new();
    for node in root.walk() {
        if node.hint("cad", "kind").and_then(Value::text) != Some("cast") {
            continue;
        }
        let Some(words) = node.hint("cad", "cast").and_then(Value::text) else {
            continue;
        };
        let name = node
            .fact("name")
            .and_then(Value::text)
            .unwrap_or(&node.name);
        match out.iter_mut().find(|(known, _)| known == words) {
            Some((_, names)) if names.iter().any(|known| known == name) => {}
            Some((_, names)) => names.push(name.to_owned()),
            None => out.push((words.to_owned(), vec![name.to_owned()])),
        }
    }
    out
}

fn material(root: &mut Node) -> Option<Gap> {
    if root.fact("material").is_some() {
        return None;
    }
    let found = root.walk().find_map(|node| node.fact("material")).cloned();
    if let Some(found) = found {
        told(root, "material", found);
        return None;
    }
    let fix = if root.path.contains('.') {
        fix(root, "material = \"C45\"")
    } else {
        "write material = \"C45\" in the part".to_owned()
    };
    gap("no material", fix)
}

pub(super) fn toothed(root: &Node) -> Option<(Kind, &Node)> {
    let kind = Kind::of(root, 1);
    kind.seat(root).map(|node| (kind, node))
}

#[cfg(test)]
#[path = "owed.test.rs"]
mod tests;
