use std::path::{Path, PathBuf};

use crate::scanner::Scanner;
use crate::{ArcDevError, collect_files, read_text, rel_display};

const PKG_NAMES: &[&str] = &["iso", "asme", "tcvn", "iec"];

const VALID_KINDS: &[&str] = &[
    "part",
    "port",
    "fn",
    "type",
    "enum",
    "trait",
    "layer",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SigTarget {
    Std,
    Pkg,
    Kits,
}

impl SigTarget {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Std => "std",
            Self::Pkg => "pkg",
            Self::Kits => "kits",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "std" => Some(Self::Std),
            "pkg" => Some(Self::Pkg),
            "kits" => Some(Self::Kits),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SigEntry {
    pub module_path: String,
    pub kind: String,
    pub name: String,
    pub line: String,
}

fn is_ident_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_'
}

fn strip_comments_outside_strings(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars().peekable();
    let mut in_string = false;
    let mut in_raw_string = false;
    let mut prev_ident = false;
    while let Some(ch) = chars.next() {
        if in_string {
            out.push(ch);
            if ch == '\\' {
                if let Some(escaped) = chars.next() {
                    out.push(escaped);
                }
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }
        if in_raw_string {
            out.push(ch);
            if ch == '"' {
                in_raw_string = false;
            }
            continue;
        }
        if !prev_ident && ch == 'r' && chars.peek() == Some(&'"') {
            out.push(ch);
            if let Some(quote) = chars.next() {
                out.push(quote);
            }
            in_raw_string = true;
            prev_ident = false;
            continue;
        }
        if ch == '"' {
            in_string = true;
            prev_ident = false;
            out.push(ch);
            continue;
        }
        if ch == '/' && chars.peek() == Some(&'/') {
            for next in chars.by_ref() {
                if next == '\n' {
                    out.push(' ');
                    break;
                }
            }
            prev_ident = false;
            continue;
        }
        prev_ident = is_ident_char(ch);
        out.push(ch);
    }
    out
}

fn collapse_ws(raw: &str) -> String {
    let cleaned = strip_comments_outside_strings(raw);
    let mut out = String::with_capacity(cleaned.len());
    let mut in_string = false;
    let mut in_raw_string = false;
    let mut prev_ident = false;
    let mut pending_space = false;
    let mut chars = cleaned.chars().peekable();

    while let Some(ch) = chars.next() {
        if in_string {
            out.push(ch);
            if ch == '\\' {
                if let Some(escaped) = chars.next() {
                    out.push(escaped);
                }
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }
        if in_raw_string {
            out.push(ch);
            if ch == '"' {
                in_raw_string = false;
            }
            continue;
        }
        if ch.is_whitespace() {
            pending_space = !out.is_empty();
            prev_ident = false;
            continue;
        }
        if matches!(ch, ')' | ',' | ']' | ':') {
            pending_space = false;
        } else if pending_space {
            if !matches!(out.chars().last(), Some('(' | '[')) {
                out.push(' ');
            }
            pending_space = false;
        }
        if !prev_ident && ch == 'r' && chars.peek() == Some(&'"') {
            out.push(ch);
            if let Some(quote) = chars.next() {
                out.push(quote);
            }
            in_raw_string = true;
            prev_ident = false;
            continue;
        }
        if ch == '"' {
            in_string = true;
            prev_ident = false;
        } else {
            prev_ident = is_ident_char(ch);
        }
        out.push(ch);
    }
    out.trim().to_owned()
}

fn find_top_level_keyword(header: &str, keyword: &str) -> Option<usize> {
    let mut paren_depth: usize = 0;
    let mut bracket_depth: usize = 0;
    let mut in_string = false;
    let mut in_raw_string = false;
    let mut prev_ident = false;
    let mut iter = header.char_indices().peekable();

    while let Some((idx, ch)) = iter.next() {
        if in_string {
            if ch == '\\' {
                let _ = iter.next();
            } else if ch == '"' {
                in_string = false;
            }
            prev_ident = false;
            continue;
        }
        if in_raw_string {
            if ch == '"' {
                in_raw_string = false;
            }
            prev_ident = false;
            continue;
        }
        if !prev_ident && ch == 'r' && iter.peek().is_some_and(|&(_, next)| next == '"') {
            let _ = iter.next();
            in_raw_string = true;
            prev_ident = false;
            continue;
        }
        match ch {
            '"' => {
                in_string = true;
                prev_ident = false;
            }
            '(' => {
                paren_depth = paren_depth.saturating_add(1);
                prev_ident = false;
            }
            ')' => {
                paren_depth = paren_depth.saturating_sub(1);
                prev_ident = false;
            }
            '[' => {
                bracket_depth = bracket_depth.saturating_add(1);
                prev_ident = false;
            }
            ']' => {
                bracket_depth = bracket_depth.saturating_sub(1);
                prev_ident = false;
            }
            _ => {
                if paren_depth == 0
                    && bracket_depth == 0
                    && !prev_ident
                    && let Some(after) = header.get(idx..).and_then(|t| t.strip_prefix(keyword))
                    && !after.chars().next().is_some_and(is_ident_char)
                {
                    return Some(idx);
                }
                prev_ident = is_ident_char(ch);
            }
        }
    }
    None
}

fn strip_fn_contracts(header: &str) -> String {
    let mut cut = header.len();
    for kw in ["require", "needs"] {
        if let Some(idx) = find_top_level_keyword(header, kw)
            && idx < cut
        {
            cut = idx;
        }
    }
    header.get(..cut).unwrap_or(header).trim().to_owned()
}

fn strip_trailing_commas_in_parens(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars().peekable();
    let mut in_string = false;
    let mut in_raw_string = false;
    let mut prev_ident = false;
    while let Some(ch) = chars.next() {
        if in_string {
            out.push(ch);
            if ch == '\\' {
                if let Some(escaped) = chars.next() {
                    out.push(escaped);
                }
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }
        if in_raw_string {
            out.push(ch);
            if ch == '"' {
                in_raw_string = false;
            }
            continue;
        }
        if !prev_ident && ch == 'r' && chars.peek() == Some(&'"') {
            out.push(ch);
            if let Some(quote) = chars.next() {
                out.push(quote);
            }
            in_raw_string = true;
            prev_ident = false;
            continue;
        }
        if ch == '"' {
            in_string = true;
            prev_ident = false;
            out.push(ch);
            continue;
        }
        if ch == ',' && chars.peek() == Some(&')') {
            prev_ident = false;
            continue;
        }
        prev_ident = is_ident_char(ch);
        out.push(ch);
    }
    out
}

fn extract_enum_variants(body: &str) -> Vec<String> {
    let inner = body
        .strip_prefix('{')
        .and_then(|s| s.strip_suffix('}'))
        .unwrap_or(body);
    strip_comments_outside_strings(inner)
        .split([',', '\n'])
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .map(|item| item.chars().take_while(|c| is_ident_char(*c)).collect())
        .filter(|name: &String| !name.is_empty())
        .collect()
}

fn is_shape_primitive(module_path: &str, name: &str) -> bool {
    module_path == "std.mcad.shape"
        && matches!(name, "cylinder" | "tube" | "cone" | "block" | "extrude" | "revolve" | "sweep" | "fillet" | "chamfer")
}

fn part_metadata_suffix(module_path: &str, name: &str, body: Option<&str>) -> String {
    let mut is_solid = is_shape_primitive(module_path, name);
    let mut ports: Vec<String> = Vec::new();
    if let Some(raw_body) = body {
        let inner = raw_body.strip_prefix('{').and_then(|s| s.strip_suffix('}')).unwrap_or(raw_body);
        let cleaned = strip_comments_outside_strings(inner);
        let (mut in_s, mut in_r, mut prev_id) = (false, false, false);
        let mut stmt = String::new();
        let mut it = cleaned.chars().peekable();
        while let Some(ch) = it.next() {
            if in_s {
                if ch == '\\' { let _ = it.next(); } else if ch == '"' { in_s = false; }
            } else if in_r {
                if ch == '"' { in_r = false; }
            } else if !prev_id && ch == 'r' && it.peek() == Some(&'"') {
                let _ = it.next();
                in_r = true;
                prev_id = false;
            } else if ch == '"' {
                in_s = true;
                prev_id = false;
            } else if matches!(ch, '\n' | ';' | '{' | '}') {
                inspect_part_stmt(stmt.trim(), &mut is_solid, &mut ports);
                stmt.clear();
                prev_id = false;
            } else {
                prev_id = is_ident_char(ch);
                stmt.push(ch);
            }
        }
        inspect_part_stmt(stmt.trim(), &mut is_solid, &mut ports);
    }
    let tag = if is_solid { "[solid]" } else { "[spec]" };
    if ports.is_empty() { format!(" {tag}") } else { format!(" {tag} ports: {}", ports.join(", ")) }
}

fn inspect_part_stmt(stmt: &str, is_solid: &mut bool, ports: &mut Vec<String>) {
    if stmt.starts_with("join ") || stmt.strip_prefix("body").is_some_and(|r| r.trim_start().starts_with('=')) {
        *is_solid = true;
    } else if let Some((pn, pt)) = stmt.strip_prefix("port ").and_then(|r| r.split_once(':')) {
        let ptype: String = pt.trim().chars().take_while(|c| is_ident_char(*c) || *c == '.').collect();
        let entry = format!("{}:{ptype}", pn.trim());
        if !pn.trim().is_empty() && !ptype.is_empty() && !ports.contains(&entry) {
            ports.push(entry);
        }
    }
}

fn format_entry(
    module_path: &str,
    kind: &str,
    name: &str,
    raw_header: &str,
    body: Option<&str>,
) -> String {
    let normalized = strip_trailing_commas_in_parens(&collapse_ws(raw_header));
    let tail = match kind {
        "fn" => strip_fn_contracts(&normalized),
        "enum" => body
            .map(extract_enum_variants)
            .filter(|v| !v.is_empty())
            .map_or_else(
                || normalized.clone(),
                |variants| format!("{normalized} {{{}}}", variants.join(", ")),
            ),
        "part" => format!("{normalized}{}", part_metadata_suffix(module_path, name, body)),
        _ => normalized,
    };
    format!("{module_path}.{tail}")
}

pub fn scan_module_sigs(
    module_path: &str,
    path: &str,
    src: &str,
) -> Result<Vec<SigEntry>, ArcDevError> {
    let mut entries = Vec::new();
    let mut scanner = Scanner::new(src);

    while scanner.peek().is_some() {
        scanner.skip_ws_and_comments();
        let Some(ch) = scanner.peek() else {
            break;
        };
        if ch == '"' {
            scanner.skip_string(path)?;
            continue;
        }
        if ch == '{' {
            let _ = scanner.skip_braced_block(path)?;
            continue;
        }
        if !ch.is_ascii_alphabetic() && ch != '_' {
            let _ = scanner.bump();
            continue;
        }
        let kw_line = scanner.line;
        let Some(ident) = scanner.read_ident() else {
            let _ = scanner.bump();
            continue;
        };
        if ident == "r" && scanner.peek() == Some('"') {
            scanner.skip_raw_string_from_quote(path)?;
            continue;
        }
        if ident != "pub" {
            continue;
        }

        scanner.skip_ws_and_comments();
        let kind_line = scanner.line;
        let Some(kind) = scanner.read_ident() else {
            return Err(ArcDevError::MalformedPubDecl {
                path: path.to_owned(),
                line: kw_line,
                detail: "expected declaration keyword after 'pub'".to_owned(),
            });
        };
        if !VALID_KINDS.contains(&kind) {
            return Err(ArcDevError::MalformedPubDecl {
                path: path.to_owned(),
                line: kind_line,
                detail: format!("unrecognized pub declaration kind '{kind}'"),
            });
        }

        scanner.skip_ws_and_comments();
        let header_start = scanner.pos;
        let name_line = scanner.line;
        let Some(name) = scanner.read_ident() else {
            return Err(ArcDevError::MalformedPubDecl {
                path: path.to_owned(),
                line: name_line,
                detail: format!("expected name after 'pub {kind}'"),
            });
        };

        let allow_no_brace = kind == "type";
        let has_brace = scanner.read_header(path, allow_no_brace)?;
        let raw_header = scanner.slice(header_start, scanner.pos);

        if kind == "type" && !raw_header.contains('=') {
            return Err(ArcDevError::MalformedPubDecl {
                path: path.to_owned(),
                line: name_line,
                detail: format!("pub type '{name}' is missing '='"),
            });
        }
        if kind == "fn" && !raw_header.contains('(') {
            return Err(ArcDevError::MalformedPubDecl {
                path: path.to_owned(),
                line: name_line,
                detail: format!("pub {kind} '{name}' is missing parameter list '('"),
            });
        }

        let body_slice = if has_brace {
            let b_start = scanner.skip_braced_block(path)?;
            Some(scanner.slice(b_start, scanner.pos))
        } else {
            None
        };

        entries.push(SigEntry {
            module_path: module_path.to_owned(),
            kind: kind.to_owned(),
            name: name.to_owned(),
            line: format_entry(module_path, kind, name, raw_header, body_slice),
        });
    }

    Ok(entries)
}

fn should_scan_arcl(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    name.ends_with(".arcl")
        && name != "package.arcl"
        && name != "workspace.arcl"
        && !name.ends_with("_tests.arcl")
}

fn module_path_for_file(base_prefix: &str, base_dir: &Path, file: &Path) -> String {
    let rel = file.strip_prefix(base_dir).unwrap_or(file);
    let mut parts: Vec<String> = base_prefix.split('.').map(str::to_owned).collect();
    let components: Vec<String> = rel
        .components()
        .filter_map(|c| c.as_os_str().to_str().map(str::to_owned))
        .collect();
    if let Some((last, dirs)) = components.split_last() {
        for dir in dirs {
            parts.push(dir.clone());
        }
        let stem = last.strip_suffix(".arcl").unwrap_or(last);
        let collapse = dirs.is_empty() && parts.last().map(String::as_str) == Some(stem);
        if !collapse {
            parts.push(stem.to_owned());
        }
    }
    parts.join(".")
}

fn scan_dir_entries(
    root: &Path,
    base_dir: &Path,
    prefix: &str,
    entries: &mut Vec<SigEntry>,
) -> Result<(), ArcDevError> {
    let mut files: Vec<PathBuf> = Vec::new();
    collect_files(base_dir, &should_scan_arcl, &mut files)?;
    for file in files {
        let mod_path = module_path_for_file(prefix, base_dir, &file);
        let src = read_text(&file)?;
        let rel = rel_display(root, &file);
        entries.extend(scan_module_sigs(&mod_path, &rel, &src)?);
    }
    Ok(())
}

fn scan_flat_entries(
    root: &Path,
    base_dir: &Path,
    prefix: &str,
    entries: &mut Vec<SigEntry>,
) -> Result<(), ArcDevError> {
    let mut files: Vec<PathBuf> = Vec::new();
    collect_files(base_dir, &should_scan_arcl, &mut files)?;
    for file in files {
        let src = read_text(&file)?;
        let rel = rel_display(root, &file);
        entries.extend(scan_module_sigs(prefix, &rel, &src)?);
    }
    Ok(())
}

pub fn generate_sig(target: SigTarget, root: &Path) -> Result<String, ArcDevError> {
    let mut entries: Vec<SigEntry> = Vec::new();
    match target {
        SigTarget::Std => {
            let std_dir = root.join("std");
            if !std_dir.is_dir() {
                return Err(ArcDevError::MissingDir {
                    path: std_dir.display().to_string(),
                });
            }
            scan_dir_entries(root, &std_dir, "std", &mut entries)?;
        }
        SigTarget::Pkg => {
            let pkg_root = root.join("std").join("norms");
            for pkg_name in PKG_NAMES {
                let pkg_dir = pkg_root.join(pkg_name);
                if pkg_dir.is_dir() {
                    let prefix = format!("pkg.{pkg_name}");
                    scan_dir_entries(root, &pkg_dir, &prefix, &mut entries)?;
                }
            }
        }
        SigTarget::Kits => {
            let kits_root = root.join("std").join("kits");
            if !kits_root.is_dir() {
                return Err(ArcDevError::MissingDir {
                    path: kits_root.display().to_string(),
                });
            }
            let dir_iter = std::fs::read_dir(&kits_root).map_err(|source| ArcDevError::Io {
                path: kits_root.display().to_string(),
                source,
            })?;
            let mut kit_dirs: Vec<PathBuf> = Vec::new();
            for item in dir_iter {
                let item = item.map_err(|source| ArcDevError::Io {
                    path: kits_root.display().to_string(),
                    source,
                })?;
                let path = item.path();
                if path.is_dir() {
                    kit_dirs.push(path);
                }
            }
            kit_dirs.sort();
            for kit_dir in kit_dirs {
                if let Some(kit_name) = kit_dir.file_name().and_then(|n| n.to_str()) {
                    let prefix = format!("kits.{kit_name}");
                    scan_flat_entries(root, &kit_dir, &prefix, &mut entries)?;
                }
            }
        }
    }

    let mut out = format!(
        "# arc-dev gen-sig {} ({} symbols) @generated\n# query: rg -i 'WORD' skills/arc/{}.sig\n",
        target.as_str(),
        entries.len(),
        target.as_str(),
    );
    for entry in entries {
        out.push_str(&entry.line);
        out.push('\n');
    }
    Ok(out)
}
