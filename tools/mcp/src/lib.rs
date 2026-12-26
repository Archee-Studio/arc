use std::io::{self, BufRead, Write};

use serde_json::{Value, json};

const PROTOCOL_VERSION: &str = "2024-11-05";
const UNREAD: i64 = -32700;
const NOT_A_REQUEST: i64 = -32600;
const UNKNOWN: i64 = -32601;
const ARGUMENTS: i64 = -32602;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fault {
    code: i64,
    message: String,
}

impl Fault {
    #[must_use]
    pub fn unknown(tool: &str) -> Self {
        Self {
            code: UNKNOWN,
            message: format!("unknown tool `{tool}`"),
        }
    }

    #[must_use]
    pub const fn arguments(message: String) -> Self {
        Self {
            code: ARGUMENTS,
            message,
        }
    }
}

#[derive(Debug)]
pub struct Server {
    pub name: &'static str,
    pub version: &'static str,
    pub tools: Value,
    pub call: fn(&str, &Value) -> Result<Value, Fault>,
}

fn answered(id: &Value, result: &Value) -> String {
    json!({ "jsonrpc": "2.0", "id": id, "result": result }).to_string()
}

fn refused(id: &Value, code: i64, message: &str) -> String {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } }).to_string()
}

impl Server {
    #[must_use]
    pub fn answer(&self, line: &str) -> Option<String> {
        let line = line.trim();
        if line.is_empty() {
            return None;
        }
        let message: Value = match serde_json::from_str(line) {
            Ok(message) => message,
            Err(err) => {
                return Some(refused(
                    &Value::Null,
                    UNREAD,
                    &format!("parse error: {err}"),
                ));
            }
        };
        let id = message.get("id");
        let Some(method) = message.get("method").and_then(Value::as_str) else {
            return id.map(|id| refused(id, NOT_A_REQUEST, "missing `method`"));
        };
        let id = id?;
        Some(match method {
            "initialize" => answered(
                id,
                &json!({
                    "protocolVersion": PROTOCOL_VERSION,
                    "capabilities": { "tools": {} },
                    "serverInfo": { "name": self.name, "version": self.version },
                }),
            ),
            "ping" => answered(id, &json!({})),
            "tools/list" => answered(id, &self.tools),
            "tools/call" => {
                let params = message.get("params").unwrap_or(&Value::Null);
                let Some(name) = params.get("name").and_then(Value::as_str) else {
                    return Some(refused(id, ARGUMENTS, "missing tool `name`"));
                };
                match (self.call)(name, params.get("arguments").unwrap_or(&Value::Null)) {
                    Ok(result) => answered(id, &result),
                    Err(fault) => refused(id, fault.code, &fault.message),
                }
            }
            _ => refused(id, UNKNOWN, &format!("method not found: {method}")),
        })
    }

    pub fn serve(&self, mut input: impl BufRead, mut output: impl Write) -> io::Result<()> {
        let mut line = String::new();
        while input.read_line(&mut line)? > 0 {
            if let Some(answer) = self.answer(&line) {
                writeln!(output, "{answer}")?;
                output.flush()?;
            }
            line.clear();
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "lib.test.rs"]
mod tests;
