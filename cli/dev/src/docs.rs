use std::collections::BTreeSet;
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

fn is_arcl(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()) == Some("arcl")
}

fn expand_std_pattern(pattern: &str, out: &mut BTreeSet<String>) {
    if let (Some(open), Some(close)) = (pattern.find('{'), pattern.find('}'))
        && close > open
    {
        let prefix = pattern.get(..open).unwrap_or("");
        let inside = pattern.get(open.saturating_add(1)..close).unwrap_or("");
        let suffix = pattern.get(close.saturating_add(1)..).unwrap_or("");
        for item in inside.split(',') {
            let trimmed = item.trim();
            if !trimmed.is_empty() {
                out.insert(format!("{prefix}{trimmed}{suffix}"));
            }
        }
    } else {
        out.insert(pattern.to_owned());
    }
}

fn collect_std_refs(text: &str) -> BTreeSet<String> {
    let mut refs = BTreeSet::new();
    let mut cursor = text;
    while let Some(pos) = cursor.find("std/") {
        let slice = cursor.get(pos..).unwrap_or("");
        let end = slice
            .find(|c: char| {
                c.is_whitespace() || matches!(c, '`' | '"' | '\'' | ')' | '(' | ']' | '[' | '\\')
            })
            .unwrap_or(slice.len());
        let candidate = slice.get(..end).unwrap_or("").trim_end_matches([',', '.', ';', ':']);
        if candidate.ends_with(".arcl") {
            expand_std_pattern(candidate, &mut refs);
        }
        cursor = slice.get(end.max(1)..).unwrap_or("");
    }
    refs
}

fn extract_skill_page_names(skill_rs: &str) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    let Some(start) = skill_rs.find("pub const SKILL_PAGE_NAMES") else {
        return names;
    };
    let tail = skill_rs.get(start..).unwrap_or("");
    let Some(bracket_open) = tail.find("= [") else {
        return names;
    };
    let after = tail.get(bracket_open.saturating_add(3)..).unwrap_or("");
    let Some(bracket_close) = after.find(']') else {
        return names;
    };
    let body = after.get(..bracket_close).unwrap_or("");
    for part in body.split(',') {
        let trimmed = part.trim().trim_matches('"');
        if !trimmed.is_empty() {
            names.insert(trimmed.to_owned());
        }
    }
    names
}

fn extract_guide_rs_topics(guide_rs: &str) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    let Some(start) = guide_rs.find("pub fn guide_topic") else {
        return names;
    };
    let tail = guide_rs.get(start..).unwrap_or("");
    for line in tail.lines() {
        let trimmed = line.trim();
        if let Some((pat, _)) = trimmed.split_once("=>") {
            let name = pat.trim().trim_matches('"');
            if !name.is_empty() && name != "other" {
                names.insert(name.to_owned());
            }
        }
    }
    names
}

fn extract_page_std_slice(skill_rs: &str) -> &str {
    let Some(start) = skill_rs.find("const PAGE_STD:") else {
        return "";
    };
    let tail = skill_rs.get(start..).unwrap_or("");
    tail.split(");").next().unwrap_or(tail)
}

fn extract_guide_commands(skill_md: &str) -> Vec<(usize, String)> {
    let mut cmds = Vec::new();
    for (idx, line) in skill_md.lines().enumerate() {
        let mut cursor = line;
        while let Some(pos) = cursor.find("arc guide ") {
            let after = cursor.get(pos.saturating_add(10)..).unwrap_or("");
            let tok_len = after
                .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '-'))
                .unwrap_or(after.len());
            let topic = after.get(..tok_len).unwrap_or("");
            if !topic.is_empty() && !topic.starts_with('<') {
                cmds.push((idx.saturating_add(1), topic.to_owned()));
            }
            cursor = after.get(tok_len.max(1)..).unwrap_or("");
        }
    }
    cmds
}

fn check_agent_surface_drift(root: &Path, violations: &mut Vec<DocViolation>) -> Result<(), ArcDevError> {
    let skill_rs_path = root.join("cli/arc/src/cmd/skill.rs");
    let skill_md_path = root.join("skills/arc/SKILL.md");
    let guide_rs_path = root.join("cli/arc/src/guide.rs");
    let std_dir = root.join("std");
    let std_sig_path = root.join("skills/arc/std.sig");

    if !skill_rs_path.is_file() || !skill_md_path.is_file() {
        return Ok(());
    }

    let skill_rs = read_text(&skill_rs_path)?;
    let skill_md = read_text(&skill_md_path)?;
    let mut valid_pages = extract_skill_page_names(&skill_rs);
    valid_pages.insert("list".to_owned());
    if guide_rs_path.is_file() {
        let guide_rs = read_text(&guide_rs_path)?;
        valid_pages.extend(extract_guide_rs_topics(&guide_rs));
    }

    for (line, topic) in extract_guide_commands(&skill_md) {
        if !valid_pages.contains(&topic) {
            violations.push(DocViolation {
                path: "skills/arc/SKILL.md".to_owned(),
                rule: "guide-drift-page",
                detail: format!("line {line} cites `arc guide {topic}`, missing from SKILL_PAGE_NAMES/guide.rs"),
            });
        }
    }

    if !std_dir.is_dir() {
        return Ok(());
    }
    let mut std_files = Vec::new();
    collect_files(&std_dir, &is_arcl, &mut std_files)?;
    let live_modules: BTreeSet<String> = std_files
        .iter()
        .map(|p| rel_display(root, p))
        .filter(|rel| !rel.starts_with("std/kits/") && !rel.ends_with("/package.arcl"))
        .collect();

    let listed_in_skill_rs = collect_std_refs(extract_page_std_slice(&skill_rs));
    for module in &live_modules {
        if !listed_in_skill_rs.contains(module) {
            violations.push(DocViolation {
                path: "cli/arc/src/cmd/skill.rs".to_owned(),
                rule: "guide-drift-std",
                detail: format!("live module '{module}' is missing from PAGE_STD"),
            });
        }
    }
    for listed in &listed_in_skill_rs {
        if !live_modules.contains(listed) {
            violations.push(DocViolation {
                path: "cli/arc/src/cmd/skill.rs".to_owned(),
                rule: "guide-drift-stale-std",
                detail: format!("PAGE_STD lists '{listed}' which does not exist in std/"),
            });
        }
    }

    if std_sig_path.is_file() {
        let std_sig = read_text(&std_sig_path)?;
        for module in &live_modules {
            let prefix = format!("{}.", module.trim_end_matches(".arcl").replace('/', "."));
            if !std_sig.contains(&prefix) {
                violations.push(DocViolation {
                    path: "skills/arc/std.sig".to_owned(),
                    rule: "guide-drift-sig",
                    detail: format!("live module '{module}' has no symbol entries in std.sig (run `just sig`)"),
                });
            }
        }
    }

    Ok(())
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

    check_agent_surface_drift(root, &mut violations)?;

    Ok(DocsReport {
        checked_files: files.len(),
        violations,
    })
}
