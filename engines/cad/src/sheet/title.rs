mod draw;
#[cfg(test)]
#[path = "title.test.rs"]
mod tests;

use arc_design::{Node, Value};

use super::block::{label, material, ratio};
use super::plan::Paper;
use super::table::{Laid, Table};
use crate::tongue::Tongue;

pub(super) const FIELDS: [&str; 13] = [
    "name",
    "note",
    "project",
    "number",
    "drawn",
    "guided",
    "checked",
    "approved",
    "organisation",
    "quantity",
    "mass",
    "page",
    "pages",
];

const EXTENDED: [&str; 10] = [
    "project",
    "number",
    "drawn",
    "guided",
    "checked",
    "approved",
    "organisation",
    "quantity",
    "page",
    "pages",
];

#[derive(Debug)]
pub(super) struct Plain {
    name: String,
    material: String,
    note: String,
    project: String,
    number: String,
    drawn: [String; 2],
    second_role: &'static str,
    second: [String; 2],
    approved: [String; 2],
    organisation: String,
    quantity: String,
    mass: String,
    page: String,
    pages: String,
    scale: String,
    paper: String,
    units: &'static str,
    rich: bool,
    tongue: Tongue,
}

pub(super) enum Title {
    Table(Laid),
    Plain(Box<Plain>),
}

#[derive(Default)]
struct Fields(Vec<(String, [String; 2])>);

fn said(value: &Value) -> String {
    value
        .text()
        .map_or_else(|| value.to_string(), str::to_owned)
}

impl Fields {
    fn read(title: Option<&Value>, wrong: &mut Vec<String>) -> Self {
        let pair = |name: &str, value: &Value| {
            let both = match value {
                Value::List(items) => {
                    let mut items = items.iter().map(said);
                    [items.next(), items.next()].map(Option::unwrap_or_default)
                }
                one => [said(one), String::new()],
            };
            (name.to_owned(), both)
        };
        match title {
            Some(Value::Text(text)) => Self(vec![pair("name", &Value::Text(text.clone()))]),
            Some(Value::List(list)) => {
                Self(FIELDS.iter().zip(list).map(|(n, v)| pair(n, v)).collect())
            }
            Some(Value::Record(fields)) => {
                for (name, _) in fields
                    .iter()
                    .filter(|own| !FIELDS.contains(&own.0.as_str()))
                {
                    let hint = match name.as_str() {
                        "school" => " (use `organisation`)",
                        "class" => " (use `note`)",
                        _ => "",
                    };
                    wrong.push(format!(
                        "`{name}` in cad.title was ignored{hint}; a title block takes {}, or the rows of a table of your own",
                        FIELDS.join(", ")
                    ));
                }
                Self(fields.iter().map(|(n, v)| pair(n, v)).collect())
            }
            _ => Self::default(),
        }
    }

    fn both(&self, name: &str) -> Option<&[String; 2]> {
        let own = self.0.iter().find(|(known, _)| known == name);
        own.map(|(_, both)| both)
    }

    fn get(&self, name: &str) -> Option<String> {
        self.both(name).map(|[text, _]| text.clone())
    }
}

pub(super) fn unit_system(root: &Node) -> crate::standard::UnitSystem {
    let pick = crate::wrap::sheet_hint(root, "units")
        .and_then(Value::text)
        .or_else(|| {
            crate::wrap::sheet_hint(root, "standard")
                .and_then(|s| s.field("units"))
                .and_then(Value::text)
        });
    if let Some(raw) = pick {
        match raw.trim().to_ascii_lowercase().as_str() {
            "in" | "inch" | "inches" => return crate::standard::UnitSystem::Imperial,
            "mm" | "metric" => return crate::standard::UnitSystem::Metric,
            _ => {}
        }
    }
    match crate::standard::resolve(root).standard {
        crate::standard::StandardId::Asme => crate::standard::UnitSystem::Imperial,
        _ => crate::standard::UnitSystem::Metric,
    }
}

