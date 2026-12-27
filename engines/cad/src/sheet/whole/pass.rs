use arc_design::{Design, Node, Value, item_number};

use super::kind::Kind;
use super::{cad, put, told};
use crate::standard::place;

const SHARED: [&str; 12] = [
    "standard",
    "language",
    "general",
    "roughness",
    "limits",
    "projection",
    "style",
    "font",
    "layers",
    "corner",
    "heading",
    "edges",
];
const SIGNED: [&str; 6] = [
    "project",
    "organisation",
    "drawn",
    "guided",
    "checked",
    "approved",
];

type Fields = Vec<(String, Value)>;

fn own(node: &Node) -> Fields {
    match node.fact("cad") {
        Some(Value::Record(fields)) => fields.clone(),
        _ => Vec::new(),
    }
}

fn kept(fields: &Fields, names: &[&str]) -> Fields {
    let named = fields
        .iter()
        .filter(|(name, _)| names.contains(&name.as_str()));
    named.cloned().collect()
}

fn over(under: Fields, upper: Fields) -> Fields {
    let mut out = under;
    for (name, value) in upper {
        let both = |known: &Value| match (known, &value) {
            (Value::Record(low), Value::Record(top)) if name == "title" => {
                Value::Record(over(low.clone(), top.clone()))
            }
            _ => value.clone(),
        };
        let known = out.iter().find(|(known, _)| *known == name);
        let value = known.map_or_else(|| value.clone(), |(_, known)| both(known));
        put(&mut out, &name, value);
    }
    out
}

fn row(value: &Value) -> Option<(&str, &Fields)> {
    let Value::Record(fields) = value else {
        return None;
    };
    let of = value
        .field("of")
        .or_else(|| value.field("part"))
        .and_then(Value::text)?;
    Some((of, fields))
}

fn rows(root: &Node) -> Vec<(&str, &Fields)> {
    match root.hint("cad", "sheets") {
        Some(Value::List(items)) => items.iter().filter_map(row).collect(),
        Some(one) => row(one).into_iter().collect(),
        None => Vec::new(),
    }
}

fn is_row_key(name: &str) -> bool {
    matches!(
        name,
        "of" | "part" | "material" | "name" | "treatment" | "number" | "cast"
    ) || crate::wrap::is_sheet_key(name)
}

fn row_key_fix(key: &str) -> String {
    match key {
        "treatment" => "use `heat` (or `treatment`, which aliases `heat`)".to_owned(),
        "part" => "use `of` (or `part`, which aliases `of`)".to_owned(),
        "number" => "use `title = { number = \"...\" }` inside the `cad.sheets` row".to_owned(),
        _ => format!(
            "remove `{key}` or use a known `cad.sheets` key such as `of`, `material`, `name`, `accuracy`, `heat`, `roughness`, `general`, or `title`"
        ),
    }
}

fn raw_rows(root: &Node) -> Vec<&Value> {
    match root.hint("cad", "sheets") {
        Some(Value::List(items)) => items.iter().collect(),
        Some(one) => vec![one],
        None => Vec::new(),
    }
}

pub(super) fn duplicate_aliases(root: &Node) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for item in raw_rows(root) {
        if !matches!(item, Value::Record(_)) {
            continue;
        }
        if item.field("of").is_some() && item.field("part").is_some() {
            out.push((
                "`cad.sheets` entry sets both `of` and alias `part`".to_owned(),
                "keep only `of` on each `cad.sheets` row and remove `part`".to_owned(),
            ));
        }
        if item.field("heat").is_some() && item.field("treatment").is_some() {
            out.push((
                "`cad.sheets` entry sets both `heat` and alias `treatment`".to_owned(),
                "keep only `heat` on each `cad.sheets` row and remove `treatment`".to_owned(),
            ));
        }
    }
    out
}

pub(super) fn unknown_keys(root: &Node) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for item in raw_rows(root) {
        let Value::Record(fields) = item else {
            continue;
        };
        if item
            .field("of")
            .or_else(|| item.field("part"))
            .and_then(Value::text)
            .is_none()
        {
            out.push((
                "of".to_owned(),
                "add `of = \"<part path>\"` (or alias `part = \"<part path>\"`) to each `cad.sheets` row"
                    .to_owned(),
            ));
            continue;
        }
        for (key, _) in fields {
            if !is_row_key(key) {
                out.push((key.clone(), row_key_fix(key)));
            }
        }
    }
    out
}

