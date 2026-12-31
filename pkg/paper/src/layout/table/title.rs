mod draw;

use arc_machine::{Node, Value};

pub(crate) use crate::layout::plan::Paper;
pub(crate) use crate::layout::rules::tongue::Tongue;
use crate::layout::table::block::{label, material, ratio};
use crate::layout::table::{Laid, Table};

const FIELDS: [&str; 13] = [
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
pub(crate) struct Plain {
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
    projection: Option<bool>,
    rich: bool,
    tongue: Tongue,
}

pub(crate) enum Title {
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

pub(crate) fn unit_system(root: &Node) -> crate::layout::rules::standard::UnitSystem {
    let pick = crate::layout::rules::wrap::sheet_hint(root, "units")
        .and_then(Value::text)
        .or_else(|| {
            crate::layout::rules::wrap::sheet_hint(root, "standard")
                .and_then(|s| s.field("units"))
                .and_then(Value::text)
        });
    if let Some(raw) = pick {
        match raw.trim().to_ascii_lowercase().as_str() {
            "in" | "inch" | "inches" => return crate::layout::rules::standard::UnitSystem::Imperial,
            "mm" | "metric" => return crate::layout::rules::standard::UnitSystem::Metric,
            _ => {}
        }
    }
    match crate::layout::rules::standard::resolve(root).standard {
        crate::layout::rules::standard::StandardId::Asme => crate::layout::rules::standard::UnitSystem::Imperial,
        _ => crate::layout::rules::standard::UnitSystem::Metric,
    }
}

pub(crate) fn unit_label(root: &Node) -> &'static str {
    match unit_system(root) {
        crate::layout::rules::standard::UnitSystem::Imperial => "in",
        crate::layout::rules::standard::UnitSystem::Metric => "mm",
    }
}

pub(crate) fn title(
    root: &Node,
    (paper, scale): (Paper, f64),
    tongue: Tongue,
    many: bool,
    known: &dyn Fn(&str) -> Option<String>,
    wrong: &mut Vec<String>,
) -> Option<Title> {
    let given = crate::layout::rules::wrap::sheet_hint(root, "title");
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
    let Some(block) = crate::layout::rules::wrap::sheet_hint(root, "corner") else {
        let rich = fields
            .0
            .iter()
            .any(|(field, _)| EXTENDED.contains(&field.as_str()));
        let second_role = if guided { "GUIDED" } else { "CHECKED" };
        let pair = |key: &str| fields.both(key).cloned().unwrap_or_default();
        let given_proj = crate::layout::rules::wrap::sheet_hint(root, "projection")
            .and_then(Value::text);
        let projection = match given_proj {
            Some("third") => Some(true),
            Some("first") => Some(false),
            Some(_) => None,
            None => match crate::layout::rules::standard::resolve(root).standard {
                crate::layout::rules::standard::StandardId::Asme => Some(true),
                crate::layout::rules::standard::StandardId::Din
                | crate::layout::rules::standard::StandardId::Iso => Some(false),
                _ => many.then_some(false),
            },
        };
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
            quantity: fields.get("quantity").unwrap_or_default(),
            mass: fields.get("mass").unwrap_or_default(),
            page: fields.get("page").unwrap_or_default(),
            pages: fields.get("pages").unwrap_or_default(),
            scale: ratio(scale),
            paper: paper.0.to_owned(),
            units: unit_label(root),
            projection,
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
            "note" => Some(
                note.clone()
                    .unwrap_or_else(|| format!("{}: {material}", tongue.say("Material"))),
            ),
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