pub(super) fn unit_label(root: &Node) -> &'static str {
    match unit_system(root) {
        crate::standard::UnitSystem::Imperial => "in",
        crate::standard::UnitSystem::Metric => "mm",
    }
}

pub(super) fn caption(root: &Node, tongue: Tongue) -> String {
    let given = crate::wrap::sheet_hint(root, "title");
    let fields = Fields::read(given, &mut Vec::new());
    let name = fields.get("name");
    let name = name.unwrap_or_else(|| tongue.say(&label(root)));
    let number = fields.get("number").unwrap_or_default();
    format!("{number} {name}").trim().to_owned()
}

pub(super) fn title(
    root: &Node,
    (paper, scale): (Paper, f64),
    tongue: Tongue,
    known: &dyn Fn(&str) -> Option<String>,
    wrong: &mut Vec<String>,
) -> Option<Title> {
    let given = crate::wrap::sheet_hint(root, "title");
    if given.and_then(Value::flag) == Some(false) {
        return None;
    }
    if let Some(value) = given.filter(|value| value.field("rows").is_some()) {
        let table = Table::read(value, (known, tongue), wrong);
        return Some(Title::Table(table.lay()));
    }
    let fields = Fields::read(given, wrong);
    let name = fields.get("name");
    let name = name.unwrap_or_else(|| tongue.say(&label(root)));
    let material = tongue.say(&material(root));
    let note = fields.get("note").map(|note| tongue.say(&note));
    let guided = fields.both("guided").is_some();
    let second = if guided { "guided" } else { "checked" };
    let role = if guided { "Guided" } else { "Checked" };
    if guided && fields.both("checked").is_some() {
        let say = "this title block has one row for `guided` or `checked`; `guided` was written";
        wrong.push(say.to_owned());
    }
    let Some(block) = crate::wrap::sheet_hint(root, "corner") else {
        let rich = fields
            .0
            .iter()
            .any(|(field, _)| EXTENDED.contains(&field.as_str()));
        let second_role = if guided { "GUIDED" } else { "CHECKED" };
        let pair = |key: &str| fields.both(key).cloned().unwrap_or_default();
        let raw_page = fields.get("page");
        let raw_pages = fields.get("pages");
        let (page, pages) = match (raw_page, raw_pages) {
            (None, None) if rich => ("1".to_owned(), "1".to_owned()),
            (p, ps) => (p.unwrap_or_default(), ps.unwrap_or_default()),
        };
        let quantity = fields
            .get("quantity")
            .or_else(|| rich.then(|| "1".to_owned()))
            .unwrap_or_default();
        let mass = fields
            .get("mass")
            .or_else(|| known("mass"))
            .unwrap_or_default();
        return Some(Title::Plain(Box::new(Plain {
            name,
            material,
            note: note.unwrap_or_default(),
            project: fields.get("project").unwrap_or_default(),
            number: fields.get("number").unwrap_or_default(),
            drawn: pair("drawn"),
            second_role,
            second: pair(second),
            approved: pair("approved"),
            organisation: fields.get("organisation").unwrap_or_default(),
            quantity,
            mass,
            page,
            pages,
            scale: ratio(scale),
            paper: paper.0.to_owned(),
            units: unit_label(root),
            rich,
            tongue,
        })));
    };
    let filled = |wanted: &str| {
        let (own, late) = wanted
            .strip_suffix("_date")
            .map_or((wanted, false), |own| (own, true));
        let own = if own == "second" { second } else { own };
        match own {
            "role" => Some(tongue.say(role)),
            "name" => Some(name.clone()),
            "note" => Some(note.clone().unwrap_or_else(|| {
                if material.is_empty() {
                    String::new()
                } else {
                    format!("{}: {material}", tongue.say("Material"))
                }
            })),
            own if FIELDS.contains(&own) => {
                let both = fields.both(own).cloned().unwrap_or_default();
                let [text, date] = both;
                Some(if late { date } else { text })
            }
            _ => known(wanted),
        }
    };
    let mut table = Table::read(block, (&filled, tongue), wrong);
    table.rename("second", second);
    Some(Title::Table(table.lay()))
}