pub(super) fn strangers(root: &Node) -> Vec<String> {
    let lost = rows(root).into_iter().map(|(of, _)| of);
    let lost = lost.filter(|of| root.find(of).is_none());
    lost.map(str::to_owned).collect()
}

fn matched(root: &Node, part: &Node, kinds: &[Kind], name: &str) -> Option<f64> {
    let number = |node: &Node, name: &str| Some(node.fact(name)?.number()?.base);
    let seat = kinds.iter().find_map(|kind| kind.seat(part))?;
    let read = |name: &str| number(seat, name).or_else(|| number(part, name));
    let module = read("module")?;
    let (teeth, starts) = (read("teeth"), read("starts"));
    let judged = |node: &&Node| {
        let same = |name: &str, wanted: f64| number(node, name) == Some(wanted);
        let paired = match (teeth, starts) {
            (Some(teeth), _) => same("teeth", teeth) || same("mate_teeth", teeth),
            (None, Some(starts)) => same("starts", starts),
            (None, None) => false,
        };
        same("module", module) && paired
    };
    let found = root.walk().filter(judged).filter_map(|node| {
        let value = number(node, name)?;
        Some((node.path.matches('.').count(), value))
    });
    let found: Vec<(usize, f64)> = found.collect();
    let near = found.iter().map(|(deep, _)| *deep).min()?;
    let mut held = found.iter().filter(|(deep, _)| *deep == near);
    let (_, first) = *held.next()?;
    let same = held.all(|(_, other)| (other - first).abs() < 1e-9);
    same.then_some(first)
}

fn hardness(root: &Node, part: &Node) -> Option<String> {
    let own = part
        .fact("hardness")
        .and_then(Value::number)
        .map(|hard| hard.base);
    let hard = own.or_else(|| matched(root, part, &[Kind::Toothed], "hardness"))?;
    Some(format!("hardness at least {hard} HB"))
}

fn grade(root: &Node, part: &Node) -> Option<String> {
    let own = part
        .fact("accuracy")
        .and_then(Value::number)
        .map(|grade| grade.base);
    let kinds = [Kind::Toothed, Kind::Bevel, Kind::WormWheel, Kind::Worm];
    let worked = || matched(root, part, &kinds, "grade").filter(|grade| *grade > 0.0);
    let grade = own.or_else(worked)?;
    Some(format!("{grade}"))
}

fn number(root: &Node) -> Option<&str> {
    let number = crate::wrap::sheet_hint(root, "title")?
        .field("number")?
        .text()?;
    Some(number.trim()).filter(|number| !number.is_empty())
}

pub fn numbered(whole: &Design, part: &mut Design, item: impl FnOnce() -> Option<usize>) {
    let from = number(&whole.root);
    let own = number(&part.root).map(str::to_owned);
    let Some(made) = from.and_then(|from| item_number(Some(from), own.as_deref(), item())) else {
        return;
    };
    let mut title = match part.root.hint("cad", "title") {
        Some(Value::Record(fields)) => fields.clone(),
        Some(_) => return,
        None => Vec::new(),
    };
    put(&mut title, "number", Value::Text(made));
    if cad(&mut part.root).is_none() {
        told(&mut part.root, "cad", Value::Record(Vec::new()));
    }
    if let Some(fields) = cad(&mut part.root) {
        put(fields, "title", Value::Record(title));
    }
}

fn treated(part: &Node) -> Option<String> {
    let heat = part.nodes.iter().find(|node| node.name == "heat")?;
    let words = heat.fact("words")?.text()?.trim();
    (!words.is_empty()).then(|| words.to_owned())
}

