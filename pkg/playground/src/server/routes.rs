use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::net::TcpStream;
use std::sync::atomic::Ordering;
use std::time::Duration;

use crate::server::assets::lookup_asset;
use crate::error::PlaygroundError;
use crate::server::http::{HttpRequest, write_json_error, write_response, write_sse_headers};
use crate::json::{JsonVal, encode_json};
use crate::json::parse::parse_json;
use crate::knobs::{MachineKnobSpec, resolve_contained_path};
use crate::knobs::discover::{SpecLoadOutcome, discover_specs, encode_outcomes_json};
use crate::server::queue::Lane;
use crate::server::{SharedState, WATCH_INTERVAL_MS};

pub(crate) fn handle_knobs(stream: &mut TcpStream, state: &SharedState) -> std::io::Result<()> {
    let outcomes = discover_specs(
        &state.opts.root_dir,
        state.opts.knobs_dir.as_deref(),
        state.opts.target_file.as_deref(),
    );
    match encode_outcomes_json(&outcomes) {
        Ok(json) => write_response(
            stream,
            200,
            "OK",
            "application/json; charset=utf-8",
            "no-store",
            json.as_bytes(),
        ),
        Err(err) => write_json_error(stream, 500, "Internal Server Error", &err.to_string()),
    }
}

pub(crate) fn handle_model(stream: &mut TcpStream, state: &SharedState) -> std::io::Result<()> {
    let Some(ref target) = state.opts.target_file else {
        return write_json_error(stream, 404, "Not Found", "no target model configured");
    };
    let model_name = target
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("model.glb");
    let ext = target.extension().and_then(|e| e.to_str()).unwrap_or("");
    if ext == "glb" {
        let rel = target
            .strip_prefix(&state.opts.root_dir)
            .unwrap_or(target)
            .to_string_lossy()
            .replace('\\', "/");
        return match resolve_contained_path(&state.opts.root_dir, &rel)
            .and_then(|p| Ok(fs::read(p)?))
        {
            Ok(bytes) => write_glb_with_name(stream, model_name, &bytes),
            Err(err) => {
                let status = status_for_error(&err);
                write_json_error(stream, status.0, status.1, &err.to_string())
            }
        };
    }
    let specs = load_valid_specs(state);
    let Some(spec) = specs
        .into_iter()
        .find(|s| s.file.is_some() || s.glb.is_some())
    else {
        return write_json_error(stream, 404, "Not Found", "no model available");
    };
    let _seat = state.queue.acquire(Lane::Fast);
    match state.engine.build_glb(&spec, &BTreeMap::new()) {
        Ok(bytes) => write_glb_with_name(stream, model_name, &bytes),
        Err(err) => {
            let status = status_for_error(&err);
            write_json_error(stream, status.0, status.1, &err.to_string())
        }
    }
}

pub(crate) fn handle_live(stream: &mut TcpStream, state: &SharedState) -> std::io::Result<()> {
    write_sse_headers(stream)?;
    let mut last_epoch = *state
        .live_epoch
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    loop {
        if state.shutdown.load(Ordering::Acquire) {
            break;
        }
        let guard = state
            .live_epoch
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let (guard, _) = state
            .live_wake
            .wait_timeout(guard, Duration::from_millis(WATCH_INTERVAL_MS))
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let current = *guard;
        drop(guard);
        if state.shutdown.load(Ordering::Acquire) {
            break;
        }
        if current != last_epoch {
            last_epoch = current;
            stream.write_all(b"data: changed\n\n")?;
            stream.flush()?;
        }
    }
    Ok(())
}

pub(crate) fn handle_post_check(
    stream: &mut TcpStream,
    req: &HttpRequest,
    state: &SharedState,
    full: bool,
) -> std::io::Result<()> {
    let (id, values) = match parse_action_body(&req.body) {
        Ok(parsed) => parsed,
        Err(err) => return write_json_error(stream, 400, "Bad Request", &err.to_string()),
    };
    let Some(spec) = find_spec_by_id(state, &id) else {
        return write_json_error(stream, 400, "Bad Request", "no such machine");
    };
    let _epoch = state.engine.bump_sweep_epoch();
    let _seat = state.queue.acquire(Lane::Fast);
    match state
        .engine
        .check(&spec, &values, full)
        .and_then(|rep| rep.to_json_string())
    {
        Ok(json) => write_response(
            stream,
            200,
            "OK",
            "application/json; charset=utf-8",
            "no-store",
            json.as_bytes(),
        ),
        Err(err) => {
            let status = status_for_error(&err);
            write_json_error(stream, status.0, status.1, &err.to_string())
        }
    }
}

