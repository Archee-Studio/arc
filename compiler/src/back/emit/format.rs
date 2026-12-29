use crate::mid::air::Dims;

pub(crate) fn push_json_escaped(out: &mut String, text: &str) {
    out.push('"');
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => {
                let code = u32::from(c);
                out.push_str(&format!("\\u{code:04x}"));
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

pub(crate) fn push_csv_field(out: &mut String, text: &str) {
    let needs_quote = text.contains([',', '"', '\n', '\r']);
    if !needs_quote {
        out.push_str(text);
        return;
    }
    out.push('"');
    for ch in text.chars() {
        if ch == '"' {
            out.push_str("\"\"");
        } else {
            out.push(ch);
        }
    }
    out.push('"');
}

pub(crate) fn normalize_zero(value: f64) -> f64 {
    if value == 0.0 { 0.0 } else { value }
}

pub(crate) fn format_canonical_f64(value: f64) -> String {
    let v = normalize_zero(value);
    if v.fract() == 0.0 && v.abs() < 1.0e15 {
        format!("{v:.1}")
    } else {
        format!("{v}")
    }
}

pub(crate) fn format_dims(dims: Dims) -> String {
    let [l, m, t, i, th, n, j, a] = dims.0;
    format!("L={l} M={m} T={t} I={i} Th={th} N={n} J={j} A={a}")
}
