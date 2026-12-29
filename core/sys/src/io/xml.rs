#[must_use]
pub fn escape_xml(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            other => out.push(other),
        }
    }
    out
}

#[must_use]
pub fn unescape_xml(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(amp) = rest.find('&') {
        if let Some(prefix) = rest.get(..amp) {
            out.push_str(prefix);
        }
        let Some(after_amp) = rest.get(amp..) else {
            break;
        };
        if let Some(tail) = after_amp.strip_prefix("&amp;") {
            out.push('&');
            rest = tail;
        } else if let Some(tail) = after_amp.strip_prefix("&lt;") {
            out.push('<');
            rest = tail;
        } else if let Some(tail) = after_amp.strip_prefix("&gt;") {
            out.push('>');
            rest = tail;
        } else if let Some(tail) = after_amp.strip_prefix("&quot;") {
            out.push('"');
            rest = tail;
        } else if let Some(tail) = after_amp.strip_prefix("&apos;") {
            out.push('\'');
            rest = tail;
        } else if let Some(tail) = after_amp.strip_prefix('&') {
            out.push('&');
            rest = tail;
        } else {
            break;
        }
    }
    out.push_str(rest);
    out
}