pub fn tallied(part: &mut Design, copies: Option<usize>, mass: Option<f64>) {
    let copies = copies.map(|copies| copies.to_string());
    let mass = mass.filter(|mass| *mass > 0.0).map(|mass| {
        let whole = mass.log10().floor();
        let step = 10_f64.powf((2.0 - whole).clamp(0.0, 3.0));
        format!("{} kg", (mass * step).round() / step)
    });
    let found = [("quantity", copies), ("mass", mass)];
    let found = found
        .into_iter()
        .filter_map(|(name, text)| Some((name.to_owned(), Value::Text(text?))));
    let found: Fields = found.filter(|(name, _)| place(part, name)).collect();
    let title = part.root.hint("cad", "title").cloned();
    let Some(Value::Record(title)) = title.or(Some(Value::Record(Vec::new()))) else {
        return;
    };
    if found.is_empty() || title.iter().any(|(name, _)| name == "rows") {
        return;
    }
    if cad(&mut part.root).is_none() {
        told(&mut part.root, "cad", Value::Record(Vec::new()));
    }
    if let Some(fields) = cad(&mut part.root) {
        put(fields, "title", Value::Record(over(found, title)));
    }
}

pub fn paged(part: &mut Design, page: usize, pages: usize) {
    let found = vec![
        ("page".to_owned(), Value::Text(page.to_string())),
        ("pages".to_owned(), Value::Text(pages.to_string())),
    ];
    let title = match crate::wrap::sheet_hint(&part.root, "title").cloned() {
        None => Vec::new(),
        Some(Value::Record(title)) if !title.iter().any(|(name, _)| name == "rows") => title,
        Some(Value::Text(name)) => vec![("name".to_owned(), Value::Text(name))],
        Some(Value::List(list)) => {
            let names = crate::sheet::title::FIELDS
                .iter()
                .map(|name| (*name).to_owned());
            names.zip(list).collect()
        }
        Some(_) => return,
    };
    if cad(&mut part.root).is_none() {
        told(&mut part.root, "cad", Value::Record(Vec::new()));
    }
    if let Some(fields) = cad(&mut part.root) {
        put(fields, "title", Value::Record(over(found, title)));
    }
}

pub fn handed(whole: &Design, part: &mut Design) {
    let root = &whole.root;
    let path = part.root.path.clone();
    let Some(rest) = path
        .strip_prefix(root.path.as_str())
        .and_then(|rest| rest.strip_prefix('.'))
    else {
        return;
    };
    let mut shared = SHARED.to_vec();
    if place(whole, "project") {
        shared.push("title");
    }
    let mut fields = Vec::new();
    let mut node = Some(root);
    for name in rest.split('.') {
        let Some(upper) = node else { break };
        let mut passed = kept(&own(upper), &shared);
        for (_, title) in passed.iter_mut().filter(|(name, _)| name == "title") {
            *title = match title {
                Value::Record(fields) => Value::Record(kept(fields, &SIGNED)),
                _ => Value::Record(Vec::new()),
            };
        }
        fields = over(fields, passed);
        node = upper.nodes.iter().find(|child| child.name == name);
    }
    if let Some(hard) = treated(&part.root).or_else(|| hardness(root, &part.root)) {
        fields = over(fields, vec![("heat".to_owned(), Value::Text(hard))]);
    }
    if let Some(grade) = grade(root, &part.root) {
        fields = over(fields, vec![("accuracy".to_owned(), Value::Text(grade))]);
    }
    fields = over(fields, own(&part.root));
    for (_, row) in rows(root).into_iter().filter(|(of, _)| *of == rest) {
        let has_heat = row.iter().any(|(name, _)| name == "heat");
        let (stuff, raw): (Fields, Fields) = row
            .iter()
            .filter(|(name, _)| !matches!(name.as_str(), "of" | "part"))
            .cloned()
            .partition(|(name, _)| matches!(name.as_str(), "material" | "name"));
        for (name, value) in stuff {
            told(&mut part.root, &name, value);
        }
        let mut mapped = Vec::new();
        for (name, value) in raw {
            match name.as_str() {
                "treatment" if !has_heat => mapped.push(("heat".to_owned(), value)),
                "treatment" => {}
                "number" => {
                    mapped.push(("title".to_owned(), Value::Record(vec![(name, value)])));
                }
                _ => mapped.push((name, value)),
            }
        }
        fields = over(fields, mapped);
    }
    fields.retain(|(name, value)| name != "title" || *value != Value::Record(Vec::new()));
    if fields.is_empty() {
        return;
    }
    told(&mut part.root, "cad", Value::Record(Vec::new()));
    if let Some(old) = cad(&mut part.root) {
        *old = fields;
    }
}

#[cfg(test)]
#[path = "pass.test.rs"]
mod tests;
