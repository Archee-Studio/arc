use std::fmt::Write as FmtWrite;

use crate::error::JsonError;
use crate::json::JsonVal;

pub fn encode_canonical(value: &JsonVal) -> Result<String, JsonError> {
    let mut out = String::new();
    write_value(&mut out, value)?;
    Ok(out)
}

pub fn encode_pretty(value: &JsonVal) -> Result<String, JsonError> {
    let mut out = String::new();
    write_pretty(&mut out, value, 0)?;
    out.push('\n');
    Ok(out)
}

fn push_indent(out: &mut String, depth: usize) {
    for _ in 0..depth {
        out.push_str("  ");
    }
}

fn write_pretty(out: &mut String, value: &JsonVal, depth: usize) -> Result<(), JsonError> {
    match value {
        JsonVal::Null | JsonVal::Bool(_) | JsonVal::Int(_) | JsonVal::Float(_) | JsonVal::Str(_) => {
            write_value(out, value)?;
        }
        JsonVal::Arr(items) => {
            if items.is_empty() {
                out.push_str("[]");
                return Ok(());
            }
            out.push_str("[\n");
            let child_depth = depth.saturating_add(1);
            for (idx, item) in items.iter().enumerate() {
                if idx > 0 {
                    out.push_str(",\n");
                }
                push_indent(out, child_depth);
                write_pretty(out, item, child_depth)?;
            }
            out.push('\n');
            push_indent(out, depth);
            out.push(']');
        }
        JsonVal::Obj(map) => {
            if map.is_empty() {
                out.push_str("{}");
                return Ok(());
            }
            out.push_str("{\n");
            let child_depth = depth.saturating_add(1);
            for (idx, (key, val)) in map.iter().enumerate() {
                if idx > 0 {
                    out.push_str(",\n");
                }
                push_indent(out, child_depth);
                write_escaped(out, key)?;
                out.push_str(": ");
                write_pretty(out, val, child_depth)?;
            }
            out.push('\n');
            push_indent(out, depth);
            out.push('}');
        }
    }
    Ok(())
}

fn write_value(out: &mut String, value: &JsonVal) -> Result<(), JsonError> {
    match value {
        JsonVal::Null => out.push_str("null"),
        JsonVal::Bool(true) => out.push_str("true"),
        JsonVal::Bool(false) => out.push_str("false"),
        JsonVal::Int(n) => {
            write!(out, "{n}").map_err(|_err| JsonError::FormatFailed)?;
        }
        JsonVal::Float(f) => {
            if !f.is_finite() {
                return Err(JsonError::NonFiniteNumber);
            }
            let canonical = if *f == 0.0 { 0.0 } else { *f };
            write!(out, "{canonical}").map_err(|_err| JsonError::FormatFailed)?;
        }
        JsonVal::Str(s) => write_escaped(out, s)?,
        JsonVal::Arr(items) => {
            out.push('[');
            for (idx, item) in items.iter().enumerate() {
                if idx > 0 {
                    out.push(',');
                }
                write_value(out, item)?;
            }
            out.push(']');
        }
        JsonVal::Obj(map) => {
            out.push('{');
            for (idx, (key, val)) in map.iter().enumerate() {
                if idx > 0 {
                    out.push(',');
                }
                write_escaped(out, key)?;
                out.push(':');
                write_value(out, val)?;
            }
            out.push('}');
        }
    }
    Ok(())
}

pub(crate) fn write_escaped(out: &mut String, text: &str) -> Result<(), JsonError> {
    out.push('"');
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{0008}' => out.push_str("\\b"),
            '\u{000C}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c < '\u{0020}' => {
                let code = u32::from(c);
                write!(out, "\\u{code:04x}").map_err(|_err| JsonError::FormatFailed)?;
            }
            c => out.push(c),
        }
    }
    out.push('"');
    Ok(())
}
