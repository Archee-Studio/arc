use super::coded;

pub(super) fn normalize_stack(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    let marker = "{\\H0.6x;\\S";
    while let Some(at) = rest.find(marker) {
        out.push_str(&rest[..at]);
        let after = &rest[at + marker.len()..];
        let Some(end) = after.find(';') else {
            out.push_str(&rest[at..]);
            return out;
        };
        let inner = &after[..end];
        let tail = &after[end + 1..];
        let tail = tail.strip_prefix('}').unwrap_or(tail);
        if let Some((upper, lower)) = inner.split_once('^') {
            let (u, l) = (upper.trim(), lower.trim());
            let symmetric = u
                .strip_prefix('+')
                .zip(l.strip_prefix('-'))
                .is_some_and(|(a, b)| !a.is_empty() && a == b);
            if symmetric {
                if let Some(mag) = u.strip_prefix('+') {
                    out.push_str("%%p");
                    out.push_str(mag);
                }
            } else {
                out.push_str(marker);
                out.push_str(u);
                out.push('^');
                out.push_str(l);
                out.push_str(";}");
            }
        } else {
            out.push_str(&rest[at..at + marker.len() + end + 1]);
            rest = &after[end + 1..];
            continue;
        }
        rest = tail;
    }
    out.push_str(rest);
    out
}

pub(super) fn measured(label: &str, value: f64) -> String {
    let value = format!("{value:.2}");
    let value = value.trim_end_matches('0').trim_end_matches('.');
    let sign = label.find('\u{2300}').map(|at| at + '\u{2300}'.len_utf8());
    let from = sign
        .or_else(|| label.find("x ").map(|at| at + 2))
        .or_else(|| label.starts_with(['R', '(']).then_some(1))
        .unwrap_or(0);
    let (before, after) = label.split_at(from);
    let rest = after
        .strip_prefix(value)
        .or_else(|| after.strip_prefix(value.replace('.', ",").as_str()))
        .filter(|rest| !rest.starts_with(|c: char| c.is_ascii_digit() || c == '.' || c == ','));
    coded(&rest.map_or_else(|| label.to_owned(), |rest| format!("{before}<>{rest}")))
}
