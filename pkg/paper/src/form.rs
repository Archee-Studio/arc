use arc_machine::{Fact, Fields, Node, Value, put};

use crate::error::PaperError;

const PAPER: [&str; 9] = [
    "size", "standard", "language", "scale", "title", "views", "marks", "tables", "notes",
];
const VIEW: [&str; 9] = [
    "of", "from", "cut", "scale", "paper", "at", "r", "outline", "whole",
];
const SIZED: [&str; 11] = [
    "diameter", "length", "ordinate", "radius", "pitch", "angle", "arc", "leader", "hide", "from",
    "label",
];
const SIDES: [&str; 4] = ["left", "right", "top", "bottom"];
pub(crate) const ROUTE: &str = "route";
pub(crate) const NEW: &str = "form";

fn wrong(node: &Node, message: &str) -> PaperError {
    PaperError::Design(format!("{}.paper: {message}", node.path))
}

fn known(node: &Node, what: &str, value: &Value, names: &[&str]) -> Result<(), PaperError> {
    let Value::Record(fields) = value else {
        return Err(wrong(node, &format!("a {what} is written `{what} {{ … }}`")));
    };
    let stranger = fields
        .iter()
        .find(|(name, _)| !names.contains(&name.as_str()));
    stranger.map_or(Ok(()), |(name, _)| {
        Err(wrong(
            node,
            &format!("`{what}` has no `{name}`; it takes {}", names.join(", ")),
        ))
    })
}

fn text<'v>(value: &'v Value, name: &str) -> Option<&'v str> {
    value
        .field(name)
        .and_then(Value::text)
        .filter(|text| !text.is_empty())
}

fn filled<'v>(value: &'v Value, name: &str) -> Option<&'v Value> {
    value.field(name).filter(|value| match value {
        Value::Text(text) => !text.is_empty(),
        Value::List(items) => !items.is_empty(),
        _ => true,
    })
}

fn items(value: Option<&Value>) -> Vec<Value> {
    match value {
        Some(Value::List(items)) => items.clone(),
        Some(one) => vec![one.clone()],
        None => Vec::new(),
    }
}

fn flat(value: Option<&Value>) -> Vec<Value> {
    items(value)
        .into_iter()
        .flat_map(|one| match one {
            Value::List(inner) => inner,
            other => vec![other],
        })
        .collect()
}

fn copied(from: &Value, names: &[(&str, &str)]) -> Fields {
    names
        .iter()
        .filter_map(|(name, into)| Some(((*into).to_owned(), filled(from, name)?.clone())))
        .collect()
}

fn word(name: &str, value: &str) -> (String, Value) {
    (name.to_owned(), Value::Text(value.to_owned()))
}

fn some(fields: &mut Fields, name: &str, found: Vec<Value>) {
    if !found.is_empty() {
        put(fields, name, Value::List(found));
    }
}

#[derive(Default)]
struct Views {
    names: Vec<Value>,
    faces: Vec<Value>,
    parts: Vec<Value>,
    windows: Vec<Value>,
    pages: Vec<Value>,
    route: Vec<Value>,
}

fn direct(node: &Node, from: &str, cut: Option<&str>) -> Result<&'static str, PaperError> {
    Ok(match (from, cut) {
        ("front", None) => "front",
        ("back", None) => "back",
        ("top", None) => "top",
        ("left", None) => "left",
        ("right", None) => "right",
        ("bottom", None) => "bottom",
        ("iso", None) => "iso",
        ("front", Some("axis")) => "section",
        ("top", Some("axis")) => "section_top",
        ("left", Some("axis")) => "section_left",
        ("right", Some("axis")) => "section_right",
        ("front", Some("half")) => "half",
        ("left", Some("half")) => "half_left",
        ("right", Some("half")) => "half_right",
        ("top", Some("half")) => "half_top",
        (_, None) => {
            return Err(wrong(
                node,
                &format!(
                    "a view has no side `{from}`; use front, back, top, left, right, bottom, iso or a face such as \"cover.top\""
                ),
            ));
        }
        (_, Some("axis" | "half")) => {
            return Err(wrong(
                node,
                &format!(
                    "a view from `{from}` cannot be cut yet; cut from front, top, left or right"
                ),
            ));
        }
        (_, Some(other)) => {
            return Err(wrong(
                node,
                &format!("cut is \"axis\", \"half\" or a list of parts, not `{other}`"),
            ));
        }
    })
}

fn single(cut: Option<&Value>) -> Option<&str> {
    let text = match cut? {
        Value::Text(text) => text.as_str(),
        Value::List(items) => match items.as_slice() {
            [Value::Text(text)] => text.as_str(),
            _ => return None,
        },
        _ => return None,
    };
    (matches!(text, "axis" | "half") || SIDES.contains(&text)).then_some(text)
}

