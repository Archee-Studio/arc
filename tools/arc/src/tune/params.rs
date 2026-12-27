use std::collections::{BTreeMap, HashMap};
use std::io::Read as _;

use arc_design::{Ask, Lever, Library, Spot, Study, Value, attempt};
use arc_syntax::{Dims, Unit, describe, unit};
use serde::Deserialize;

use crate::folder::find;

#[derive(Deserialize)]
#[serde(untagged)]
pub(crate) enum ParamInput {
    Number(f64),
    Text(String),
    Typed { value: f64, unit: String },
}

pub(crate) fn study(library: &Library, part: Option<&str>) -> Result<Study, String> {
    let ask = Ask {
        study: true,
        light: true,
        ..crate::engine::ask()
    };
    let (design, _) = attempt(library, part, &ask).map_err(|reports| find::shown(&reports))?;
    design
        .study
        .map(|found| *found)
        .ok_or_else(|| "this part has no tunable numeric inputs\n".to_owned())
}

fn suggest(study: &Study, key: &str) -> String {
    let paths = study
        .levers
        .iter()
        .flat_map(|lever| lever.paths.iter().map(String::as_str));
    let tails = study
        .levers
        .iter()
        .flat_map(|lever| lever.paths.iter().filter_map(|p| p.rsplit('.').next()));
    let mut names: Vec<&str> = paths.chain(tails).collect();
    names.sort_unstable();
    names.dedup();
    crate::suggest::format_fix(
        key,
        names.iter().copied(),
        "this part has no numeric literal inputs",
    )
}

fn lever_dims(lever: &Lever, key: &str) -> Result<Dims, String> {
    lever
        .value
        .number()
        .map(|quantity| quantity.dims)
        .ok_or_else(|| format!("`{key}` is not a numeric input\n"))
}

#[derive(Debug)]
pub(crate) struct Index {
    study: Study,
    paths: HashMap<String, Option<usize>>,
}

impl Index {
    pub(crate) fn new(study: Study) -> Self {
        let mut paths = HashMap::<String, Option<usize>>::new();
        for (i, lever) in study.levers.iter().enumerate() {
            for path in &lever.paths {
                if let Some((_, tail)) = path.rsplit_once('.') {
                    paths
                        .entry(tail.to_owned())
                        .and_modify(|known| {
                            if *known != Some(i) {
                                *known = None;
                            }
                        })
                        .or_insert(Some(i));
                }
            }
        }
        for (i, lever) in study.levers.iter().enumerate().rev() {
            for path in &lever.paths {
                paths.insert(path.clone(), Some(i));
            }
        }
        Self { study, paths }
    }

    pub(crate) fn resolve(&self, key: &str) -> Result<(Spot, Dims), String> {
        if let Some(Some(i)) = self.paths.get(key)
            && let Some(lever) = self.study.levers.get(*i)
        {
            return Ok((lever.spot, lever_dims(lever, key)?));
        }
        resolve_spot(&self.study, key)
    }
}

pub(crate) fn resolve_spot(study: &Study, key: &str) -> Result<(Spot, Dims), String> {
    if let Some(exact) = study
        .levers
        .iter()
        .find(|lever| lever.paths.iter().any(|path| path == key))
    {
        return Ok((exact.spot, lever_dims(exact, key)?));
    }
    if key.contains('.') {
        let suffix = format!(".{key}");
        let ends: Vec<&Lever> = study
            .levers
            .iter()
            .filter(|lever| lever.paths.iter().any(|path| path.ends_with(&suffix)))
            .collect();
        match ends.as_slice() {
            [only] => return Ok((only.spot, lever_dims(only, key)?)),
            [] => {}
            many => {
                let paths: Vec<&str> = many
                    .iter()
                    .filter_map(|lever| lever.paths.first().map(String::as_str))
                    .collect();
                return Err(format!(
                    "ambiguous parameter `{key}` matches {}\n    fix: use a fuller path\n",
                    paths.join(", ")
                ));
            }
        }
    }
    let tail_matches: Vec<&Lever> = study
        .levers
        .iter()
        .filter(|lever| {
            lever
                .paths
                .iter()
                .any(|path| path.rsplit('.').next() == Some(key))
        })
        .collect();
    match tail_matches.as_slice() {
        [only] => Ok((only.spot, lever_dims(only, key)?)),
        [] => Err(format!(
            "unknown parameter `{key}`\n    fix: {}\n",
            suggest(study, key)
        )),
        many => {
            let paths: Vec<&str> = many
                .iter()
                .filter_map(|lever| lever.paths.first().map(String::as_str))
                .collect();
            Err(format!(
                "ambiguous parameter `{key}` matches {}\n    fix: use a full path\n",
                paths.join(", ")
            ))
        }
    }
}

fn split_number(text: &str) -> Result<(&str, &str), String> {
    let trimmed = text.trim();
    let bytes = trimmed.as_bytes();
    let mut index = 0;
    if matches!(bytes.get(index), Some(b'+' | b'-')) {
        index += 1;
    }
    let mut digits = false;
    let mut dot = false;
    while let Some(&byte) = bytes.get(index) {
        if byte.is_ascii_digit() {
            digits = true;
            index += 1;
        } else if byte == b'.' && !dot {
            dot = true;
            index += 1;
        } else {
            break;
        }
    }
    if !digits {
        return Err(format!("`{text}` is not a number with optional unit\n"));
    }
    if matches!(bytes.get(index), Some(b'e' | b'E')) {
        let mut exp = index + 1;
        if matches!(bytes.get(exp), Some(b'+' | b'-')) {
            exp += 1;
        }
        let exp_start = exp;
        while bytes.get(exp).is_some_and(u8::is_ascii_digit) {
            exp += 1;
        }
        if exp > exp_start {
            index = exp;
        }
    }
    let (num, rest) = trimmed
        .split_at_checked(index)
        .ok_or_else(|| format!("`{text}` cannot be split\n"))?;
    Ok((num, rest.trim()))
}

