use std::sync::OnceLock;

use arc_machine::{Node, Value};
use arc_kernel::solid::V3;

pub(crate) use crate::layout::rules::tongue::Tongue;
use crate::project::view::detail::spot;
use crate::project::view::level::pool::ends;
use crate::project::view::level::{DrawMode, Medium, MediumKind};

fn parse_up(value: Option<&Value>, source: &str) -> Result<V3, String> {
    let Some(value) = value else {
        return Ok(V3::Z);
    };
    let Some(Value::List(items)) = Some(value) else {
        return Err(format!(
            "{source}.up must be a 3-number unit vector like [0, 0, 1]"
        ));
    };
    let [x, y, z] = items.as_slice() else {
        return Err(format!("{source}.up must have 3 numbers like [0, 0, 1]"));
    };
    let (Some(x), Some(y), Some(z)) = (
        x.number().map(|q| q.base),
        y.number().map(|q| q.base),
        z.number().map(|q| q.base),
    ) else {
        return Err(format!("{source}.up entries must be numbers"));
    };
    let vec = V3::new(x, y, z);
    let len = vec.size();
    if !len.is_finite() || len < 1e-9 {
        return Err(format!("{source}.up cannot be zero"));
    }
    Ok(vec * (1.0 / len))
}

fn parse_views(value: Option<&Value>) -> Option<Vec<String>> {
    match value {
        Some(Value::List(items)) => Some(
            items
                .iter()
                .filter_map(Value::text)
                .map(str::to_owned)
                .collect(),
        ),
        Some(one) => Some(one.text().map(str::to_owned).into_iter().collect()),
        None => None,
    }
}

fn capitalize(word: &str) -> String {
    let mut chars = word.chars();
    let Some(first) = chars.next() else {
        return String::new();
    };
    first.to_uppercase().chain(chars).collect()
}

fn default_label(tongue: &Tongue, kind: MediumKind, slot: &str) -> String {
    if kind == MediumKind::Oil {
        let key = match slot {
            "highest" => "Highest oil level",
            "lowest" => "Lowest oil level",
            _ => "Oil level",
        };
        return tongue.say(key);
    }
    let noun = tongue.say(kind.noun());
    let level = tongue.say("level");
    match slot {
        "highest" => format!("{} {} {}", tongue.say("Highest"), noun, level),
        "lowest" => format!("{} {} {}", tongue.say("Lowest"), noun, level),
        _ => format!("{} {}", capitalize(&noun), level),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Origin {
    Medium,
    OilAlias,
}

fn owner_rel<'a>(root: &Node, owner: &'a Node) -> &'a str {
    if owner.path == root.path {
        return "";
    }
    owner
        .path
        .strip_prefix(root.path.as_str())
        .map_or("", |rest| rest.trim_start_matches('.'))
}

fn parse_one(
    root: &Node,
    owner: &Node,
    value: &Value,
    source: &str,
    default_kind: MediumKind,
    origin: Origin,
) -> Result<Medium, String> {
    let alias_oil = origin == Origin::OilAlias;
    let number = |name: &str| value.field(name).and_then(Value::number).map(|q| q.base);
    let kind = if alias_oil {
        MediumKind::Oil
    } else {
        match value.field("kind").and_then(Value::text) {
            None => default_kind,
            Some(text) => MediumKind::parse(text).ok_or_else(|| {
                format!(
                    "{source} has unknown kind `{text}`; use oil, water, coolant, fuel, liquid, gas, granular, soil, concrete or solid_fill"
                )
            })?,
        }
    };
    let mode = if alias_oil {
        DrawMode::Bath
    } else {
        match value.field("mode").and_then(Value::text) {
            None => kind.default_mode(),
            Some(text) => DrawMode::parse(text).ok_or_else(|| {
                format!("{source} has unknown mode `{text}`; use bath, surface or fill")
            })?,
        }
    };
    let up = parse_up(value.field("up"), source)?;
    let Some(high) = number("high") else {
        return Err(format!(
            "{source} needs the highest level: {{ kind = \"{}\", high = 120 mm, low = 100 mm }}",
            kind.noun()
        ));
    };
    let low = number("low");
    let rel = owner_rel(root, owner);
    let own = spot(root, rel);
    if let Some(own) = &own {
        let (floor, top) = ends(own, up);
        let held = floor < high && high <= top && low.is_none_or(|low| floor < low && low <= high);
        if !held {
            let levels = low.map_or_else(
                || format!("at {high} mm"),
                |low| format!("between {low} and {high} mm"),
            );
            let name = if rel.is_empty() { "the design" } else { rel };
            return Err(format!(
                "the {} of {source} stands {levels}, and {name} runs from {floor} to {top} mm",
                kind.noun()
            ));
        }
    }
    let tongue = Tongue::of(root);
    let words = if let Some(low_at) = low {
        let hi_word = value
            .field("highest")
            .and_then(Value::text)
            .map_or_else(|| default_label(&tongue, kind, "highest"), str::to_owned);
        let lo_word = value
            .field("lowest")
            .and_then(Value::text)
            .map_or_else(|| default_label(&tongue, kind, "lowest"), str::to_owned);
        vec![
            (high, hi_word),
            (low_at, lo_word),
        ]
    } else {
        let word = value
            .field("label")
            .or_else(|| value.field("highest"))
            .and_then(Value::text)
            .map_or_else(|| default_label(&tongue, kind, "label"), str::to_owned);
        vec![(high, word)]
    };
    let views = parse_views(value.field("views"));
    Ok(Medium {
        owner: owner.path.clone(),
        own: own.filter(|_| !rel.is_empty()),
        kind,
        mode,
        up,
        high,
        words,
        brief: low.is_some() && ["highest", "lowest"].iter().all(|name| value.field(name).is_none()),
        views,
        room: OnceLock::new(),
    })
}

pub(crate) fn read(root: &Node) -> Result<Vec<Medium>, String> {
    if matches!(root.hint("cad", "medium"), Some(Value::Flag(false))) {
        return Ok(Vec::new());
    }
    let mut out: Vec<Medium> = Vec::new();
    for owner in root.walk() {
        let above = |known: &Medium| {
            let rest = owner.path.strip_prefix(known.owner.as_str());
            rest.is_some_and(|rest| rest.starts_with('.'))
        };
        if out.iter().any(above) {
            continue;
        }
        let source = |key: &str| {
            if owner.path == root.path {
                format!("cad.{key}")
            } else {
                format!("{}.cad.{key}", owner.path)
            }
        };
        let given = [
            ("medium", MediumKind::Liquid, Origin::Medium),
            ("oil", MediumKind::Oil, Origin::OilAlias),
        ]
        .into_iter()
        .find_map(|(key, kind, origin)| Some((owner.hint("cad", key)?, key, kind, origin)));
        let Some((value, key, kind, origin)) = given else {
            continue;
        };
        let source = source(key);
        let items = match value {
            Value::Flag(false) => continue,
            Value::List(items) => items.as_slice(),
            Value::Record(_) => std::slice::from_ref(value),
            _ => {
                return Err(format!(
                    "{source} takes the levels: {{ kind = \"water\", high = 120 mm, low = 100 mm }}, or false"
                ));
            }
        };
        if items.len() > 1 {
            return Err(format!(
                "{source} names {} liquids for one room; write each one on the part that holds it",
                items.len()
            ));
        }
        for item in items {
            out.push(parse_one(root, owner, item, &source, kind, origin)?);
        }
    }
    Ok(out)
}
