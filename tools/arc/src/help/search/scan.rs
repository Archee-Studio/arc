use super::Entry;
use super::Group;

const LONG: usize = 40;

fn unescape_str(raw: &str) -> Option<String> {
    let inner = raw.strip_prefix('"')?.strip_suffix('"')?;
    if !inner.contains('\\') {
        return Some(inner.to_owned());
    }
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next()? {
                'n' => out.push('\n'),
                't' => out.push('\t'),
                'r' => out.push('\r'),
                '"' => out.push('"'),
                '\\' => out.push('\\'),
                _ => return None,
            }
        } else {
            out.push(c);
        }
    }
    Some(out)
}

fn scan_str(b: u8, in_str: &mut bool, esc: &mut bool) -> bool {
    if *in_str {
        if *esc {
            *esc = false;
        } else if b == b'\\' {
            *esc = true;
        } else if b == b'"' {
            *in_str = false;
        }
        return true;
    }
    if b == b'"' {
        *in_str = true;
        return true;
    }
    false
}

fn strip_line_comment(line: &str) -> &str {
    let (bytes, mut in_str, mut esc) = (line.as_bytes(), false, false);
    for (i, &b) in bytes.iter().enumerate() {
        if !scan_str(b, &mut in_str, &mut esc) && b == b'-' && bytes.get(i + 1) == Some(&b'-') {
            return line.get(..i).unwrap_or(line).trim_end();
        }
    }
    line.trim_end()
}

fn strip_assumed(rhs: &str) -> &str {
    let (bytes, needle, mut in_str, mut esc, mut depth) =
        (rhs.as_bytes(), b" assumed ", false, false, 0_i32);
    for (i, &b) in bytes.iter().enumerate() {
        if scan_str(b, &mut in_str, &mut esc) {
            continue;
        }
        match b {
            b'{' | b'[' | b'(' => depth += 1,
            b'}' | b']' | b')' => depth -= 1,
            b' ' if depth == 0 && bytes.get(i..i + needle.len()) == Some(needle) => {
                return rhs.get(..i).unwrap_or(rhs).trim_end();
            }
            _ => {}
        }
    }
    rhs.trim_end()
}

fn brace_delta(line: &str) -> i32 {
    let (mut in_str, mut esc, mut delta) = (false, false, 0_i32);
    for &b in line.as_bytes() {
        if !scan_str(b, &mut in_str, &mut esc) {
            match b {
                b'{' | b'[' | b'(' => delta += 1,
                b'}' | b']' | b')' => delta -= 1,
                _ => {}
            }
        }
    }
    delta
}

pub(super) fn scan_parts_file(file: &'static str, text: &'static str) -> Option<Vec<Entry>> {
    let place = format!("use std/{}", file.trim_end_matches(".arcl"));
    let mut out = Vec::new();
    let mut depth = 0_i32;
    let mut current: Option<(String, Vec<String>, String)> = None;
    let mut pending_in: Option<(String, String, i32)> = None;
    for raw_line in text.lines() {
        let line = strip_line_comment(raw_line);
        let trimmed = line.trim();
        let delta = brace_delta(line);
        if let Some((name, mut acc, mut p_depth)) = pending_in.take() {
            acc.push('\n');
            acc.push_str(raw_line);
            p_depth += delta;
            depth += delta;
            if p_depth <= 0 {
                let rhs = strip_assumed(acc.trim());
                let form = if rhs.len() > LONG {
                    format!("{name}?")
                } else {
                    format!("{name} = {rhs}")
                };
                if let Some((_, ref mut ins, _)) = current {
                    ins.push(form);
                }
            } else {
                pending_in = Some((name, acc, p_depth));
            }
            continue;
        }
        if depth == 0
            && let Some(rest) = trimmed.strip_prefix("part ")
        {
            let name = rest.split([' ', '{', '\t']).next()?.trim();
            if name.is_empty() {
                return None;
            }
            current = Some((name.to_owned(), Vec::new(), String::new()));
            depth += delta;
            if depth == 0
                && let Some((pname, ins, note)) = current.take()
            {
                out.push(Entry {
                    group: Group::Part,
                    form: format!("{pname} {{ {} }}", ins.join(", ")),
                    name: pname,
                    note,
                    place: place.clone(),
                });
            }
            continue;
        }
        if depth == 1
            && let Some((_, ref mut ins, ref mut note)) = current
        {
            if let Some(rest) = trimmed.strip_prefix("about")
                && let Some(rhs) = rest.trim_start().strip_prefix('=')
            {
                *note = unescape_str(rhs.trim())?;
            } else if let Some(rest) = trimmed.strip_prefix("in ") {
                let rest = rest.trim_start();
                let name_end = rest
                    .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                    .unwrap_or(rest.len());
                let name = rest.get(..name_end)?;
                if name.is_empty() {
                    return None;
                }
                let after = rest.get(name_end..)?.trim_start();
                if let Some(rhs) = after.strip_prefix('=') {
                    let rhs = strip_assumed(rhs.trim());
                    if delta > 0 {
                        pending_in = Some((name.to_owned(), rhs.to_owned(), delta));
                    } else {
                        let form = if rhs.len() > LONG {
                            format!("{name}?")
                        } else {
                            format!("{name} = {rhs}")
                        };
                        ins.push(form);
                    }
                } else if let Some(kind) = after.strip_prefix(':') {
                    let kind = kind.trim();
                    let form = format!("{name}: {kind}");
                    if form.len() > name.len() + 3 + LONG {
                        ins.push(format!("{name}?"));
                    } else {
                        ins.push(form);
                    }
                } else if after.is_empty() {
                    ins.push(name.to_owned());
                } else {
                    return None;
                }
            }
        }
        depth += delta;
        if depth == 0
            && let Some((pname, ins, note)) = current.take()
        {
            out.push(Entry {
                group: Group::Part,
                form: format!("{pname} {{ {} }}", ins.join(", ")),
                name: pname,
                note,
                place: place.clone(),
            });
        }
    }
    if current.is_some() || pending_in.is_some() {
        return None;
    }
    Some(out)
}

pub(super) fn scan_rules_file(file: &'static str, text: &'static str) -> Option<Vec<Entry>> {
    let place = format!("arc verify FILE std/{file}");
    let mut out = Vec::new();
    let mut depth = 0_i32;
    let mut current: Option<(String, String)> = None;
    for raw_line in text.lines() {
        let line = strip_line_comment(raw_line);
        let trimmed = line.trim();
        let delta = brace_delta(line);
        if depth == 0
            && let Some(rest) = trimmed.strip_prefix("rule ")
        {
            let name = rest.split([' ', '{', '\t']).next()?.trim();
            if name.is_empty() {
                return None;
            }
            current = Some((name.to_owned(), String::new()));
            depth += delta;
            continue;
        }
        if depth == 1
            && let Some((_, ref mut note)) = current
            && let Some(rest) = trimmed.strip_prefix("say ")
        {
            *note = unescape_str(rest.trim())?;
        }
        depth += delta;
        if depth == 0
            && let Some((rname, note)) = current.take()
        {
            out.push(Entry {
                group: Group::Rule,
                form: rname.clone(),
                name: rname,
                note,
                place: place.clone(),
            });
        }
    }
    if current.is_some() {
        return None;
    }
    Some(out)
}

#[cfg(test)]
#[path = "scan.test.rs"]
mod tests;
