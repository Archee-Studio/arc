use arc_sys::fs::{Fs, FsError, normalize_path};

use crate::error::DriveError;

pub fn validate_out_path(fs: &dyn Fs, path: &str) -> Result<(), DriveError> {
    let result = normalize_path(path).and_then(|_norm| fs.exists(path));
    match result {
        Ok(_) => Ok(()),
        Err(FsError::Escape { .. }) => Err(DriveError::Usage(format!(
            "path escape rejected: '{path}'; run arc from the workspace root with a workspace-relative -o path"
        ))),
        Err(other) => Err(DriveError::Fs(other)),
    }
}

pub fn read_utf8(fs: &dyn Fs, path: &str) -> Result<String, DriveError> {
    if !fs.exists(path)? {
        return Err(DriveError::MissingFile(path.to_owned()));
    }
    let bytes = fs.read(path)?;
    String::from_utf8(bytes)
        .map_err(|err| DriveError::Io(format!("invalid UTF-8 in `{path}`: {err}")))
}

pub(crate) fn read_source_with_embedded(fs: &dyn Fs, path: &str) -> Option<String> {
    read_utf8(fs, path).ok().or_else(|| {
        arc_std::text(path)
            .map(str::to_owned)
    })
}

pub fn read_bytes(fs: &dyn Fs, path: &str) -> Result<Vec<u8>, DriveError> {
    if !fs.exists(path)? {
        return Err(DriveError::MissingFile(path.to_owned()));
    }
    Ok(fs.read(path)?)
}

#[must_use]
pub fn join_path(dir: &str, name: &str) -> String {
    let trimmed = dir.trim_end_matches('/');
    if trimmed.is_empty() {
        if dir.starts_with('/') {
            format!("/{name}")
        } else {
            name.to_owned()
        }
    } else if trimmed == "." {
        name.to_owned()
    } else {
        format!("{trimmed}/{name}")
    }
}

pub(crate) fn is_manifest_file(path: &str, filename: &str) -> bool {
    path.rsplit('/').next().unwrap_or(path) == filename
}

pub(crate) fn norm_rel_path(path: &str) -> &str {
    let mut cur = path;
    while let Some(rest) = cur.strip_prefix("./") {
        cur = rest;
    }
    let trimmed = cur.trim_end_matches('/');
    if trimmed.is_empty() {
        if cur.starts_with('/') { "/" } else { "." }
    } else {
        trimmed
    }
}

#[must_use]
pub fn pkg_name_from_path(path: &str) -> String {
    let file = path.rsplit('/').next().unwrap_or(path);
    let stem = file.strip_suffix(".arcl").or_else(|| file.strip_suffix(".air")).unwrap_or(file);
    let clean: String = stem
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '.' || c == '-' { c } else { '_' })
        .collect();
    if clean.is_empty() {
        "arc_unit".to_owned()
    } else {
        clean
    }
}

#[must_use]
pub fn ident_from_path(path: &str) -> String {
    let raw = pkg_name_from_path(path);
    let mut clean: String = raw
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '_' })
        .collect();
    if clean.is_empty() {
        return "arc_unit".to_owned();
    }
    if clean.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        clean.insert(0, '_');
    }
    clean
}

pub fn collect_arcl_files(fs: &dyn Fs, inputs: &[String]) -> Result<Vec<String>, DriveError> {
    let seeds = if inputs.is_empty() {
        vec![".".to_owned()]
    } else {
        inputs.to_vec()
    };
    let mut out = Vec::new();
    for seed in seeds {
        if !fs.exists(&seed)? {
            return Err(DriveError::MissingFile(seed));
        }
        if fs.is_dir(&seed)? {
            walk_arcl_dir(fs, &seed, &mut out)?;
        } else {
            out.push(seed);
        }
    }
    out.sort_by(|a, b| norm_rel_path(a).cmp(norm_rel_path(b)));
    out.dedup_by(|a, b| norm_rel_path(a) == norm_rel_path(b));
    Ok(out)
}

fn walk_arcl_dir(fs: &dyn Fs, dir: &str, out: &mut Vec<String>) -> Result<(), DriveError> {
    let mut entries = fs.list(dir)?;
    entries.sort();
    for entry in entries {
        if entry == ".git" || entry == "target" || entry.starts_with('.') {
            continue;
        }
        let child = join_path(dir, &entry);
        if fs.is_dir(&child)? {
            walk_arcl_dir(fs, &child, out)?;
        } else if entry.ends_with(".arcl") {
            out.push(child);
        }
    }
    Ok(())
}

pub fn resolve_primary_arcl(fs: &dyn Fs, path: Option<&str>) -> Result<String, DriveError> {
    if let Some(p) = path {
        if !fs.exists(p)? {
            return Err(DriveError::MissingFile(p.to_owned()));
        }
        if fs.is_dir(p)? {
            let files = collect_arcl_files(fs, &[p.to_owned()])?;
            let found = files
                .iter()
                .find(|f| !is_manifest_file(f, "package.arcl") && !is_manifest_file(f, "workspace.arcl"))
                .or_else(|| files.first())
                .cloned();
            return found.ok_or_else(|| DriveError::MissingFile(format!("no .arcl file in `{p}`")));
        }
        return Ok(p.to_owned());
    }
    let files = collect_arcl_files(fs, &[])?;
    let found = files
        .iter()
        .find(|f| !is_manifest_file(f, "package.arcl") && !is_manifest_file(f, "workspace.arcl"))
        .or_else(|| files.first())
        .cloned();
    found.ok_or_else(|| DriveError::MissingFile("no .arcl file found in current directory".to_owned()))
}