impl Views {
    fn page(&mut self, node: &Node, value: &Value) -> Result<(), PaperError> {
        let Some(of) = text(value, "of") else {
            return Err(wrong(node, "a view on a page of its own names its part in `of`"));
        };
        let paper = value.field("paper").cloned();
        let mut own = match value {
            Value::Record(fields) => fields.clone(),
            _ => Vec::new(),
        };
        own.retain(|(name, _)| !matches!(name.as_str(), "of" | "paper"));
        let same = |page: &&mut Value| {
            page.field("of").and_then(Value::text) == Some(of) && page.field("sheet") == paper.as_ref()
        };
        if let Some(Value::Record(page)) = self.pages.iter_mut().find(same) {
            if let Some((_, Value::List(views))) = page.iter_mut().find(|(name, _)| name == "views")
            {
                views.push(Value::Record(own));
            }
            return Ok(());
        }
        let mut page = vec![word("of", of)];
        page.extend(paper.map(|paper| ("sheet".to_owned(), paper)));
        page.push(("views".to_owned(), Value::List(vec![Value::Record(own)])));
        self.pages.push(Value::Record(page));
        Ok(())
    }

    fn window(&mut self, value: &Value, from: &str) {
        let cut = filled(value, "cut");
        let mut open = copied(
            value,
            &[
                ("of", "of"),
                ("at", "at"),
                ("r", "r"),
                ("outline", "outline"),
                ("whole", "exclude"),
            ],
        );
        match (single(cut), cut) {
            (Some(side), _) if SIDES.contains(&side) => open.push(word("half", side)),
            (None, Some(parts)) => open.push(("slice".to_owned(), parts.clone())),
            _ => {}
        }
        let view = match (cut, from) {
            (None, "top") => "section_top",
            (None, "front") => "section",
            _ => from,
        };
        if cut.is_none() {
            open.push(word("mode", "exterior"));
        }
        open.push(word("view", view));
        self.windows.push(Value::Record(open));
    }

    fn read(&mut self, node: &Node, value: &Value) -> Result<(), PaperError> {
        known(node, "View", value, &VIEW)?;
        if text(value, "paper").is_some() {
            return self.page(node, value);
        }
        let of = text(value, "of");
        let from = text(value, "from");
        if let Some(face) = from.filter(|from| from.contains('.')) {
            self.faces.push(Value::Record(vec![
                word("of", face),
                ("whole".to_owned(), Value::Flag(of.is_none())),
            ]));
            return Ok(());
        }
        let cut = filled(value, "cut");
        let outlined = filled(value, "outline").is_some();
        if of.is_some() {
            let axis_only = single(cut) == Some("axis")
                && !outlined
                && value.field("at").is_none()
                && value.field("whole").is_none();
            if axis_only {
                let mut detail = copied(value, &[("of", "of"), ("r", "r"), ("scale", "scale")]);
                detail.push(word("view", from.unwrap_or("front")));
                detail.push(word("boundary", "none"));
                detail.push(word("cut", "axis"));
                self.parts.push(Value::Record(detail));
                return Ok(());
            }
            if cut.is_some() || outlined {
                self.window(value, from.unwrap_or("front"));
                return Ok(());
            }
            let mut detail = copied(value, &[("of", "of"), ("r", "r"), ("scale", "scale")]);
            if let Some(from) = from {
                detail.push(word("view", from));
                detail.push(word("boundary", "none"));
            }
            self.parts.push(Value::Record(detail));
            return Ok(());
        }
        if outlined || value.field("at").is_some() || value.field("r").is_some() {
            return Err(wrong(
                node,
                "`at`, `r` and `outline` open a window around a part; name it in `of`",
            ));
        }
        if value.field("scale").is_some() {
            return Err(wrong(
                node,
                "a view of the whole thing takes the scale of the paper; `scale` is for a view of a part",
            ));
        }
        let from = from.unwrap_or("front");
        if let (None, Some(Value::List(parts))) = (single(cut), cut) {
            if from != "front" || !self.route.is_empty() {
                return Err(wrong(
                    node,
                    "one view, seen from the front, can be cut along several planes",
                ));
            }
            self.route.clone_from(parts);
            self.names.push(Value::Text("section".to_owned()));
            return Ok(());
        }
        let cut = single(cut).or_else(|| cut.and_then(Value::text));
        let name = direct(node, from, cut)?;
        self.names.push(Value::Text(name.to_owned()));
        Ok(())
    }

    fn write(self, fields: &mut Fields) {
        some(fields, "views", self.names);
        some(fields, "aux", self.faces);
        some(fields, "details", self.parts);
        some(fields, "open", self.windows);
        some(fields, "sheets", self.pages);
        some(fields, ROUTE, self.route);
    }
}

