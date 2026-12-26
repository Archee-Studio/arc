use std::collections::HashSet;

use arc_syntax::nearest;

use crate::value::Value;

pub const DIRECTIONS: [&str; 10] = [
    "front", "back", "left", "right", "top", "bottom", "up", "down", "out", "in",
];

const ALL_CORNERS: [&str; 4] = ["front left", "front right", "back left", "back right"];
const TOP_CORNERS: [&str; 4] = ["top front", "top back", "top left", "top right"];
const BOTTOM_CORNERS: [&str; 4] = ["bottom front", "bottom back", "bottom left", "bottom right"];

#[must_use]
pub fn expand_corner_shorthand(name: &str) -> Option<&'static [&'static str]> {
    match name {
        "all" | "upright" => Some(&ALL_CORNERS),
        "top" => Some(&TOP_CORNERS),
        "bottom" => Some(&BOTTOM_CORNERS),
        _ => None,
    }
}

pub fn validate_direction(word: &str) -> Result<&'static str, String> {
    if let Some(found) = DIRECTIONS.into_iter().find(|known| *known == word) {
        return Ok(found);
    }
    let fix = nearest(word, DIRECTIONS).map_or_else(
        || format!("use one of {}", DIRECTIONS.join(", ")),
        |near| format!("did you mean `{near}`?"),
    );
    Err(format!("unknown direction \"{word}\"; {fix}"))
}

pub fn facing_to_flip(facing: &str) -> Result<bool, String> {
    match facing {
        "out" => Ok(false),
        "in" => Ok(true),
        _ => {
            let hint = nearest(facing, ["out", "in"])
                .map_or_else(String::new, |near| format!(" (did you mean `{near}`?)"));
            Err(format!(
                "invalid `facing` value \"{facing}\"{hint}; use \"out\" or \"in\""
            ))
        }
    }
}

pub fn along_to_view(axis: &str) -> Result<&'static str, String> {
    match axis {
        "x" => Ok("right"),
        "y" => Ok("back"),
        "z" => Ok("top"),
        _ => {
            let hint = nearest(axis, ["x", "y", "z"])
                .map_or_else(String::new, |near| format!(" (did you mean `{near}`?)"));
            Err(format!(
                "invalid `along` axis \"{axis}\"{hint}; use \"x\", \"y\", or \"z\""
            ))
        }
    }
}

#[must_use]
pub fn resolve_export_chain(exports: &[(String, String)], name: &str) -> Option<String> {
    let mut current = name.to_owned();
    let mut seen = HashSet::new();
    let mut resolved = false;
    while seen.insert(current.clone()) {
        let Some((_, target)) = exports.iter().find(|(alias, _)| alias == &current) else {
            break;
        };
        resolved = true;
        current.clone_from(target);
    }
    resolved.then_some(current)
}

pub fn deep_merge_records(base: &mut Vec<(String, Value)>, overlay: Vec<(String, Value)>) {
    for (key, value) in overlay {
        if let Some((_, existing)) = base.iter_mut().find(|(k, _)| k == &key) {
            match (existing, value) {
                (Value::Record(left), Value::Record(right)) => deep_merge_records(left, right),
                (slot, new_val) => *slot = new_val,
            }
        } else {
            base.push((key, value));
        }
    }
}
