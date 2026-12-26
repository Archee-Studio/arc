mod scan_tools;
mod tools;

use arc_mcp::{Fault, Server};
use arc_syntax::DEFAULT_MAX_WIDTH;
use serde_json::{Value, json};

use crate::Outcome;
use crate::cli::{check_agent, explain, fmt, scan};
use crate::show::read::{self, Prose, Tell};
use crate::show::sig;
use crate::verify::{Detail, Keep, Policy, Show, verify_with};
use tools::tools_list;

#[derive(Clone, Copy)]
enum ToolOutcome {
    Ok,
    Err,
}

fn tool_result(text: String, outcome: ToolOutcome) -> Value {
    json!({
        "content": [{ "type": "text", "text": text }],
        "isError": matches!(outcome, ToolOutcome::Err),
    })
}

fn from_outcome(res: Outcome) -> Value {
    match res {
        Ok((text, ok)) => tool_result(
            text,
            if ok {
                ToolOutcome::Ok
            } else {
                ToolOutcome::Err
            },
        ),
        Err(err) => tool_result(err, ToolOutcome::Err),
    }
}

fn str_array(args: &Value, key: &str) -> Vec<String> {
    args.get(key)
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

fn call_arc_check(args: &Value) -> Result<Value, String> {
    let Some(file) = args.get("file").and_then(Value::as_str) else {
        return Err("missing required parameter `file`".to_owned());
    };
    let rules = str_array(args, "rules");
    let res = check_agent::run_request(&check_agent::Request {
        file,
        part: args.get("part").and_then(Value::as_str),
        params: args.get("params").and_then(Value::as_str),
        rules: &rules,
        json: args.get("json").and_then(Value::as_bool).unwrap_or(false),
        policy: Policy::default(),
    });
    Ok(from_outcome(res))
}

fn call_arc_verify(args: &Value) -> Result<Value, String> {
    let Some(file) = args.get("file").and_then(Value::as_str) else {
        return Err("missing required parameter `file`".to_owned());
    };
    let rules = str_array(args, "rules");
    let policy = Policy {
        brief: args.get("brief").and_then(Value::as_bool).unwrap_or(false),
        headroom: args
            .get("headroom")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        ..Policy::default()
    };
    let show = Show {
        policy,
        json: args.get("json").and_then(Value::as_bool).unwrap_or(false),
        only: &[],
        detail: Detail::Slim,
    };
    let res = verify_with(
        file,
        &rules,
        args.get("part").and_then(Value::as_str),
        show,
        args.get("params").and_then(Value::as_str),
        Keep::Drop,
    );
    match res {
        Ok(verified) => Ok(tool_result(
            verified.text,
            if verified.pass {
                ToolOutcome::Ok
            } else {
                ToolOutcome::Err
            },
        )),
        Err(broken) => Ok(tool_result(broken.shown(), ToolOutcome::Err)),
    }
}

fn call_arc_fmt(args: &Value) -> Result<Value, String> {
    let Some(file) = args.get("file").and_then(Value::as_str) else {
        return Err("missing required parameter `file`".to_owned());
    };
    let raw = match std::fs::read_to_string(file) {
        Ok(raw) => raw,
        Err(err) => {
            return Ok(tool_result(
                format!("read {file}: {err}\n"),
                ToolOutcome::Err,
            ));
        }
    };
    let apply_fix = args.get("fix").and_then(Value::as_bool).unwrap_or(false);
    let check_only = args
        .get("check")
        .and_then(Value::as_bool)
        .unwrap_or(!apply_fix);
    let mode = if apply_fix {
        fmt::FixMode::Apply
    } else {
        fmt::FixMode::Off
    };
    let width = args
        .get("width")
        .and_then(Value::as_u64)
        .and_then(|v| usize::try_from(v).ok())
        .unwrap_or(DEFAULT_MAX_WIDTH);
    match fmt::format_with_options(file, &raw, width, mode) {
        Ok(formatted) if check_only => {
            let clean = formatted == raw;
            let text = if clean {
                "clean\n".to_owned()
            } else {
                format!("{file}\n")
            };
            let outcome = if clean {
                ToolOutcome::Ok
            } else {
                ToolOutcome::Err
            };
            Ok(tool_result(text, outcome))
        }
        Ok(formatted) => {
            if let Err(err) = arc_syntax::keep(std::path::Path::new(file), formatted.as_bytes()) {
                return Ok(tool_result(
                    format!("write {file}: {err}\n"),
                    ToolOutcome::Err,
                ));
            }
            Ok(tool_result(format!("formatted {file}\n"), ToolOutcome::Ok))
        }
        Err(err) => Ok(tool_result(err, ToolOutcome::Err)),
    }
}

fn call_arc_read(args: &Value) -> Result<Value, String> {
    let Some(file) = args.get("file").and_then(Value::as_str) else {
        return Err("missing required parameter `file`".to_owned());
    };
    let paths = str_array(args, "paths");
    let tell = if args.get("why").and_then(Value::as_bool).unwrap_or(false) {
        Tell::Why
    } else {
        Tell::Value
    };
    let params = args.get("params").and_then(Value::as_str);
    Ok(from_outcome(read::read(
        file,
        &paths,
        tell,
        params,
        Prose::Hide,
    )))
}

fn call_arc_sig(args: &Value) -> Result<Value, String> {
    let Some(path) = args.get("path").and_then(Value::as_str) else {
        return Err("missing required parameter `path`".to_owned());
    };
    let filter = args.get("filter").and_then(Value::as_str);
    let as_json = args.get("json").and_then(Value::as_bool).unwrap_or(false);
    let res = if as_json {
        sig::json(path, filter)
    } else {
        sig::text(path, filter)
    };
    Ok(from_outcome(res))
}

fn call_arc_explain(args: &Value) -> Result<Value, String> {
    let code = args.get("code").and_then(Value::as_str).map(str::to_owned);
    let list = args.get("list").and_then(Value::as_bool).unwrap_or(false);
    let as_json = args.get("json").and_then(Value::as_bool).unwrap_or(false);
    Ok(from_outcome(explain::run(explain::Args {
        code,
        list,
        json: as_json,
    })))
}

fn call(name: &str, args: &Value) -> Result<Value, Fault> {
    let result = match name {
        "arc_check" => call_arc_check(args),
        "arc_verify" => call_arc_verify(args),
        "arc_fmt" => call_arc_fmt(args),
        "arc_read" => call_arc_read(args),
        "arc_sig" => call_arc_sig(args),
        "arc_explain" => call_arc_explain(args),
        "arc_scan_lift" => scan::mcp_lift(args).map(from_outcome),
        "arc_scan_probe" => scan::mcp_probe(args).map(from_outcome),
        "arc_scan_intent" => scan::mcp_intent(args).map(from_outcome),
        "arc_scan_fai" => scan::mcp_fai(args).map(from_outcome),
        _ => match scan_tools::dispatch(name, args) {
            Some(res) => res.map(from_outcome),
            None => return Err(Fault::unknown(name)),
        },
    };
    result.map_err(Fault::arguments)
}

fn server() -> Server {
    Server {
        name: "arc",
        version: arc_syntax::VERSION,
        tools: tools_list(),
        call,
    }
}

#[cfg(test)]
fn handle_message(line: &str) -> Option<String> {
    server().answer(line)
}

pub(super) fn serve() -> Outcome {
    let (stdin, stdout) = (std::io::stdin(), std::io::stdout());
    server()
        .serve(stdin.lock(), stdout.lock())
        .map_err(|err| format!("{err}\n"))?;
    Ok((String::new(), true))
}

#[cfg(test)]
#[path = "mcp.test.rs"]
mod tests;