struct Told {
    of: String,
    sizes: Value,
}

fn marks(given: &Value, fields: &mut Fields) -> Vec<Told> {
    let (mut faces, mut sizes, mut media, mut told) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let outside: Vec<Value> = items(fields.iter().find(|(n, _)| n == "views").map(|(_, v)| v))
        .into_iter()
        .filter(|name| matches!(name.text(), Some("front" | "back" | "left" | "right")))
        .collect();
    for mark in flat(Some(given)) {
        let has = |name: &str| filled(&mark, name).is_some();
        if let Some(listed) = mark.field("sizes") {
            let empty = matches!(listed, Value::List(items) if items.is_empty());
            told.push(Told {
                of: text(&mark, "of").unwrap_or("").to_owned(),
                sizes: if empty {
                    Value::Flag(false)
                } else {
                    listed.clone()
                },
            });
        } else if has("medium") {
            let mut one = copied(
                &mark,
                &[("medium", "kind"), ("low", "low"), ("high", "high")],
            );
            one.push(word("mode", "bath"));
            one.push(("views".to_owned(), Value::List(outside.clone())));
            media.push(Value::Record(one));
        } else if SIZED.iter().any(|name| has(name)) {
            sizes.push(mark);
        } else if let (false, Some((sign, value))) = (
            has("face") || has("faces") || has("datum") || has("tolerance"),
            ["ra", "rz"]
                .into_iter()
                .find_map(|name| Some((name, mark.field(name)?.number()?.base))),
        ) {
            let sign = if sign == "ra" { "Ra" } else { "Rz" };
            put(fields, "roughness", Value::Text(format!("{sign} {value}")));
        } else {
            faces.push(within(mark));
        }
    }
    if let Some(index) = told.iter().position(|one: &Told| one.of.is_empty()) {
        let whole = told.remove(index);
        match whole.sizes {
            Value::List(names) => sizes.extend(names),
            off => put(fields, "dims", off),
        }
    }
    some(fields, "dims", sizes);
    some(fields, "marks", faces);
    some(fields, "medium", media);
    told
}

fn within(mark: Value) -> Value {
    let Some(of) = text(&mark, "of").map(str::to_owned) else {
        return mark;
    };
    let Value::Record(fields) = mark else {
        return mark;
    };
    let under = |value: Value| match value {
        Value::Text(face) => Value::Text(format!("{of}.{face}")),
        Value::List(faces) => Value::List(
            faces
                .into_iter()
                .map(|face| match face {
                    Value::Text(face) => Value::Text(format!("{of}.{face}")),
                    other => other,
                })
                .collect(),
        ),
        other => other,
    };
    Value::Record(
        fields
            .into_iter()
            .filter(|(name, _)| name != "of")
            .map(|(name, value)| match name.as_str() {
                "face" | "faces" => (name, under(value)),
                _ => (name, value),
            })
            .collect(),
    )
}

fn title(node: &Node, value: &Value) -> Result<Value, PaperError> {
    let Value::List(rows) = value else {
        return Ok(value.clone());
    };
    let row = |row: &Value| match row {
        Value::List(cells) => {
            let (first, rest) = cells.split_first()?;
            let value = match rest {
                [one] => one.clone(),
                [] => return None,
                more => Value::List(more.to_vec()),
            };
            Some((first.text()?.to_owned(), value))
        }
        _ => None,
    };
    let found: Option<Fields> = rows.iter().map(row).collect();
    found.map(Value::Record).ok_or_else(|| {
        wrong(
            node,
            "the title is the name, or rows such as [\"number\", \"A-01\"]",
        )
    })
}

fn table(value: Value) -> Value {
    let Value::Record(fields) = value else {
        return value;
    };
    let cell = |cell: Value| match cell {
        Value::List(two) => Value::Record(vec![("split".to_owned(), Value::List(two))]),
        other => other,
    };
    let row = |row: Value| match row {
        Value::List(cells) => Value::List(cells.into_iter().map(cell).collect()),
        other => other,
    };
    Value::Record(
        fields
            .into_iter()
            .map(|(name, value)| match (name.as_str(), value) {
                ("rows", Value::List(rows)) => {
                    (name, Value::List(rows.into_iter().map(row).collect()))
                }
                (_, value) => (name, value),
            })
            .collect(),
    )
}

