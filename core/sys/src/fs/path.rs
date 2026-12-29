use crate::fs::error::FsError;

pub fn normalize_path(raw: &str) -> Result<String, FsError> {
    if raw.contains('\0') {
        return Err(FsError::InvalidPath {
            path: raw.to_owned(),
            reason: "contains null byte".to_owned(),
        });
    }
    if raw.starts_with('/') || raw.starts_with('\\') {
        return Err(FsError::Escape {
            path: raw.to_owned(),
        });
    }
    if raw.contains(':') {
        let mut chars = raw.chars();
        if let (Some(first), Some(':')) = (chars.next(), chars.next())
            && first.is_ascii_alphabetic()
        {
            return Err(FsError::Escape {
                path: raw.to_owned(),
            });
        }
    }

    let mut parts: Vec<&str> = Vec::new();
    for segment in raw.split(['/', '\\']) {
        match segment {
            "" | "." => {}
            ".." => {
                if parts.pop().is_none() {
                    return Err(FsError::Escape {
                        path: raw.to_owned(),
                    });
                }
            }
            name => parts.push(name),
        }
    }
    if let Some(first) = parts.first() {
        let mut chars = first.chars();
        if let (Some(drive), Some(':')) = (chars.next(), chars.next())
            && drive.is_ascii_alphabetic()
        {
            return Err(FsError::Escape {
                path: raw.to_owned(),
            });
        }
    }
    Ok(parts.join("/"))
}

pub(crate) fn parent_path(normalized: &str) -> &str {
    match normalized.rfind('/') {
        Some(idx) => normalized.get(..idx).unwrap_or(""),
        None => "",
    }
}

pub(crate) fn child_name<'a>(dir: &str, candidate: &'a str) -> Option<&'a str> {
    let rest = if dir.is_empty() {
        candidate
    } else {
        candidate
            .strip_prefix(dir)
            .and_then(|s| s.strip_prefix('/'))?
    };
    if rest.is_empty() {
        return None;
    }
    match rest.find('/') {
        Some(idx) => rest.get(..idx),
        None => Some(rest),
    }
}

pub(crate) fn is_strict_descendant(ancestor: &str, candidate: &str) -> bool {
    if ancestor.is_empty() {
        return !candidate.is_empty();
    }
    candidate
        .strip_prefix(ancestor)
        .is_some_and(|rest| rest.starts_with('/'))
}
