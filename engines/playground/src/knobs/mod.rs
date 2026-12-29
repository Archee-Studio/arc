pub(crate) mod discover;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Component, Path, PathBuf};

use crate::error::PlaygroundError;
use crate::json::JsonVal;
use crate::json::parse::parse_json;

#[derive(Debug, Clone, PartialEq)]
pub struct KnobDef {
    pub input: String,
    pub name: String,
    pub unit: String,
    pub from: f64,
    pub to: f64,
    pub at: f64,
    pub step: Option<f64>,
    pub turns: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MetricRule {
    pub input: String,
    pub name: String,
    pub at: f64,
    pub power: f64,
    pub most: f64,
    pub unit: String,
    pub hot: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MachineKnobSpec {
    pub id: String,
    pub name: String,
    pub file: Option<String>,
    pub glb: Option<String>,
    pub holds: Option<String>,
    pub hot: BTreeMap<String, String>,
    pub made: BTreeMap<String, String>,
    pub knobs: Vec<KnobDef>,
    pub rules: Vec<MetricRule>,
    pub from_file: Option<String>,
}

pub fn parse_knob_spec(
    json_text: &str,
    from_file: Option<String>,
) -> Result<MachineKnobSpec, PlaygroundError> {
    let val = parse_json(json_text)?;
    let id = required_string(&val, "id")?;
    let name = required_string(&val, "name")?;
    let file = optional_string(&val, "file")?;
    let glb = optional_string(&val, "glb")?;
    let holds = optional_string(&val, "holds")?;
    let hot = parse_string_map(&val, "hot")?;
    let made = parse_string_map(&val, "made")?;
    let knobs = parse_knobs(&val)?;
    let rules = parse_rules(&val)?;
    Ok(MachineKnobSpec {
        id,
        name,
        file,
        glb,
        holds,
        hot,
        made,
        knobs,
        rules,
        from_file,
    })
}

pub fn validate_values(
    spec: &MachineKnobSpec,
    raw: &BTreeMap<String, f64>,
) -> Result<BTreeMap<String, f64>, PlaygroundError> {
    for (key, val) in raw {
        if !val.is_finite() {
            return Err(PlaygroundError::NotFinite(key.clone()));
        }
    }
    let mut normalized = BTreeMap::new();
    for knob in &spec.knobs {
        let val = raw.get(&knob.input).copied().unwrap_or(knob.at);
        if !val.is_finite() {
            return Err(PlaygroundError::NotFinite(knob.input.clone()));
        }
        if val < knob.from || val > knob.to {
            return Err(PlaygroundError::OutOfRange {
                name: knob.name.clone(),
                from: knob.from,
                to: knob.to,
                value: val,
            });
        }
        let _ = normalized.insert(knob.input.clone(), val);
    }
    Ok(normalized)
}

pub fn resolve_contained_path(root: &Path, rel: &str) -> Result<PathBuf, PlaygroundError> {
    if rel.is_empty() || rel.contains('\0') || rel.starts_with('/') || rel.starts_with('\\') {
        return Err(PlaygroundError::Forbidden(format!("unsafe path: {rel}")));
    }
    let rel_path = Path::new(rel);
    for comp in rel_path.components() {
        match comp {
            Component::Normal(_) | Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(PlaygroundError::Forbidden(format!(
                    "path escapes root: {rel}"
                )));
            }
        }
    }
    let canon_root = fs::canonicalize(root)?;
    let joined = canon_root.join(rel_path);
    if !joined.exists() {
        return Err(PlaygroundError::NotFound(rel.to_owned()));
    }
    let canon_target = fs::canonicalize(&joined)?;
    if !canon_target.starts_with(&canon_root) {
        return Err(PlaygroundError::Forbidden(format!(
            "resolved path escapes root: {rel}"
        )));
    }
    Ok(canon_target)
}

fn required_string(val: &JsonVal, key: &str) -> Result<String, PlaygroundError> {
    val.get_str(key)
        .filter(|s| !s.trim().is_empty())
        .map(str::to_owned)
        .ok_or_else(|| PlaygroundError::InvalidSpec(format!("missing string field `{key}`")))
}

fn optional_string(val: &JsonVal, key: &str) -> Result<Option<String>, PlaygroundError> {
    match val.get(key) {
        None | Some(JsonVal::Null) => Ok(None),
        Some(other) => other
            .as_str()
            .map(|s| Some(s.to_owned()))
            .ok_or_else(|| PlaygroundError::InvalidSpec(format!("field `{key}` must be string"))),
    }
}

fn parse_string_map(
    val: &JsonVal,
    key: &str,
) -> Result<BTreeMap<String, String>, PlaygroundError> {
    let mut out = BTreeMap::new();
    let Some(entry) = val.get(key) else {
        return Ok(out);
    };
    if matches!(entry, JsonVal::Null) {
        return Ok(out);
    }
    let Some(obj) = entry.as_obj() else {
        return Err(PlaygroundError::InvalidSpec(format!(
            "field `{key}` must be object"
        )));
    };
    for (k, v) in obj {
        let Some(s) = v.as_str() else {
            return Err(PlaygroundError::InvalidSpec(format!(
                "field `{key}.{k}` must be string"
            )));
        };
        let _ = out.insert(k.clone(), s.to_owned());
    }
    Ok(out)
}

fn parse_knobs(val: &JsonVal) -> Result<Vec<KnobDef>, PlaygroundError> {
    let Some(arr) = val.get_arr("knobs") else {
        return Ok(Vec::new());
    };
    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        let input = required_string(item, "input")?;
        let name = required_string(item, "name")?;
        let unit = item.get_str("unit").unwrap_or("").to_owned();
        let from = required_f64(item, "from")?;
        let to = required_f64(item, "to")?;
        let at = required_f64(item, "at")?;
        if from > to {
            return Err(PlaygroundError::InvalidSpec(format!(
                "knob `{input}` has from ({from}) > to ({to})"
            )));
        }
        if at < from || at > to {
            return Err(PlaygroundError::OutOfRange {
                name,
                from,
                to,
                value: at,
            });
        }
        let step = match item.get("step") {
            None | Some(JsonVal::Null) => None,
            Some(v) => {
                let s = v.as_f64().ok_or_else(|| {
                    PlaygroundError::InvalidSpec(format!("knob `{input}` step must be finite"))
                })?;
                if s <= 0.0 {
                    return Err(PlaygroundError::InvalidSpec(format!(
                        "knob `{input}` step must be positive"
                    )));
                }
                Some(s)
            }
        };
        let turns = item.get_bool("turns").unwrap_or(false);
        out.push(KnobDef {
            input,
            name,
            unit,
            from,
            to,
            at,
            step,
            turns,
        });
    }
    Ok(out)
}

fn parse_rules(val: &JsonVal) -> Result<Vec<MetricRule>, PlaygroundError> {
    let Some(arr) = val.get_arr("rules") else {
        return Ok(Vec::new());
    };
    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        out.push(MetricRule {
            input: required_string(item, "input")?,
            name: required_string(item, "name")?,
            at: required_f64(item, "at")?,
            power: required_f64(item, "power")?,
            most: required_f64(item, "most")?,
            unit: item.get_str("unit").unwrap_or("").to_owned(),
            hot: item.get_str("hot").unwrap_or("").to_owned(),
        });
    }
    Ok(out)
}

fn required_f64(val: &JsonVal, key: &str) -> Result<f64, PlaygroundError> {
    val.get_f64(key)
        .filter(|v| v.is_finite())
        .ok_or_else(|| PlaygroundError::InvalidSpec(format!("missing finite number `{key}`")))
}
