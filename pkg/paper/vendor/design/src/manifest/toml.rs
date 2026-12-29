use std::collections::BTreeMap;

use super::{Dependency, ManifestError};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct LockEntry {
    pub(super) line: usize,
    pub(super) name: Option<String>,
    pub(super) path: Option<String>,
    pub(super) version: Option<String>,
    pub(super) sha256: Option<String>,
}

pub(super) fn parse_dependencies(
    file: &str,
    input: &str,
) -> Result<Vec<(usize, Dependency)>, ManifestError> {
    let mut out: Vec<(usize, Dependency)> = Vec::new();
    let mut subtables: BTreeMap<String, (usize, Option<String>, Option<String>)> = BTreeMap::new();
    let mut section = String::new();
    for (idx, raw) in input.lines().enumerate() {
        let line_no = idx + 1;
        let line = strip_comment(raw).trim();
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix("[[") {
            let Some(name) = rest.strip_suffix("]]") else {
                return Err(syntax(file, line_no, "unclosed array table header"));
            };
            section = format!("[[{}]]", name.trim());
            continue;
        }
        if let Some(rest) = line.strip_prefix('[') {
            let Some(name) = rest.strip_suffix(']') else {
                return Err(syntax(file, line_no, "unclosed table header"));
            };
            name.trim().clone_into(&mut section);
            if let Some(dep_name) = section.strip_prefix("dependencies.") {
                let dep_name = dep_name.trim().to_owned();
                if subtables.contains_key(&dep_name) {
                    return Err(invalid(
                        file,
                        line_no,
                        format!("duplicate dependency section `[dependencies.{dep_name}]`"),
                    ));
                }
                subtables.insert(dep_name, (line_no, None, None));
            }
            continue;
        }
        if section == "dependencies" {
            let (key, val) = split_kv(file, line_no, line)?;
            let dep = parse_dep_value(file, line_no, key, val)?;
            out.push((line_no, dep));
        } else if let Some(dep_name) = section.strip_prefix("dependencies.") {
            let (key, val) = split_kv(file, line_no, line)?;
            let text = parse_string(file, line_no, val)?;
            let entry = subtables
                .entry(dep_name.trim().to_owned())
                .or_insert((line_no, None, None));
            assign_dep_field(
                file,
                line_no,
                dep_name.trim(),
                key,
                text,
                &mut entry.1,
                &mut entry.2,
            )?;
        }
    }
    for (name, (line_no, path, version)) in subtables {
        out.push((
            line_no,
            Dependency {
                name,
                path,
                version,
            },
        ));
    }
    Ok(out)
}