pub(crate) fn handle_post_edges(
    stream: &mut TcpStream,
    req: &HttpRequest,
    state: &SharedState,
) -> std::io::Result<()> {
    let (id, values) = match parse_action_body(&req.body) {
        Ok(parsed) => parsed,
        Err(err) => return write_json_error(stream, 400, "Bad Request", &err.to_string()),
    };
    let Some(spec) = find_spec_by_id(state, &id) else {
        return write_json_error(stream, 400, "Bad Request", "no such machine");
    };
    let epoch = state.engine.bump_sweep_epoch();
    match state
        .engine
        .sweep_edges_with_queue(&spec, &values, epoch, &state.queue)
        .and_then(|edges| encode_edges_json(&edges))
    {
        Ok(json) => write_response(
            stream,
            200,
            "OK",
            "application/json; charset=utf-8",
            "no-store",
            json.as_bytes(),
        ),
        Err(err) => {
            let status = status_for_error(&err);
            write_json_error(stream, status.0, status.1, &err.to_string())
        }
    }
}

pub(crate) fn handle_post_glb(
    stream: &mut TcpStream,
    req: &HttpRequest,
    state: &SharedState,
) -> std::io::Result<()> {
    let (id, values) = match parse_action_body(&req.body) {
        Ok(parsed) => parsed,
        Err(err) => return write_json_error(stream, 400, "Bad Request", &err.to_string()),
    };
    let Some(spec) = find_spec_by_id(state, &id) else {
        return write_json_error(stream, 400, "Bad Request", "no such machine");
    };
    let _epoch = state.engine.bump_sweep_epoch();
    let _seat = state.queue.acquire(Lane::Fast);
    match state.engine.build_glb(&spec, &values) {
        Ok(bytes) => write_response(
            stream,
            200,
            "OK",
            "model/gltf-binary",
            "no-store",
            &bytes,
        ),
        Err(err) => {
            let status = status_for_error(&err);
            write_json_error(stream, status.0, status.1, &err.to_string())
        }
    }
}

pub(crate) fn handle_static(stream: &mut TcpStream, path: &str) -> std::io::Result<()> {
    if let Some(asset) = lookup_asset(path) {
        write_response(
            stream,
            200,
            "OK",
            asset.content_type,
            "no-cache",
            asset.bytes,
        )
    } else {
        write_json_error(stream, 404, "Not Found", "not found")
    }
}

fn write_glb_with_name(stream: &mut TcpStream, name: &str, bytes: &[u8]) -> std::io::Result<()> {
    let safe_name: String = name
        .chars()
        .filter(|c| c.is_ascii_graphic() && *c != '"' && *c != '\\')
        .collect();
    let header = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: model/gltf-binary\r\nCache-Control: no-store\r\nX-Model-Name: {safe_name}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        bytes.len()
    );
    stream.write_all(header.as_bytes())?;
    stream.write_all(bytes)?;
    stream.flush()
}

fn parse_action_body(body: &[u8]) -> Result<(String, BTreeMap<String, f64>), PlaygroundError> {
    let text = std::str::from_utf8(body)
        .map_err(|err| PlaygroundError::InvalidSpec(err.to_string()))?;
    let val = parse_json(text)?;
    let id = val
        .get_str("id")
        .filter(|s| !s.is_empty())
        .ok_or_else(|| PlaygroundError::InvalidSpec("missing `id`".to_owned()))?
        .to_owned();
    let mut values = BTreeMap::new();
    if let Some(obj) = val.get_obj("values") {
        for (k, v) in obj {
            let Some(num) = v.as_f64() else {
                return Err(PlaygroundError::NotFinite(format!(
                    "parameter `{k}` must be finite number"
                )));
            };
            let _ = values.insert(k.clone(), num);
        }
    }
    Ok((id, values))
}

fn encode_edges_json(edges: &BTreeMap<String, Vec<bool>>) -> Result<String, PlaygroundError> {
    let obj = edges
        .iter()
        .map(|(k, row)| {
            let arr = row.iter().copied().map(JsonVal::Bool).collect();
            (k.clone(), JsonVal::Arr(arr))
        })
        .collect();
    encode_json(&JsonVal::Obj(obj))
}

fn load_valid_specs(state: &SharedState) -> Vec<MachineKnobSpec> {
    discover_specs(
        &state.opts.root_dir,
        state.opts.knobs_dir.as_deref(),
        state.opts.target_file.as_deref(),
    )
    .into_iter()
    .filter_map(|o| match o {
        SpecLoadOutcome::Loaded(s) => Some(s),
        SpecLoadOutcome::Broken { .. } => None,
    })
    .collect()
}

fn find_spec_by_id(state: &SharedState, id: &str) -> Option<MachineKnobSpec> {
    load_valid_specs(state).into_iter().find(|s| s.id == id)
}

fn status_for_error(err: &PlaygroundError) -> (u16, &'static str) {
    match err {
        PlaygroundError::Forbidden(_) => (403, "Forbidden"),
        PlaygroundError::NotFound(_) => (404, "Not Found"),
        PlaygroundError::OutOfRange { .. }
        | PlaygroundError::InvalidSpec(_)
        | PlaygroundError::NotFinite(_)
        | PlaygroundError::Compile(_)
        | PlaygroundError::Eval(_)
        | PlaygroundError::Glb(_)
        | PlaygroundError::Io(_) => (400, "Bad Request"),
    }
}
