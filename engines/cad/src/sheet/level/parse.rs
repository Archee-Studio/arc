use std::collections::HashSet;

use arc_design::{Node, Value};
use arc_solid::{Box3, V3};

use super::super::detail::{lost, spot};
use super::{DrawMode, Medium, MediumKind, axis_span};
use crate::tongue::Tongue;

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

fn format_level(word: &str, at: f64, floor: f64, above: &str) -> String {
    let deep = ((at - floor) * 10.0).round() / 10.0;
    format!("{word}, {deep}\u{a0}mm {above}")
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

fn resolve_room(root: &Node, owner: &Node, path: &str) -> Result<(Box3, String), String> {
    let rel = owner_rel(root, owner);
    let full = if rel.is_empty() {
        path.to_owned()
    } else {
        format!("{rel}.{path}")
    };
    if let Some(room) = spot(root, &full) {
        return Ok((room, full));
    }
    if !rel.is_empty()
        && let Some(room) = spot(root, path)
    {
        return Ok((room, path.to_owned()));
    }
    Err(lost(owner, path))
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
    let path = value.field("of").and_then(Value::text);
    let Some(path) = path else {
        return Err(format!(
            "{source} names the room that holds it and a level along `up`: {{ of = \"base.room\", kind = \"water\", high = 120 mm }}"
        ));
    };
    let (room, qualified) = resolve_room(root, owner, path)
        .map_err(|fix| format!("{source} asks for `{path}`, which is not here; {fix}"))?;
    let (floor, ceil) = axis_span(room, up);
    let Some(high) = number("high") else {
        return Err(format!(
            "{source} requires `high` along `up` for `{path}` ({floor}..{ceil} mm)"
        ));
    };
    let low = number("low");
    let eps = if mode == DrawMode::Fill { 1e-6 } else { 0.0 };
    if let Some(low_at) = low {
        let valid = if mode == DrawMode::Fill {
            floor - eps <= low_at && low_at <= high && high <= ceil + eps
        } else {
            floor < low_at && low_at <= high && high < ceil
        };
        if !valid {
            return Err(format!(
                "the {} of {source} stands between {low_at} and {high} mm, and `{path}` runs from {floor} to {ceil} mm",
                kind.noun()
            ));
        }
    } else {
        let valid = if mode == DrawMode::Fill {
            floor - eps < high && high <= ceil + eps
        } else {
            floor < high && high < ceil
        };
        if !valid {
            return Err(format!(
                "the {} of {source} stands at {high} mm, and `{path}` runs from {floor} to {ceil} mm",
                kind.noun()
            ));
        }
    }
    let tongue = Tongue::of(root);
    let above = tongue.say("above the floor");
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
            (high, format_level(&hi_word, high, floor, &above), true),
            (low_at, format_level(&lo_word, low_at, floor, &above), false),
        ]
    } else {
        let word = value
            .field("label")
            .or_else(|| value.field("highest"))
            .and_then(Value::text)
            .map_or_else(|| default_label(&tongue, kind, "label"), str::to_owned);
        vec![(high, format_level(&word, high, floor, &above), true)]
    };
    let views = parse_views(value.field("views"));
    Ok(Medium {
        of: qualified,
        room,
        kind,
        mode,
        up,
        high,
        words,
        views,
    })
}

pub(super) fn read(root: &Node) -> Result<Vec<Medium>, String> {
    if matches!(root.hint("cad", "medium"), Some(Value::Flag(false))) {
        return Ok(Vec::new());
    }
    let mut out: Vec<Medium> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for owner in root.walk() {
        let is_root = owner.path == root.path;
        let medium_source = if is_root {
            "cad.medium".to_owned()
        } else {
            format!("{}.cad.medium", owner.path)
        };
        let oil_source = if is_root {
            "cad.oil".to_owned()
        } else {
            format!("{}.cad.oil", owner.path)
        };
        let mut node_seen: HashSet<String> = HashSet::new();
        if let Some(value) = owner.hint("cad", "medium") {
            match value {
                Value::Flag(false) => continue,
                Value::Flag(true) => {
                    return Err(format!(
                        "{medium_source} takes a record or list of chambers: [{{ of = \"room\", kind = \"water\", high = 120 mm }}]"
                    ));
                }
                Value::List(items) => {
                    for item in items {
                        let parsed = parse_one(
                            root,
                            owner,
                            item,
                            &medium_source,
                            MediumKind::Liquid,
                            Origin::Medium,
                        )?;
                        node_seen.insert(parsed.of.clone());
                        if seen.insert(parsed.of.clone()) || is_root {
                            out.push(parsed);
                        }
                    }
                }
                Value::Record(_) => {
                    let parsed = parse_one(
                        root,
                        owner,
                        value,
                        &medium_source,
                        MediumKind::Liquid,
                        Origin::Medium,
                    )?;
                    node_seen.insert(parsed.of.clone());
                    if is_root || seen.insert(parsed.of.clone()) {
                        seen.insert(parsed.of.clone());
                        out.push(parsed);
                    }
                }
                _ => {
                    return Err(format!(
                        "{medium_source} takes a record, a list of records, or false"
                    ));
                }
            }
        }
        if let Some(value) = owner.hint("cad", "oil")
            && value.flag().is_none()
        {
            let item = parse_one(
                root,
                owner,
                value,
                &oil_source,
                MediumKind::Oil,
                Origin::OilAlias,
            )?;
            if node_seen.contains(&item.of) {
                return Err(format!(
                    "both {medium_source} and {oil_source} target `{}`; keep only cad.medium",
                    item.of
                ));
            }
            if seen.insert(item.of.clone()) || is_root {
                out.push(item);
            }
        }
    }
    Ok(out)
}
