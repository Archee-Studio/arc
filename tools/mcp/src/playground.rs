use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use crate::error::{McpError, RpcError};
use crate::json::JsonVal;
use crate::json_encode::encode_pretty;
use crate::json_parse::parse_json;
use crate::playground_fs::{WorkspaceFs, normalize_rel_path};
use crate::playground_schema::{
    opt_str, parse_knob, parse_rule, parse_string_map, reject_unknown, req_nonempty_str,
    schema_playground_knob, schema_playground_list, validate_machine_id,
};
use crate::protocol::{McpServer, ToolDef, ToolOutput};

pub(crate) fn register_playground_tools(server: &mut McpServer) -> Result<(), McpError> {
    server.register_workspace_tool(
        ToolDef {
            name: "arc_playground_knob".to_owned(),
            description: "Create or upsert a live slider knob and/or power-law rule in a workspace .knobs.json file"
                .to_owned(),
            input_schema: schema_playground_knob(),
        },
        tool_arc_playground_knob,
    )?;
    server.register_workspace_tool(
        ToolDef {
            name: "arc_playground_list".to_owned(),
            description: "List workspace .knobs.json and knobs directory files with ids, names, and slider inputs"
                .to_owned(),
            input_schema: schema_playground_list(),
        },
        tool_arc_playground_list,
    )?;
    Ok(())
}

fn merge_str_map(
    doc: &mut BTreeMap<String, JsonVal>,
    field: &str,
    incoming: BTreeMap<String, String>,
) {
    let mut merged = match doc.get(field).and_then(JsonVal::as_obj) {
        Some(existing) => existing.clone(),
        None => BTreeMap::new(),
    };
    for (k, v) in incoming {
        merged.insert(k, JsonVal::Str(v));
    }
    doc.insert(field.to_owned(), JsonVal::Obj(merged));
}

fn upsert_by_key(
    doc: &mut BTreeMap<String, JsonVal>,
    array_field: &str,
    match_key: &str,
    match_val: &str,
    entry: JsonVal,
) -> Result<usize, RpcError> {
    let mut list = match doc.get(array_field) {
        None | Some(JsonVal::Null) => Vec::new(),
        Some(JsonVal::Arr(items)) => items.clone(),
        Some(_) => {
            return Err(RpcError::internal_error(format!(
                "existing '{array_field}' field in knobs file is not an array"
            )));
        }
    };
    let mut replaced = false;
    for item in &mut list {
        if item.get_str(match_key) == Some(match_val) {
            *item = entry.clone();
            replaced = true;
            break;
        }
    }
    if !replaced {
        list.push(entry);
    }
    let len = list.len();
    doc.insert(array_field.to_owned(), JsonVal::Arr(list));
    Ok(len)
}

fn array_len_field(doc: &BTreeMap<String, JsonVal>, field: &str) -> usize {
    doc.get(field)
        .and_then(JsonVal::as_arr)
        .map_or(0, <[JsonVal]>::len)
}

