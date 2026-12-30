use arc_compiler::check::JOIN_WORDS;
use arc_compiler::syntax::JoinKind;
use arc_machine::{Join, Machine, Node, Quantity, Value};

use super::things::{Thing, above, bare, strip_root, under};

const FACES: [&str; 9] = ["start", "end", "side", "top", "bottom", "front", "back", "left", "right"];

pub(super) struct Told {
    pub group: Option<String>,
    pub line: String,
    pub full: String,
    pub options: Vec<String>,
    pub numbers: bool,
}

pub(super) struct Names<'a> {
    pub things: &'a [Thing<'a>],
    pub names: &'a [String],
}

impl Names<'_> {
    pub(super) fn of<'p>(&self, path: &'p str) -> Option<(usize, &'p str)> {
        self.things.iter().enumerate().find_map(|(at, thing)| {
            let rest = path.strip_prefix(thing.node.path.as_str())?;
            (rest.is_empty() || rest.starts_with(['.', '#'])).then(|| (at, rest.trim_start_matches('.')))
        })
    }

    pub(super) fn say(&self, path: &str) -> String {
        let (whole, rest) = match self.of(path) {
            Some((at, rest)) => (self.names.get(at).cloned().unwrap_or_default(), rest),
            None => match path.rsplit_once('.') {
                Some((head, face)) if FACES.contains(&face) => (format!("`{head}`"), face),
                _ => (format!("`{path}`"), ""),
            },
        };
        let (inner, face) = match rest.rsplit_once('.') {
            Some((inner, face)) if FACES.contains(&face) => (inner, face),
            None if FACES.contains(&rest) => ("", rest),
            _ => (rest, ""),
        };
        let mut said = String::new();
        if !face.is_empty() {
            said.push_str(&format!("the {face} of "));
        }
        if !inner.is_empty() {
            said.push_str(&format!("`{inner}` of "));
        }
        said + &whole
    }
}

pub(super) fn mm(value: f64) -> String {
    let text = format!("{value:.1}");
    let text = text.strip_suffix(".0").map_or(text.clone(), str::to_owned);
    if text == "-0" { "0".to_owned() } else { text }
}

pub(super) fn said(value: &Value) -> String {
    match value {
        Value::Number(number) => match number.angle() {
            Some(rad) => format!("{} deg", mm(rad.to_degrees())),
            None => value.to_string(),
        },
        Value::List(items) => format!("[{}]", items.iter().map(said).collect::<Vec<_>>().join(", ")),
        Value::Text(text) => text.clone(),
        other => other.to_string(),
    }
}

fn size_of(value: &Value) -> Value {
    match value {
        Value::Number(number) => Value::Number(Quantity { base: number.base.abs(), ..number.clone() }),
        other => other.clone(),
    }
}

fn from_side(name: &str, value: &Value) -> String {
    match value.number().map(|number| number.base) {
        Some(base) if base < 0.0 => format!("{} outside the {name} side", said(&size_of(value))),
        Some(base) if base == 0.0 => format!("level with the {name} side"),
        _ => format!("{} in from the {name} side", said(value)),
    }
}

fn option_words(name: &str, value: &Value, host: &str) -> Option<String> {
    let shown = said(value);
    let ends = host.ends_with(".start") || host.ends_with(".end");
    Some(match name {
        "centred" if value.flag() == Some(true) => "centred on the face".to_owned(),
        "flip" if value.flag() == Some(true) => "turned end for end".to_owned(),
        "centred" | "flip" => return None,
        "facing" => format!("facing {shown}"),
        "left" | "right" | "front" | "back" | "top" | "bottom" => from_side(name, value),
        "from" => format!("measured from the sides of `{shown}`"),
        "at" if ends => format!("{shown} up from the middle"),
        "at" => match value.number().map(|number| number.base) {
            Some(base) if base < 0.0 => format!("{} before its start", said(&size_of(value))),
            _ => format!("{shown} along it, from its start"),
        },
        "across" => format!("{shown} across, from the middle"),
        "lift" => match value.number().map(|number| number.base) {
            Some(base) if base < 0.0 => format!("sunk {} into the face", said(&size_of(value))),
            _ => format!("{shown} off the face"),
        },
        "round" => format!("cast in one piece with it, round {shown}"),
        "r" => format!("on a ring of radius {shown}"),
        "count" if shown == "1" => return None,
        "count" => format!("{shown} of them"),
        "around" => format!("at {shown} around the axis"),
        "grid" => format!("rows and columns {shown}"),
        "step" => format!("spaced {shown}"),
        "mirror" => format!("a second one mirrored in the {shown} plane"),
        "gap" => format!("{shown} apart"),
        "overlap" => match value {
            Value::Flag(true) => "meant to share space with it".to_owned(),
            Value::Flag(false) => return None,
            _ => format!("meant to share space: {shown}"),
        },
        "mesh" => "its teeth run in the other's".to_owned(),
        "when" => return None,
        other => format!("{other} {shown}"),
    })
}

