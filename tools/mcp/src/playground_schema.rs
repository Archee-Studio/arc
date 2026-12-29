use std::collections::BTreeMap;

use crate::error::RpcError;
use crate::json::JsonVal;

pub(crate) fn schema_playground_knob() -> JsonVal {
    let str_type = JsonVal::obj_from([("type", JsonVal::from("string"))]);
    let num_type = JsonVal::obj_from([("type", JsonVal::from("number"))]);
    let str_map = JsonVal::obj_from([
        ("additionalProperties", str_type.clone()),
        ("type", JsonVal::from("object")),
    ]);
    let knob_schema = JsonVal::obj_from([
        ("additionalProperties", JsonVal::Bool(false)),
        (
            "properties",
            JsonVal::obj_from([
                ("at", num_type.clone()),
                ("from", num_type.clone()),
                ("input", str_type.clone()),
                ("name", str_type.clone()),
                ("step", num_type.clone()),
                ("to", num_type.clone()),
                (
                    "turns",
                    JsonVal::obj_from([(
                        "type",
                        JsonVal::Arr(vec![
                            JsonVal::from("boolean"),
                            JsonVal::from("string"),
                            JsonVal::from("number"),
                        ]),
                    )]),
                ),
                ("unit", str_type.clone()),
            ]),
        ),
        (
            "required",
            JsonVal::Arr(vec![
                JsonVal::from("input"),
                JsonVal::from("name"),
                JsonVal::from("unit"),
                JsonVal::from("from"),
                JsonVal::from("to"),
                JsonVal::from("at"),
            ]),
        ),
        ("type", JsonVal::from("object")),
    ]);
    let rule_schema = JsonVal::obj_from([
        ("additionalProperties", JsonVal::Bool(false)),
        (
            "properties",
            JsonVal::obj_from([
                ("at", num_type.clone()),
                ("hot", str_type.clone()),
                ("input", str_type.clone()),
                ("most", num_type.clone()),
                ("name", str_type.clone()),
                ("power", num_type),
                ("unit", str_type.clone()),
            ]),
        ),
        (
            "required",
            JsonVal::Arr(vec![
                JsonVal::from("input"),
                JsonVal::from("name"),
                JsonVal::from("at"),
                JsonVal::from("power"),
                JsonVal::from("most"),
                JsonVal::from("unit"),
                JsonVal::from("hot"),
            ]),
        ),
        ("type", JsonVal::from("object")),
    ]);
    let props = JsonVal::obj_from([
        ("file", str_type.clone()),
        ("holds", str_type.clone()),
        ("hot", str_map.clone()),
        ("id", str_type.clone()),
        ("knob", knob_schema),
        ("knobs_path", str_type.clone()),
        ("made", str_map),
        ("name", str_type),
        ("rule", rule_schema),
    ]);
    JsonVal::obj_from([
        ("additionalProperties", JsonVal::Bool(false)),
        ("properties", props),
        (
            "required",
            JsonVal::Arr(vec![
                JsonVal::from("knobs_path"),
                JsonVal::from("id"),
                JsonVal::from("name"),
            ]),
        ),
        ("type", JsonVal::from("object")),
    ])
}

pub(crate) fn schema_playground_list() -> JsonVal {
    let props = JsonVal::obj_from([(
        "dir",
        JsonVal::obj_from([("type", JsonVal::from("string"))]),
    )]);
    JsonVal::obj_from([
        ("additionalProperties", JsonVal::Bool(false)),
        ("properties", props),
        ("type", JsonVal::from("object")),
    ])
}

pub(crate) fn reject_unknown(
    args: &BTreeMap<String, JsonVal>,
    allowed: &[&str],
    ctx: &str,
) -> Result<(), RpcError> {
    for key in args.keys() {
        if !allowed.contains(&key.as_str()) {
            return Err(RpcError::invalid_params(format!(
                "unexpected field '{key}' in {ctx}"
            )));
        }
    }
    Ok(())
}

pub(crate) fn req_nonempty_str<'a>(
    map: &'a BTreeMap<String, JsonVal>,
    field: &str,
    ctx: &str,
) -> Result<&'a str, RpcError> {
    let val = map
        .get(field)
        .and_then(JsonVal::as_str)
        .ok_or_else(|| RpcError::invalid_params(format!("missing string '{field}' in {ctx}")))?;
    if val.trim().is_empty() {
        return Err(RpcError::invalid_params(format!(
            "'{field}' in {ctx} must not be empty"
        )));
    }
    Ok(val)
}

pub(crate) fn opt_str<'a>(
    map: &'a BTreeMap<String, JsonVal>,
    field: &str,
    ctx: &str,
) -> Result<Option<&'a str>, RpcError> {
    match map.get(field) {
        None | Some(JsonVal::Null) => Ok(None),
        Some(JsonVal::Str(s)) => Ok(Some(s.as_str())),
        Some(_) => Err(RpcError::invalid_params(format!(
            "'{field}' in {ctx} must be a string"
        ))),
    }
}

fn req_str<'a>(
    map: &'a BTreeMap<String, JsonVal>,
    field: &str,
    ctx: &str,
) -> Result<&'a str, RpcError> {
    map.get(field)
        .and_then(JsonVal::as_str)
        .ok_or_else(|| RpcError::invalid_params(format!("missing string '{field}' in {ctx}")))
}