fn tool_arc_playground_knob(
    root: &Path,
    args: &BTreeMap<String, JsonVal>,
) -> Result<ToolOutput, RpcError> {
    reject_unknown(
        args,
        &[
            "knobs_path",
            "id",
            "name",
            "file",
            "holds",
            "hot",
            "made",
            "knob",
            "rule",
        ],
        "arc_playground_knob",
    )?;
    let raw_knobs_path = req_nonempty_str(args, "knobs_path", "arc_playground_knob")?;
    let id = req_nonempty_str(args, "id", "arc_playground_knob")?;
    validate_machine_id(id)?;
    let name = req_nonempty_str(args, "name", "arc_playground_knob")?;
    let file_opt = match opt_str(args, "file", "arc_playground_knob")? {
        Some(raw_file) => Some(normalize_rel_path(raw_file, "file", false)?),
        None => None,
    };
    let holds_opt = opt_str(args, "holds", "arc_playground_knob")?;
    let hot_opt = parse_string_map(args, "hot")?;
    let made_opt = parse_string_map(args, "made")?;
    let knob_opt = match args.get("knob") {
        None | Some(JsonVal::Null) => None,
        Some(v) => Some(parse_knob(v)?),
    };
    let rule_opt = match args.get("rule") {
        None | Some(JsonVal::Null) => None,
        Some(v) => Some(parse_rule(v)?),
    };
    if knob_opt.is_none() && rule_opt.is_none() {
        return Err(RpcError::invalid_params(
            "expected 'knob' and/or 'rule' argument",
        ));
    }

    let fs_handle = WorkspaceFs::open(root)?;
    let (target_path, norm_path) = fs_handle.resolve_file(raw_knobs_path, "knobs_path")?;
    if !norm_path.ends_with(".json") {
        return Err(RpcError::invalid_params(
            "'knobs_path' must end with '.json'",
        ));
    }

    let mut doc = match fs_handle.read_optional(&target_path)? {
        Some(existing_text) => {
            let parsed = parse_json(&existing_text).map_err(|err| {
                RpcError::internal_error(format!("invalid existing knobs JSON: {err}"))
            })?;
            match parsed {
                JsonVal::Obj(map) => map,
                _ => {
                    return Err(RpcError::internal_error(
                        "existing knobs JSON root must be an object",
                    ));
                }
            }
        }
        None => BTreeMap::new(),
    };

    doc.insert("id".to_owned(), JsonVal::from(id));
    doc.insert("name".to_owned(), JsonVal::from(name));
    if let Some(file_rel) = file_opt {
        doc.insert("file".to_owned(), JsonVal::Str(file_rel));
    }
    if let Some(holds) = holds_opt {
        doc.insert("holds".to_owned(), JsonVal::from(holds));
    }
    if let Some(hot) = hot_opt {
        merge_str_map(&mut doc, "hot", hot);
    }
    if let Some(made) = made_opt {
        merge_str_map(&mut doc, "made", made);
    }

    let knob_count = match knob_opt {
        Some((input_key, knob_val)) => {
            upsert_by_key(&mut doc, "knobs", "input", &input_key, knob_val)?
        }
        None => array_len_field(&doc, "knobs"),
    };
    let rule_count = match rule_opt {
        Some((rule_key, rule_val)) => {
            upsert_by_key(&mut doc, "rules", "name", &rule_key, rule_val)?
        }
        None => array_len_field(&doc, "rules"),
    };

    if !doc.contains_key("knobs") {
        doc.insert("knobs".to_owned(), JsonVal::Arr(Vec::new()));
    }
    if !doc.contains_key("rules") {
        doc.insert("rules".to_owned(), JsonVal::Arr(Vec::new()));
    }

    let encoded = encode_pretty(&JsonVal::Obj(doc))
        .map_err(|err| RpcError::internal_error(format!("failed to encode knobs JSON: {err}")))?;
    fs_handle.write_atomic(&target_path, &encoded)?;

    let body = JsonVal::obj_from([
        ("id", JsonVal::from(id)),
        (
            "knob_count",
            JsonVal::Int(i64::try_from(knob_count).unwrap_or(i64::MAX)),
        ),
        ("ok", JsonVal::Bool(true)),
        ("path", JsonVal::Str(norm_path)),
        (
            "rule_count",
            JsonVal::Int(i64::try_from(rule_count).unwrap_or(i64::MAX)),
        ),
    ]);
    ToolOutput::ok(body)
}

fn tool_arc_playground_list(
    root: &Path,
    args: &BTreeMap<String, JsonVal>,
) -> Result<ToolOutput, RpcError> {
    reject_unknown(args, &["dir"], "arc_playground_list")?;
    let raw_dir = opt_str(args, "dir", "arc_playground_list")?.unwrap_or(".");
    let fs_handle = WorkspaceFs::open(root)?;
    let (scan_root, norm_dir) = fs_handle.resolve_dir(raw_dir, "dir")?;
    let discovered = fs_handle.discover_knobs(&scan_root)?;

    let mut entries = Vec::new();
    for (rel_path, full_path) in discovered {
        let Ok(text) = fs::read_to_string(&full_path) else {
            continue;
        };
        let Ok(JsonVal::Obj(doc)) = parse_json(&text) else {
            continue;
        };
        let id = doc
            .get("id")
            .and_then(JsonVal::as_str)
            .map_or(JsonVal::Null, JsonVal::from);
        let name = doc
            .get("name")
            .and_then(JsonVal::as_str)
            .map_or(JsonVal::Null, JsonVal::from);
        let file = doc
            .get("file")
            .and_then(JsonVal::as_str)
            .map_or(JsonVal::Null, JsonVal::from);
        let inputs: Vec<JsonVal> = doc
            .get("knobs")
            .and_then(JsonVal::as_arr)
            .unwrap_or(&[])
            .iter()
            .filter_map(|k| k.get_str("input").map(JsonVal::from))
            .collect();
        let knob_count = i64::try_from(inputs.len()).unwrap_or(i64::MAX);
        let rule_count = i64::try_from(array_len_field(&doc, "rules")).unwrap_or(i64::MAX);
        entries.push(JsonVal::obj_from([
            ("file", file),
            ("id", id),
            ("inputs", JsonVal::Arr(inputs)),
            ("knob_count", JsonVal::Int(knob_count)),
            ("name", name),
            ("path", JsonVal::Str(rel_path)),
            ("rule_count", JsonVal::Int(rule_count)),
        ]));
    }
    let count = i64::try_from(entries.len()).unwrap_or(i64::MAX);
    let body = JsonVal::obj_from([
        ("count", JsonVal::Int(count)),
        ("dir", JsonVal::Str(norm_dir)),
        ("files", JsonVal::Arr(entries)),
        ("ok", JsonVal::Bool(true)),
    ]);
    ToolOutput::ok(body)
}