pub(super) fn parse_lock_entries(file: &str, input: &str) -> Result<Vec<LockEntry>, ManifestError> {
    let mut entries = Vec::new();
    let mut in_deps = false;
    let mut current: Option<LockEntry> = None;
    for (idx, raw) in input.lines().enumerate() {
        let line_no = idx + 1;
        let line = strip_comment(raw).trim();
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix("[[") {
            let Some(name) = rest.strip_suffix("]]") else {
                return Err(syntax(file, line_no, "unclosed array table header"));
            };
            if let Some(prev) = current.take() {
                entries.push(prev);
            }
            let header = name.trim();
            in_deps = header == "dependencies";
            if in_deps {
                current = Some(LockEntry {
                    line: line_no,
                    name: None,
                    path: None,
                    version: None,
                    sha256: None,
                });
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix('[') {
            if rest.strip_suffix(']').is_none() {
                return Err(syntax(file, line_no, "unclosed table header"));
            }
            if let Some(prev) = current.take() {
                entries.push(prev);
            }
            in_deps = false;
            continue;
        }
        if !in_deps {
            continue;
        }
        let Some(entry) = current.as_mut() else {
            continue;
        };
        let (key, val) = split_kv(file, line_no, line)?;
        let text = parse_string(file, line_no, val)?;
        match key {
            "name" => set_once(file, line_no, "name", &mut entry.name, text)?,
            "path" => set_once(file, line_no, "path", &mut entry.path, text)?,
            "version" => set_once(file, line_no, "version", &mut entry.version, text)?,
            "sha256" => set_once(file, line_no, "sha256", &mut entry.sha256, text)?,
            other => {
                return Err(invalid(
                    file,
                    line_no,
                    format!("unknown key `{other}` in `[[dependencies]]`"),
                ));
            }
        }
    }
    if let Some(prev) = current {
        entries.push(prev);
    }
    Ok(entries)
}

pub(super) fn quote(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for ch in value.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

fn parse_dep_value(
    file: &str,
    line_no: usize,
    name: &str,
    raw: &str,
) -> Result<Dependency, ManifestError> {
    let trimmed = raw.trim();
    if let Some(inner) = trimmed.strip_prefix('{') {
        let Some(body) = inner.strip_suffix('}') else {
            return Err(syntax(file, line_no, "unclosed inline table"));
        };
        let mut path = None;
        let mut version = None;
        for part in split_table_items(file, line_no, body)? {
            let item = part.trim();
            if item.is_empty() {
                continue;
            }
            let (key, val) = split_kv(file, line_no, item)?;
            let text = parse_string(file, line_no, val)?;
            assign_dep_field(file, line_no, name, key, text, &mut path, &mut version)?;
        }
        return Ok(Dependency {
            name: name.to_owned(),
            path,
            version,
        });
    }
    let version = parse_string(file, line_no, trimmed)?;
    if version.trim().is_empty() {
        return Err(invalid(
            file,
            line_no,
            format!("dependency `{name}` has an empty version"),
        ));
    }
    Ok(Dependency {
        name: name.to_owned(),
        path: None,
        version: Some(version),
    })
}

fn assign_dep_field(
    file: &str,
    line_no: usize,
    dep_name: &str,
    key: &str,
    text: String,
    path: &mut Option<String>,
    version: &mut Option<String>,
) -> Result<(), ManifestError> {
    if text.trim().is_empty() {
        return Err(invalid(
            file,
            line_no,
            format!("dependency `{dep_name}` field `{key}` cannot be empty"),
        ));
    }
    match key {
        "path" => set_once(file, line_no, "path", path, text),
        "version" => set_once(file, line_no, "version", version, text),
        other => Err(invalid(
            file,
            line_no,
            format!("unknown key `{other}` for dependency `{dep_name}`"),
        )),
    }
}

fn set_once(
    file: &str,
    line_no: usize,
    key: &str,
    slot: &mut Option<String>,
    value: String,
) -> Result<(), ManifestError> {
    if slot.is_some() {
        return Err(invalid(file, line_no, format!("duplicate key `{key}`")));
    }
    *slot = Some(value);
    Ok(())
}

fn split_kv<'a>(
    file: &str,
    line_no: usize,
    text: &'a str,
) -> Result<(&'a str, &'a str), ManifestError> {
    let Some((key, val)) = text.split_once('=') else {
        return Err(syntax(file, line_no, "expected `key = value`"));
    };
    let key = key.trim();
    if key.is_empty() {
        return Err(syntax(file, line_no, "empty key name"));
    }
    Ok((key, val.trim()))
}

fn split_table_items<'a>(
    file: &str,
    line_no: usize,
    body: &'a str,
) -> Result<Vec<&'a str>, ManifestError> {
    let mut parts = Vec::new();
    let mut start = 0;
    let mut quote_char: Option<char> = None;
    let mut escaped = false;
    for (idx, ch) in body.char_indices() {
        if let Some(q) = quote_char {
            if escaped {
                escaped = false;
            } else if q == '"' && ch == '\\' {
                escaped = true;
            } else if ch == q {
                quote_char = None;
            }
            continue;
        }
        match ch {
            '"' | '\'' => quote_char = Some(ch),
            ',' => {
                if let Some(slice) = body.get(start..idx) {
                    parts.push(slice);
                }
                start = idx + 1;
            }
            _ => {}
        }
    }
    if quote_char.is_some() {
        return Err(syntax(file, line_no, "unterminated string in inline table"));
    }
    if let Some(tail) = body.get(start..) {
        parts.push(tail);
    }
    Ok(parts)
}

fn parse_string(file: &str, line_no: usize, raw: &str) -> Result<String, ManifestError> {
    let trimmed = raw.trim();
    if let Some(inner) = trimmed.strip_prefix('\'') {
        let Some(content) = inner.strip_suffix('\'') else {
            return Err(syntax(file, line_no, "unterminated literal string"));
        };
        return Ok(content.to_owned());
    }
    let Some(inner) = trimmed.strip_prefix('"') else {
        return Err(syntax(file, line_no, "expected quoted string"));
    };
    let Some(content) = inner.strip_suffix('"') else {
        return Err(syntax(file, line_no, "unterminated string"));
    };
    let mut out = String::with_capacity(content.len());
    let mut chars = content.chars();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            out.push(ch);
            continue;
        }
        match chars.next() {
            Some('\\') => out.push('\\'),
            Some('"') => out.push('"'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some(other) => {
                return Err(syntax(
                    file,
                    line_no,
                    format!("unsupported escape `\\{other}`"),
                ));
            }
            None => return Err(syntax(file, line_no, "trailing backslash in string")),
        }
    }
    Ok(out)
}

fn strip_comment(line: &str) -> &str {
    let mut quote_char: Option<char> = None;
    let mut escaped = false;
    for (idx, ch) in line.char_indices() {
        if let Some(q) = quote_char {
            if escaped {
                escaped = false;
            } else if q == '"' && ch == '\\' {
                escaped = true;
            } else if ch == q {
                quote_char = None;
            }
            continue;
        }
        match ch {
            '"' | '\'' => quote_char = Some(ch),
            '#' => return line.get(..idx).unwrap_or(line),
            _ => {}
        }
    }
    line
}

fn syntax(file: &str, line: usize, message: impl Into<String>) -> ManifestError {
    ManifestError::Syntax {
        file: file.to_owned(),
        line,
        message: message.into(),
    }
}

fn invalid(file: &str, line: usize, message: impl Into<String>) -> ManifestError {
    ManifestError::Invalid {
        file: file.to_owned(),
        line,
        message: message.into(),
    }
}