fn req_finite_num(
    map: &BTreeMap<String, JsonVal>,
    field: &str,
    ctx: &str,
) -> Result<(f64, JsonVal), RpcError> {
    let Some(val) = map.get(field) else {
        return Err(RpcError::invalid_params(format!(
            "missing number '{field}' in {ctx}"
        )));
    };
    let Some(num) = val.as_f64() else {
        return Err(RpcError::invalid_params(format!(
            "'{field}' in {ctx} must be a finite number"
        )));
    };
    Ok((num, val.clone()))
}

pub(crate) fn validate_machine_id(id: &str) -> Result<(), RpcError> {
    if id.is_empty()
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        return Err(RpcError::invalid_params(
            "'id' must be non-empty ASCII alphanumeric, '_' or '-'",
        ));
    }
    Ok(())
}

pub(crate) fn parse_string_map(
    args: &BTreeMap<String, JsonVal>,
    field: &str,
) -> Result<Option<BTreeMap<String, String>>, RpcError> {
    let Some(val) = args.get(field) else {
        return Ok(None);
    };
    if val.is_null() {
        return Ok(None);
    }
    let Some(obj) = val.as_obj() else {
        return Err(RpcError::invalid_params(format!(
            "'{field}' must be an object of strings"
        )));
    };
    let mut out = BTreeMap::new();
    for (k, v) in obj {
        let Some(s) = v.as_str() else {
            return Err(RpcError::invalid_params(format!(
                "'{field}.{k}' must be a string"
            )));
        };
        out.insert(k.clone(), s.to_owned());
    }
    Ok(Some(out))
}

pub(crate) fn parse_knob(val: &JsonVal) -> Result<(String, JsonVal), RpcError> {
    let Some(obj) = val.as_obj() else {
        return Err(RpcError::invalid_params("'knob' must be an object"));
    };
    reject_unknown(
        obj,
        &["input", "name", "unit", "from", "to", "at", "step", "turns"],
        "knob",
    )?;
    let input = req_nonempty_str(obj, "input", "knob")?;
    let name = req_nonempty_str(obj, "name", "knob")?;
    let unit = req_str(obj, "unit", "knob")?;
    let (from_f, from_v) = req_finite_num(obj, "from", "knob")?;
    let (to_f, to_v) = req_finite_num(obj, "to", "knob")?;
    let (at_f, at_v) = req_finite_num(obj, "at", "knob")?;
    if from_f >= to_f {
        return Err(RpcError::invalid_params(
            "knob range invalid: 'from' must be strictly less than 'to'",
        ));
    }
    if at_f < from_f || at_f > to_f {
        return Err(RpcError::invalid_params(
            "knob default 'at' must lie within [from, to]",
        ));
    }
    let mut out = BTreeMap::new();
    out.insert("at".to_owned(), at_v);
    out.insert("from".to_owned(), from_v);
    out.insert("input".to_owned(), JsonVal::from(input));
    out.insert("name".to_owned(), JsonVal::from(name));
    out.insert("to".to_owned(), to_v);
    out.insert("unit".to_owned(), JsonVal::from(unit));
    if let Some(step_val) = obj.get("step")
        && !step_val.is_null()
    {
        let Some(step_f) = step_val.as_f64() else {
            return Err(RpcError::invalid_params(
                "'step' in knob must be a finite number",
            ));
        };
        if step_f <= 0.0 {
            return Err(RpcError::invalid_params(
                "'step' in knob must be strictly positive",
            ));
        }
        out.insert("step".to_owned(), step_val.clone());
    }
    if let Some(turns_val) = obj.get("turns")
        && !turns_val.is_null()
    {
        match turns_val {
            JsonVal::Bool(_) | JsonVal::Str(_) | JsonVal::Int(_) => {
                out.insert("turns".to_owned(), turns_val.clone());
            }
            JsonVal::Float(f) if f.is_finite() => {
                out.insert("turns".to_owned(), JsonVal::Float(*f));
            }
            _ => {
                return Err(RpcError::invalid_params(
                    "'turns' in knob must be boolean, string, or finite number",
                ));
            }
        }
    }
    Ok((input.to_owned(), JsonVal::Obj(out)))
}

pub(crate) fn parse_rule(val: &JsonVal) -> Result<(String, JsonVal), RpcError> {
    let Some(obj) = val.as_obj() else {
        return Err(RpcError::invalid_params("'rule' must be an object"));
    };
    reject_unknown(
        obj,
        &["input", "name", "at", "power", "most", "unit", "hot"],
        "rule",
    )?;
    let input = req_nonempty_str(obj, "input", "rule")?;
    let name = req_nonempty_str(obj, "name", "rule")?;
    let (_at_f, at_v) = req_finite_num(obj, "at", "rule")?;
    let (_power_f, power_v) = req_finite_num(obj, "power", "rule")?;
    let (most_f, most_v) = req_finite_num(obj, "most", "rule")?;
    if most_f <= 0.0 {
        return Err(RpcError::invalid_params(
            "'most' in rule must be strictly positive",
        ));
    }
    let unit = req_str(obj, "unit", "rule")?;
    let hot = req_str(obj, "hot", "rule")?;
    let out = JsonVal::obj_from([
        ("at", at_v),
        ("hot", JsonVal::from(hot)),
        ("input", JsonVal::from(input)),
        ("most", most_v),
        ("name", JsonVal::from(name)),
        ("power", power_v),
        ("unit", JsonVal::from(unit)),
    ]);
    Ok((name.to_owned(), out))
}