fn typed(value: &Value) -> bool {
    matches!(value, Value::Number(_)) || matches!(value, Value::List(items) if items.iter().any(typed))
}

fn told(owner: &Node, join: &Join, group: Option<&str>, names: &Names<'_>) -> Told {
    let full = |name: &String| bare(&format!("{}.{name}", owner.path)).to_owned();
    let hosts: Vec<String> = join.hosts.iter().map(full).collect();
    let way = match join.kind {
        JoinKind::On => "sits on",
        JoinKind::In => "goes into",
        JoinKind::Chain => "lies on one axis, end to end, with",
    };
    let others: Vec<String> = match join.kind {
        JoinKind::Chain => join.targets.iter().map(full).collect(),
        _ => hosts,
    };
    let host = others.first().map_or("", String::as_str);
    let given = JOIN_WORDS.iter().filter_map(|word| join.options.get_key_value(word.name));
    let options = given.filter_map(|(name, value)| option_words(name, value, host));
    let listed = |each: Vec<String>| each.join(", ");
    Told {
        group: group.map(str::to_owned),
        line: format!("{way} {}", listed(others.iter().map(|one| names.say(one)).collect())),
        full: format!("{way} {}", listed(others.clone())),
        options: options.collect(),
        numbers: join.options.iter().any(|(name, value)| name != "count" && name != "overlap" && typed(value)),
    }
}

fn inner(machine: &Machine, thing: &Thing<'_>, names: &Names<'_>) -> Vec<Told> {
    let path = thing.node.path.as_str();
    let mut found = Vec::new();
    for owner in machine.design.root.walk().filter(|owner| !under(&owner.path, path)) {
        for join in &owner.joins {
            let full = |name: &String| bare(&format!("{}.{name}", owner.path)).to_owned();
            let own = join.targets.iter().map(full).find_map(|target| {
                target.strip_prefix(path).and_then(|rest| rest.strip_prefix('.')).map(str::to_owned)
            });
            if let Some(own) = own {
                let told = told(owner, join, None, names);
                found.push(Told {
                    line: format!("its `{own}` {}", told.line),
                    full: format!("its {own} {}", told.full),
                    ..told
                });
            }
        }
    }
    found
}

pub(super) fn of(machine: &Machine, thing: &Thing<'_>, names: &Names<'_>) -> Vec<Told> {
    let root = &machine.design.root;
    let path = thing.node.path.as_str();
    for level in std::iter::once(path).chain(above(path)).take_while(|level| *level != root.path) {
        let mut found: Vec<Told> = Vec::new();
        for owner in root.walk() {
            for join in &owner.joins {
                let mine = |name: &String| bare(&format!("{}.{name}", owner.path)) == level;
                if join.targets.iter().any(mine) {
                    let one = told(owner, join, (level != path).then(|| strip_root(root, level)), names);
                    if !found.iter().any(|known| known.full == one.full && known.options == one.options) {
                        found.push(one);
                    }
                }
            }
        }
        if level == path && found.is_empty() {
            found = inner(machine, thing, names);
        }
        if !found.is_empty() {
            return found;
        }
    }
    Vec::new()
}
