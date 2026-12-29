use crate::types::{CheckOutput, EmitOutput, MapOutput, NormRefOutput};

#[must_use]
pub fn json_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0c}' => out.push_str("\\f"),
            c if c.is_control() => {
                let code = u32::from(c);
                out.push_str(&format!("\\u{code:04x}"));
            }
            c => out.push(c),
        }
    }
    out
}

fn push_json_str(out: &mut String, value: &str) {
    out.push('"');
    out.push_str(&json_escape(value));
    out.push('"');
}

fn push_json_opt_str(out: &mut String, value: Option<&str>) {
    match value {
        Some(v) => push_json_str(out, v),
        None => out.push_str("null"),
    }
}

fn push_json_str_array(out: &mut String, items: &[String]) {
    out.push('[');
    for (idx, item) in items.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        push_json_str(out, item);
    }
    out.push(']');
}

#[must_use]
pub fn encode_check_json(out: &CheckOutput) -> String {
    let mut buf = String::with_capacity(256);
    buf.push_str("{\"seal_id\":");
    push_json_str(&mut buf, &out.seal_id);
    buf.push_str(",\"body_id\":");
    push_json_str(&mut buf, &out.body_id);
    buf.push_str(&format!(
        ",\"parts\":{},\"ports\":{},\"air_bytes\":{},\"lint_warnings\":{}}}",
        out.parts, out.ports, out.air_bytes, out.lint_warnings
    ));
    buf
}

#[must_use]
pub fn encode_map_json(out: &MapOutput) -> String {
    let mut buf = String::with_capacity(512);
    buf.push_str("{\"module_docs\":");
    push_json_str_array(&mut buf, &out.module_docs);
    buf.push_str(",\"parts\":");
    push_json_str_array(&mut buf, &out.parts);
    buf.push_str(",\"ports\":");
    push_json_str_array(&mut buf, &out.ports);
    buf.push_str(",\"assumptions\":");
    push_json_str_array(&mut buf, &out.assumptions);
    buf.push_str(",\"norm_refs\":");
    push_json_str_array(&mut buf, &out.norm_refs);
    buf.push('}');
    buf
}

#[must_use]
pub fn encode_emit_json(out: &EmitOutput) -> String {
    let mut buf = String::with_capacity(512);
    buf.push_str("{\"world_digest\":");
    push_json_str(&mut buf, &out.world_digest);
    buf.push_str(",\"artifacts\":[");
    for (idx, art) in out.artifacts.iter().enumerate() {
        if idx > 0 {
            buf.push(',');
        }
        buf.push_str("{\"view\":");
        push_json_str(&mut buf, art.view.as_str());
        buf.push_str(",\"path\":");
        push_json_str(&mut buf, &art.path);
        buf.push_str(&format!(",\"bytes_len\":{}", art.bytes_len));
        buf.push_str(",\"blake3_hex\":");
        push_json_str(&mut buf, &art.blake3_hex);
        buf.push('}');
    }
    buf.push_str("]}");
    buf
}

#[must_use]
pub fn encode_norm_ref_json(out: &NormRefOutput) -> String {
    let mut buf = String::with_capacity(256);
    buf.push_str("{\"body\":");
    push_json_str(&mut buf, &out.body);
    buf.push_str(",\"code\":");
    push_json_str(&mut buf, &out.code);
    buf.push_str(",\"edition\":");
    push_json_opt_str(&mut buf, out.edition.as_deref());
    buf.push_str(",\"clause\":");
    push_json_opt_str(&mut buf, out.clause.as_deref());
    buf.push_str(",\"canonical_id\":");
    push_json_str(&mut buf, &out.canonical_id);
    buf.push('}');
    buf
}