pub(crate) fn parse_quantity(text: &str) -> Result<(f64, Option<Unit>), String> {
    let (num_text, unit_text) = split_number(text)?;
    let number = num_text
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite())
        .ok_or_else(|| format!("`{num_text}` is not a finite number\n"))?;
    if unit_text.is_empty() {
        return Ok((number, None));
    }
    let parsed =
        unit(unit_text).ok_or_else(|| format!("unknown unit `{unit_text}` in `{text}`\n"))?;
    Ok((number * parsed.factor, Some(parsed)))
}

pub(crate) fn check_dims(key: &str, expected: Dims, found: &Unit) -> Result<(), String> {
    if found.dims != expected {
        return Err(format!(
            "`{key}` expects {}, got {} ({})\n",
            describe(expected),
            describe(found.dims),
            found.name
        ));
    }
    Ok(())
}

pub(crate) struct RawTerm {
    pub(crate) base: f64,
    pub(crate) unit: Option<Unit>,
}

pub(crate) fn parse_term(text: &str) -> Result<RawTerm, String> {
    let (base, unit) = parse_quantity(text)?;
    Ok(RawTerm { base, unit })
}

pub(crate) fn resolve_term(
    term: &RawTerm,
    fallback: Option<&Unit>,
    param: &str,
    expected: Dims,
) -> Result<f64, String> {
    match term.unit.as_ref() {
        Some(found) => {
            check_dims(param, expected, found)?;
            Ok(term.base)
        }
        None => Ok(fallback.map_or(term.base, |unit| term.base * unit.factor)),
    }
}

pub(crate) fn format_quantity(value: f64, unit: Option<&Unit>) -> String {
    let (shown, suffix) = match unit {
        Some(unit) => (value / unit.factor, unit.name.as_str()),
        None => (value, ""),
    };
    let clean = if shown == 0.0 { 0.0 } else { shown };
    let text = format!("{clean:.6}");
    let trimmed = text.trim_end_matches('0').trim_end_matches('.');
    if suffix.is_empty() {
        trimmed.to_owned()
    } else {
        format!("{trimmed} {suffix}")
    }
}

fn read_input(source: &str) -> Result<String, String> {
    if source == "-" {
        let mut text = String::new();
        std::io::stdin()
            .read_to_string(&mut text)
            .map_err(|err| format!("stdin cannot be read: {err}\n"))?;
        Ok(text)
    } else {
        std::fs::read_to_string(source).map_err(|err| format!("{source} cannot be read: {err}\n"))
    }
}

pub(crate) fn parse_entry(key: &str, input: ParamInput, expected: Dims) -> Result<f64, String> {
    match input {
        ParamInput::Number(value) => {
            if !value.is_finite() {
                return Err(format!("`{key}` must be a finite number\n"));
            }
            Ok(value)
        }
        ParamInput::Text(text) => {
            let (base, parsed) = parse_quantity(&text)?;
            if let Some(parsed) = parsed.as_ref() {
                check_dims(key, expected, parsed)?;
            }
            Ok(base)
        }
        ParamInput::Typed { value, unit: name } => {
            if !value.is_finite() {
                return Err(format!("`{key}` must be a finite number\n"));
            }
            let trimmed = name.trim();
            if trimmed.is_empty() {
                return Ok(value);
            }
            let parsed =
                unit(trimmed).ok_or_else(|| format!("unknown unit `{trimmed}` for `{key}`\n"))?;
            check_dims(key, expected, &parsed)?;
            Ok(value * parsed.factor)
        }
    }
}

pub(crate) fn load(
    library: &Library,
    part: Option<&str>,
    source: &str,
) -> Result<Vec<(Spot, f64)>, String> {
    let text = read_input(source)?;
    let map: BTreeMap<String, ParamInput> = serde_json::from_str(&text)
        .map_err(|err| format!("{source} is not a valid parameter object: {err}\n"))?;
    if map.is_empty() {
        return Ok(Vec::new());
    }
    let found = study(library, part)?;
    let mut swaps: Vec<(Spot, f64)> = Vec::with_capacity(map.len());
    for (key, input) in map {
        let (spot, dims) = resolve_spot(&found, &key)?;
        let value = parse_entry(&key, input, dims)?;
        if let Some((_, slot)) = swaps.iter_mut().find(|(known, _)| *known == spot) {
            *slot = value;
        } else {
            swaps.push((spot, value));
        }
    }
    Ok(swaps)
}

pub(crate) fn display_unit(study: &Study, spot: Spot) -> Option<Unit> {
    let lever = study.levers.iter().find(|lever| lever.spot == spot)?;
    let Value::Number(quantity) = &lever.value else {
        return None;
    };
    let (_, name) = quantity.shown();
    if name.is_empty() { None } else { unit(&name) }
}
