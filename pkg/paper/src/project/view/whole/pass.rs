use crate::lower::{Design, Node, Value};

pub(crate) use crate::layout::rules::standard::place;
use crate::project::view::whole::{cad, put, told};

type Fields = Vec<(String, Value)>;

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
    let of = value.field("of").and_then(Value::text)?;
    Some((of, fields))
}

fn rows(root: &Node) -> Vec<(&str, &Fields)> {
    match root.hint("cad", "sheets") {
        Some(Value::List(items)) => items.iter().filter_map(row).collect(),
        Some(one) => row(one).into_iter().collect(),
        None => Vec::new(),
    }
}

pub(crate) fn strangers(root: &Node) -> Vec<String> {
    let lost = rows(root).into_iter().map(|(of, _)| of);
    let lost = lost.filter(|of| root.find(of).is_none());
    lost.map(str::to_owned).collect()
}

pub(crate) fn tallied(part: &mut Design, copies: Option<usize>, mass: Option<f64>) {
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
