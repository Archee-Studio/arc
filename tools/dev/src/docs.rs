use std::path::{Path, PathBuf};

use crate::{ArcDevError, collect_files, read_text, rel_display};

pub const MAX_DOC_BYTES: usize = 20_000;

const FORBIDDEN_ART_CHARS: &[char] = &[
    '┌', '┐', '└', '┘', '├', '┤', '┬', '┴', '┼', '─', '│', '▼', '▶',
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocViolation {
    pub path: String,
    pub rule: &'static str,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocsReport {
    pub checked_files: usize,
    pub violations: Vec<DocViolation>,
}

fn is_markdown(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()) == Some("md")
}

fn find_box_art(text: &str) -> Option<(usize, char)> {
    for (idx, line) in text.lines().enumerate() {
        if let Some(ch) = line.chars().find(|c| FORBIDDEN_ART_CHARS.contains(c)) {
            return Some((idx.saturating_add(1), ch));
        }
    }
    None
}

fn find_status_frontmatter(text: &str) -> Option<usize> {
    let mut lines = text.lines().enumerate();
    let (_, first) = lines.next()?;
    if first.trim() != "---" {
        return None;
    }
    for (idx, line) in lines {
        let trimmed = line.trim();
        if trimmed == "---" {
            return None;
        }
        if trimmed.starts_with("status:") {
            return Some(idx.saturating_add(1));
        }
    }
    None
}

fn find_status_column(text: &str) -> Option<usize> {
    for (idx, line) in text.lines().enumerate() {
        if line.contains("| Status |") {
            return Some(idx.saturating_add(1));
        }
    }
    None
}

fn fence_marker(trimmed: &str) -> Option<(u8, usize)> {
    let bytes = trimmed.as_bytes();
    let first = bytes.first().copied()?;
    if first != b'`' && first != b'~' {
        return None;
    }
    let count = bytes.iter().take_while(|&&b| b == first).count();
    (count >= 3).then_some((first, count))
}

fn strip_inline_code(line: &str) -> String {
    let bytes = line.as_bytes();
    let mut out = String::with_capacity(line.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes.get(i).copied() == Some(b'`') {
            let mut ticks = 0usize;
            while bytes.get(i.saturating_add(ticks)).copied() == Some(b'`') {
                ticks = ticks.saturating_add(1);
            }
            let start_after = i.saturating_add(ticks);
            let mut j = start_after;
            let mut closed_at: Option<usize> = None;
            while j < bytes.len() {
                if bytes.get(j).copied() == Some(b'`') {
                    let mut run = 0usize;
                    while bytes.get(j.saturating_add(run)).copied() == Some(b'`') {
                        run = run.saturating_add(1);
                    }
                    if run == ticks {
                        closed_at = Some(j.saturating_add(run));
                        break;
                    }
                    j = j.saturating_add(run);
                } else {
                    j = j.saturating_add(1);
                }
            }
            if let Some(end) = closed_at {
                i = end;
                continue;
            }
            for _ in 0..ticks {
                out.push('`');
            }
            i = start_after;
        } else {
            let rest = line.get(i..).unwrap_or("");
            if let Some(ch) = rest.chars().next() {
                out.push(ch);
                i = i.saturating_add(ch.len_utf8());
            } else {
                break;
            }
        }
    }
    out
}

pub(crate) fn extract_relative_links(text: &str) -> Vec<(usize, String)> {
    let mut links = Vec::new();
    let mut fence: Option<(u8, usize)> = None;

    for (idx, line) in text.lines().enumerate() {
        let trimmed = line.trim_start();
        if let Some((open_ch, open_len)) = fence {
            if let Some((ch, len)) = fence_marker(trimmed)
                && ch == open_ch
                && len >= open_len
                && trimmed.get(len..).is_some_and(|rest| rest.trim().is_empty())
            {
                fence = None;
            }
            continue;
        }
        if let Some(marker) = fence_marker(trimmed) {
            fence = Some(marker);
            continue;
        }
        let cleaned = strip_inline_code(line);
        let mut cursor = cleaned.as_str();
        while let Some(open) = cursor.find("](") {
            let after_open = cursor.get(open.saturating_add(2)..).unwrap_or("");
            let Some(close) = after_open.find(')') else {
                break;
            };
            let raw_target = after_open.get(..close).unwrap_or("").trim();
            let no_frag = raw_target.split('#').next().unwrap_or("");
            let no_query = no_frag.split('?').next().unwrap_or("");
            let target = no_query.split_whitespace().next().unwrap_or("").trim();
            if !target.is_empty()
                && !target.starts_with("http://")
                && !target.starts_with("https://")
                && !target.starts_with("mailto:")
                && !target.starts_with('/')
            {
                links.push((idx.saturating_add(1), target.to_owned()));
            }
            cursor = after_open.get(close.saturating_add(1)..).unwrap_or("");
        }
    }
    links
}

pub fn check_docs(root: &Path) -> Result<DocsReport, ArcDevError> {
    let docs_dir = root.join("docs");
    let skills_dir = root.join("skills").join("arc");

    let mut files: Vec<PathBuf> = Vec::new();
    if docs_dir.is_dir() {
        collect_files(&docs_dir, &is_markdown, &mut files)?;
    }
    if skills_dir.is_dir() {
        collect_files(&skills_dir, &is_markdown, &mut files)?;
    }

    let mut violations = Vec::new();
    for file in &files {
        let rel = rel_display(root, file);
        let in_docs = file.starts_with(&docs_dir);
        let text = read_text(file)?;
        let bytes = text.len();

        if bytes >= MAX_DOC_BYTES {
            violations.push(DocViolation {
                path: rel.clone(),
                rule: "max-size",
                detail: format!("{bytes} bytes (must be < {MAX_DOC_BYTES})"),
            });
        }
        if let Some((line, ch)) = find_box_art(&text) {
            violations.push(DocViolation {
                path: rel.clone(),
                rule: "no-box-art",
                detail: format!("line {line} contains '{ch}'"),
            });
        }
        if in_docs {
            if let Some(line) = find_status_column(&text) {
                violations.push(DocViolation {
                    path: rel.clone(),
                    rule: "no-status-column",
                    detail: format!("line {line} contains '| Status |'"),
                });
            }
            if let Some(line) = find_status_frontmatter(&text) {
                violations.push(DocViolation {
                    path: rel.clone(),
                    rule: "no-status-frontmatter",
                    detail: format!("line {line} has 'status:' in frontmatter"),
                });
            }
            if let Some(parent) = file.parent() {
                for (line, target) in extract_relative_links(&text) {
                    if !target.ends_with(".md") {
                        continue;
                    }
                    let resolved = parent.join(&target);
                    if !resolved.is_file() {
                        violations.push(DocViolation {
                            path: rel.clone(),
                            rule: "broken-link",
                            detail: format!("line {line} link '{target}' does not exist"),
                        });
                    }
                }
            }
        }
    }

    Ok(DocsReport {
        checked_files: files.len(),
        violations,
    })
}