pub(crate) fn apply_views(node: &mut Node, given: &[Value]) -> Result<(), PaperError> {
    let mut views = Views::default();
    let mut scale = None;
    for value in given {
        let whole = filled(value, "outline").is_none()
            && value.field("at").is_none()
            && value.field("r").is_none()
            && value.field("of").is_none();
        match value {
            Value::Text(_) => views.names.push(value.clone()),
            Value::Record(fields) if whole => {
                scale = value.field("scale").cloned().or(scale);
                let rest = fields.iter().filter(|(name, _)| name != "scale").cloned();
                let rest: Fields = rest.collect();
                if !rest.is_empty() {
                    views.read(node, &Value::Record(rest))?;
                }
            }
            _ => views.read(node, value)?,
        }
    }
    let mut fields = Fields::new();
    views.write(&mut fields);
    fields.extend(scale.map(|scale| ("scale".to_owned(), scale)));
    fields.push((NEW.to_owned(), Value::Flag(true)));
    cad(node, |own| {
        for (name, value) in fields {
            put(own, &name, value);
        }
    });
    Ok(())
}

pub(crate) fn papers(node: &mut Node) -> Result<(), PaperError> {
    for child in &mut node.nodes {
        papers(child)?;
    }
    match node.paper.take() {
        Some(paper) => apply(node, &paper),
        None => Ok(()),
    }
}

fn apply(node: &mut Node, paper: &Value) -> Result<(), PaperError> {
    known(node, "Paper", paper, &PAPER)?;
    if let Some(size) = text(paper, "size")
        && crate::layout::plan::paper(size).is_none()
    {
        return Err(wrong(node, &format!("there is no sheet size `{size}`")));
    }
    if let Some(std_name) = text(paper, "standard")
        && !std_name.contains('.')
        && crate::layout::rules::standard::lookup_key(std_name).is_none()
    {
        return Err(wrong(node, &format!("there is no standard `{std_name}`")));
    }
    if let Some(lang) = text(paper, "language")
        && !matches!(lang.split('-').next(), Some(s) if s.eq_ignore_ascii_case("en") || s.eq_ignore_ascii_case("vi"))
    {
        return Err(wrong(node, &format!("language is \"en\" or \"vi\", not `{lang}`")));
    }
    let mut fields = copied(paper, &[("size", "sheet"), ("scale", "scale")]);
    let (standard, general) = crate::layout::rules::standard::told(paper.field("standard"));
    fields.extend(standard.map(|standard| ("standard".to_owned(), standard)));
    let language = text(paper, "language").unwrap_or("en");
    fields.push(word("language", language));
    fields.push(word("general", &general));
    fields.push(("limits".to_owned(), Value::Flag(true)));
    let mut views = Views::default();
    for value in flat(paper.field("views")) {
        views.read(node, &value)?;
    }
    views.write(&mut fields);
    let mut told = Vec::new();
    if let Some(given) = paper.field("marks") {
        told = marks(given, &mut fields);
    }
    if let Some(given) = filled(paper, "title") {
        fields.push(("title".to_owned(), title(node, given)?));
    }
    if let Some(given) = paper.field("tables") {
        let tables = items(Some(given)).into_iter().map(table).collect();
        fields.push(("tables".to_owned(), Value::List(tables)));
        fields.push(("teeth".to_owned(), Value::Flag(false)));
        fields.push(("shafts".to_owned(), Value::Flag(false)));
    }
    if let Some(given) = paper.field("notes") {
        fields.push(("notes".to_owned(), given.clone()));
        fields.push(("heat".to_owned(), Value::Flag(false)));
        fields.push(("requirements".to_owned(), Value::Flag(false)));
    }
    fields.push((NEW.to_owned(), Value::Flag(true)));
    for one in told {
        let first = one.of.split('.').next().unwrap_or_default();
        if node.gone.iter().any(|name| name == first) {
            continue;
        }
        let Some(part) = found(node, &one.of) else {
            return Err(wrong(
                node,
                &format!("a mark gives the sizes of `{}`, which is not here", one.of),
            ));
        };
        cad(part, |fields| put(fields, "dims", one.sizes));
    }
    cad(node, |own| {
        for (name, value) in fields {
            put(own, &name, value);
        }
    });
    Ok(())
}

fn found<'n>(node: &'n mut Node, path: &str) -> Option<&'n mut Node> {
    let (first, rest) = path.split_once('.').unwrap_or((path, ""));
    let child = node.nodes.iter_mut().find(|child| child.name == first)?;
    if rest.is_empty() {
        Some(child)
    } else {
        found(child, rest)
    }
}

pub(crate) fn cad(node: &mut Node, change: impl FnOnce(&mut Fields)) {
    for fact in &mut node.facts {
        if fact.name == "cad"
            && let Value::Record(fields) = &mut fact.value
        {
            change(fields);
            return;
        }
    }
    let mut fields = Fields::new();
    change(&mut fields);
    node.facts.retain(|fact| fact.name != "cad");
    node.facts.push(Fact::new(
        "cad".to_owned(),
        Value::Record(fields),
        false,
        false,
    ));
}
