pub(super) fn split_statements(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let bytes = text.as_bytes();
    let mut start = 0usize;
    let mut i = 0usize;
    let mut in_quote = false;
    while let Some(&b) = bytes.get(i) {
        if in_quote {
            if b == b'\'' {
                if bytes.get(i + 1) == Some(&b'\'') {
                    i += 2;
                    continue;
                }
                in_quote = false;
            }
            i += 1;
            continue;
        }
        if b == b'\'' {
            in_quote = true;
        } else if b == b';' {
            if let Some(stmt) = text.get(start..i) {
                let t = stmt.trim();
                if !t.is_empty() {
                    out.push(t);
                }
            }
            start = i + 1;
        }
        i += 1;
    }
    out
}

pub(super) fn unquote(raw: &str) -> String {
    let t = raw.trim();
    let inner = t
        .strip_prefix('\'')
        .and_then(|s| s.strip_suffix('\''))
        .unwrap_or(t);
    inner.replace("''", "'")
}

pub(super) fn parse_ref(raw: &str) -> Option<usize> {
    raw.trim().strip_prefix('#')?.parse::<usize>().ok()
}

pub(super) fn split_args(inside: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let bytes = inside.as_bytes();
    let mut start = 0usize;
    let mut depth = 0usize;
    let mut in_quote = false;
    let mut i = 0usize;
    while let Some(&b) = bytes.get(i) {
        if in_quote {
            if b == b'\'' {
                if bytes.get(i + 1) == Some(&b'\'') {
                    i += 2;
                    continue;
                }
                in_quote = false;
            }
            i += 1;
            continue;
        }
        match b {
            b'\'' => in_quote = true,
            b'(' => depth += 1,
            b')' => depth = depth.saturating_sub(1),
            b',' if depth == 0 => {
                if let Some(arg) = inside.get(start..i) {
                    out.push(arg.trim());
                }
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    if let Some(tail) = inside.get(start..) {
        let t = tail.trim();
        if !t.is_empty() || !out.is_empty() {
            out.push(t);
        }
    }
    out
}

pub(super) fn call_parts(expr: &str) -> Option<(&str, &str)> {
    let t = expr.trim();
    let open = t.find('(')?;
    let name = t.get(..open)?.trim();
    let close = t.rfind(')')?;
    if close <= open {
        return None;
    }
    Some((name, t.get(open + 1..close)?))
}

pub(super) fn split_complex(body: &str) -> Vec<(&str, &str)> {
    let t = body.trim();
    let inner = match (t.strip_prefix('('), t.ends_with(')')) {
        (Some(rest), true) => rest.get(..rest.len().saturating_sub(1)).unwrap_or(""),
        _ => return call_parts(t).into_iter().collect(),
    };
    let mut out = Vec::new();
    let bytes = inner.as_bytes();
    let mut i = 0usize;
    let mut in_quote = false;
    while i < bytes.len() {
        while bytes.get(i).is_some_and(u8::is_ascii_whitespace) {
            i += 1;
        }
        let name_start = i;
        while bytes
            .get(i)
            .is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'_')
        {
            i += 1;
        }
        let name = inner.get(name_start..i).unwrap_or("").trim();
        while bytes.get(i).is_some_and(u8::is_ascii_whitespace) {
            i += 1;
        }
        if bytes.get(i) != Some(&b'(') {
            i += 1;
            continue;
        }
        let arg_start = i + 1;
        let mut depth = 1usize;
        i += 1;
        while let Some(&b) = bytes.get(i) {
            if in_quote {
                if b == b'\'' {
                    if bytes.get(i + 1) == Some(&b'\'') {
                        i += 2;
                        continue;
                    }
                    in_quote = false;
                }
                i += 1;
                continue;
            }
            match b {
                b'\'' => in_quote = true,
                b'(' => depth += 1,
                b')' => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        let args = inner.get(arg_start..i).unwrap_or("");
                        if !name.is_empty() {
                            out.push((name, args));
                        }
                        i += 1;
                        break;
                    }
                }
                _ => {}
            }
            i += 1;
        }
    }
    out
}

pub(super) fn parse_measure_number(raw: &str) -> Option<f64> {
    let t = raw.trim();
    if let Ok(v) = t.parse::<f64>()
        && v.is_finite()
    {
        return Some(v);
    }
    let (_, inner) = call_parts(t)?;
    let v = inner.trim().parse::<f64>().ok()?;
    v.is_finite().then_some(v)
}

pub(super) fn parse_ref_list(raw: &str) -> Vec<usize> {
    let t = raw.trim();
    let inner = t
        .strip_prefix('(')
        .and_then(|s| s.strip_suffix(')'))
        .unwrap_or(t);
    split_args(inner)
        .into_iter()
        .filter_map(parse_ref)
        .collect()
}
