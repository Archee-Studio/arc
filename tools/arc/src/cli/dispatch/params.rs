use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{Map, Number, Value};

static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);

pub(crate) struct ResolvedParams {
    path: String,
    temp: Option<PathBuf>,
}

impl ResolvedParams {
    pub(crate) fn as_str(&self) -> &str {
        &self.path
    }
}

impl Drop for ResolvedParams {
    fn drop(&mut self) {
        if let Some(path) = self.temp.take() {
            let _removed = std::fs::remove_file(path);
        }
    }
}

fn split_pairs(raw: &str) -> Result<Vec<&str>, String> {
    let mut parts = Vec::new();
    let mut start = 0_usize;
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for (idx, ch) in raw.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if let Some(q) = quote {
            if ch == '\\' {
                escaped = true;
            } else if ch == q {
                quote = None;
            }
            continue;
        }
        match ch {
            '"' | '\'' => quote = Some(ch),
            ',' => {
                if let Some(slice) = raw.get(start..idx) {
                    parts.push(slice);
                }
                start = idx + 1;
            }
            _ => {}
        }
    }
    if quote.is_some() {
        return Err(
            "unclosed quote in --params\n    fix: pass --params d=25mm,len=40mm or a JSON file\n"
                .to_owned(),
        );
    }
    if let Some(tail) = raw.get(start..) {
        parts.push(tail);
    }
    Ok(parts)
}

fn unquote(raw: &str) -> &str {
    let trimmed = raw.trim();
    if trimmed.len() >= 2 {
        if let Some(inner) = trimmed.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
            return inner;
        }
        if let Some(inner) = trimmed
            .strip_prefix('\'')
            .and_then(|s| s.strip_suffix('\''))
        {
            return inner;
        }
    }
    trimmed
}

fn parse_kv_json(raw: &str) -> Result<String, String> {
    let mut map = Map::new();
    for part in split_pairs(raw)? {
        let trimmed = part.trim();
        let Some((key_raw, val_raw)) = trimmed.split_once('=') else {
            return Err(format!(
                "invalid --params entry `{trimmed}`\n    fix: pass --params key=val (e.g. --params d=25mm,len=40mm) or a JSON file\n"
            ));
        };
        let key = key_raw.trim();
        let val = unquote(val_raw);
        if key.is_empty() || val.is_empty() {
            return Err(format!(
                "empty key or value in --params `{trimmed}`\n    fix: pass --params key=val (e.g. --params d=25mm,len=40mm)\n"
            ));
        }
        let json_val = val
            .parse::<f64>()
            .ok()
            .filter(|n| n.is_finite())
            .and_then(Number::from_f64)
            .map_or_else(|| Value::String(val.to_owned()), Value::Number);
        map.insert(key.to_owned(), json_val);
    }
    if map.is_empty() {
        return Err(
            "empty --params override\n    fix: pass --params key=val or a JSON file\n".to_owned(),
        );
    }
    serde_json::to_string(&Value::Object(map)).map_err(|err| format!("{err}\n"))
}

fn write_temp(json: &str) -> Result<ResolvedParams, String> {
    let seq = NEXT_TEMP.fetch_add(1, Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!("arc_params_{}_{seq}.json", std::process::id()));
    std::fs::write(&path, json.as_bytes())
        .map_err(|err| format!("write temp params {}: {err}\n", path.display()))?;
    let shown = path.to_string_lossy().into_owned();
    Ok(ResolvedParams {
        path: shown,
        temp: Some(path),
    })
}

pub(crate) fn resolve(raw: Option<&str>) -> Result<Option<ResolvedParams>, String> {
    let Some(spec) = raw else {
        return Ok(None);
    };
    if spec == "-" || Path::new(spec).is_file() {
        return Ok(Some(ResolvedParams {
            path: spec.to_owned(),
            temp: None,
        }));
    }
    let trimmed = spec.trim();
    if trimmed.starts_with('{') {
        let parsed: Value = serde_json::from_str(trimmed).map_err(|err| {
            format!("invalid inline JSON in --params: {err}\n    fix: pass --params '{{\"d\":\"25 mm\"}}' or --params d=25mm\n")
        })?;
        if !parsed.is_object() {
            return Err(
                "inline JSON in --params must be an object\n    fix: pass --params '{\"d\":\"25 mm\"}'\n"
                    .to_owned(),
            );
        }
        return write_temp(trimmed).map(Some);
    }
    if trimmed.contains('=') {
        let json = parse_kv_json(trimmed)?;
        return write_temp(&json).map(Some);
    }
    Ok(Some(ResolvedParams {
        path: spec.to_owned(),
        temp: None,
    }))
}

#[cfg(test)]
#[path = "params.test.rs"]
mod tests;
