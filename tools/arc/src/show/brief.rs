use std::collections::HashMap;
use std::ffi::OsStr;
use std::path::Path;

pub(crate) const BUDGET: usize = 4 * 1024;
#[cfg_attr(not(test), expect(dead_code, reason = "agent CLI cap helper"))]
pub(crate) const AGENT_OUTPUT_CAP: usize = 1_500;
const TAIL: usize = 640;
const LINE: usize = 400;
const ALIKE: usize = 3;
const MARK: usize = 160;

pub(crate) struct Brief {
    pub(crate) text: String,
    pub(crate) told: Option<String>,
}

pub(crate) fn brief(whole: String, verb: &str) -> Brief {
    let env_scratch = std::env::var_os("ARC_SCRATCH_DIR");
    brief_in(whole, verb, Path::new("."), env_scratch.as_deref())
}

pub(crate) fn brief_in(
    whole: String,
    verb: &str,
    base: &Path,
    env_scratch: Option<&OsStr>,
) -> Brief {
    if whole.len() <= BUDGET {
        return Brief {
            text: whole,
            told: None,
        };
    }
    let kept = crate::show::owed::keep_in(&whole, verb, base, env_scratch);
    let (lines, folded) = fold(&whole);
    let (text, shown) = fit(&lines, kept.as_deref());
    let total = whole.lines().count();
    let place = kept.map_or_else(
        || "the rest was not kept; run it again with --full".to_owned(),
        |path| {
            let filter = if verb == "read" {
                "narrow with `--like WORD`, `--lines A:B`, `--compact`, or `--fields KEYS`, or "
            } else {
                ""
            };
            format!(
                "all of it is in {path}: {filter}`rg -n WORD {path}` finds a line, --full prints it all"
            )
        },
    );
    let alike = if folded == 0 {
        String::new()
    } else {
        format!(", {folded} lines like the ones shown are counted, not shown")
    };
    let told = format!(
        "[arc: a short answer, {} of {} bytes and {shown} of {total} lines{alike}; {place}]\n",
        text.len(),
        whole.len()
    );
    Brief {
        text,
        told: Some(told),
    }
}

fn indent(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

fn shape(line: &str) -> String {
    let words = line.split_whitespace().map(|word| {
        let loose = word.chars().any(|c| c.is_ascii_digit())
            || word.starts_with(['`', '"', '\'', '⌀', '['])
            || word
                .trim_end_matches([':', ',', ';', '.'])
                .contains(['.', '/']);
        if loose { "*" } else { word }
    });
    words.collect::<Vec<_>>().join(" ")
}

fn blank(line: &str) -> bool {
    line.trim().is_empty()
}

fn fold(whole: &str) -> (Vec<String>, usize) {
    let lines: Vec<&str> = whole.lines().collect();
    let mut out = Vec::new();
    let folded = level(&lines, &mut out);
    (out.into_iter().flatten().collect(), folded)
}

fn level(lines: &[&str], out: &mut Vec<Option<String>>) -> usize {
    let mut seen: HashMap<String, usize> = HashMap::new();
    let mut marks: Vec<(usize, String, usize)> = Vec::new();
    let mut folded = 0;
    let mut at = 0;
    while let Some(head) = lines.get(at) {
        let mut end = at + 1;
        while lines
            .get(end)
            .is_some_and(|line| !blank(head) && !blank(line) && indent(line) > indent(head))
        {
            end += 1;
        }
        let key = format!("{} {}", indent(head), shape(head));
        let count = seen.entry(key.clone()).or_default();
        *count += 1;
        if blank(head) || *count <= ALIKE {
            out.push(Some(clip(head)));
            folded += level(lines.get(at + 1..end).unwrap_or_default(), out);
            if *count == ALIKE {
                marks.push((out.len(), key, indent(head)));
                out.push(None);
            }
        } else {
            folded += end - at;
        }
        at = end;
    }
    for (slot, key, pad) in marks {
        let more = seen.get(&key).map_or(0, |n| n.saturating_sub(ALIKE));
        if more > 0
            && let Some(row) = out.get_mut(slot)
        {
            *row = Some(format!(
                "{}... and {more} more like the one above",
                " ".repeat(pad)
            ));
        }
    }
    folded
}

fn clip(line: &str) -> String {
    if line.len() <= LINE {
        return line.to_owned();
    }
    let mut end = LINE;
    while !line.is_char_boundary(end) {
        end -= 1;
    }
    let rest = line.len() - end;
    format!("{} ...(+{rest} bytes)", line.get(..end).unwrap_or(line))
}

fn fit(lines: &[String], kept: Option<&str>) -> (String, usize) {
    let size = |line: &String| line.len() + 1;
    let mut tail_from = lines.len();
    let mut tail = 0;
    while tail_from > 0 {
        let Some(line) = lines.get(tail_from - 1) else {
            break;
        };
        if tail + size(line) > TAIL {
            break;
        }
        tail += size(line);
        tail_from -= 1;
    }
    let mut text = String::new();
    let mut shown = 0;
    let mut head_to = 0;
    for line in lines.iter().take(tail_from) {
        if text.len() + size(line) + tail + MARK > BUDGET {
            break;
        }
        text.push_str(line);
        text.push('\n');
        shown += 1;
        head_to += 1;
    }
    if head_to < tail_from {
        let left = (tail_from - head_to).to_string();
        text.push_str("... ");
        text.push_str(&left);
        text.push_str(" lines left out here");
        if let Some(path) = kept {
            text.push_str("; all of it is in ");
            text.push_str(path);
        }
        text.push('\n');
    }
    for line in lines.iter().skip(tail_from) {
        text.push_str(line);
        text.push('\n');
        shown += 1;
    }
    (text, shown)
}

#[cfg_attr(not(test), expect(dead_code, reason = "agent CLI cap helper"))]
pub(crate) fn cap_agent_output(text: &str, max_chars: usize) -> String {
    const MAX_FIX_LINES: usize = 3;
    fn is_error_summary_line(line: &str) -> bool {
        let trimmed = line.trim();
        let lower = trimmed.to_ascii_lowercase();
        lower.starts_with("error")
            || lower.starts_with("fail")
            || lower.starts_with("verdict:")
            || lower.starts_with("checks:")
            || lower.starts_with("result:")
            || trimmed.contains("[E0")
            || trimmed.contains("[W0")
            || lower.contains(" error:")
    }
    fn is_machine_fix_line(line: &str) -> bool {
        let lower = line.trim().to_ascii_lowercase();
        lower.starts_with("fix:")
            || lower.starts_with("try:")
            || lower.starts_with("suggestion:")
            || lower.contains("machinefix")
            || lower.contains("\"replacement\"")
    }
    fn take_chars(text: &str, max_chars: usize) -> String {
        text.chars().take(max_chars).collect()
    }
    let total = text.chars().count();
    if max_chars == 0 {
        return String::new();
    }
    if total <= max_chars {
        return text.to_owned();
    }
    let lines: Vec<&str> = text.lines().collect();
    let mut errors = Vec::new();
    let mut fixes = Vec::new();
    let mut seen_fix = 0usize;
    for (idx, line) in lines.iter().enumerate() {
        if is_machine_fix_line(line) {
            if seen_fix < MAX_FIX_LINES {
                fixes.push((idx, *line));
                seen_fix += 1;
            }
        } else if is_error_summary_line(line) {
            errors.push((idx, *line));
        }
    }
    let mut important = Vec::new();
    let mut chosen = std::collections::BTreeSet::new();
    for (idx, line) in errors {
        if chosen.insert(idx) {
            important.push((idx, line));
        }
    }
    for (idx, line) in fixes {
        if chosen.insert(idx) {
            important.push((idx, line));
        }
    }
    important.sort_by_key(|(idx, _)| *idx);
    let notice = format!("\n... [truncated: {total} chars -> cap {max_chars}]");
    let notice_len = notice.chars().count();
    if max_chars <= notice_len + 16 {
        return take_chars(text, max_chars);
    }
    let body_budget = max_chars.saturating_sub(notice_len);
    let mut tail_lines = String::new();
    for (_, line) in &important {
        let addition = if tail_lines.is_empty() {
            (*line).to_owned()
        } else {
            format!("\n{line}")
        };
        if tail_lines.chars().count() + addition.chars().count() <= body_budget / 2 {
            tail_lines.push_str(&addition);
        }
    }
    let sep = if tail_lines.is_empty() { 0 } else { 1 };
    let head_budget = body_budget
        .saturating_sub(tail_lines.chars().count())
        .saturating_sub(sep);
    let mut head = String::new();
    for (idx, line) in lines.iter().enumerate() {
        if chosen.contains(&idx) && !tail_lines.is_empty() {
            continue;
        }
        let add_len = if head.is_empty() {
            line.chars().count()
        } else {
            line.chars().count() + 1
        };
        if head.chars().count() + add_len > head_budget {
            break;
        }
        if !head.is_empty() {
            head.push('\n');
        }
        head.push_str(line);
    }
    let mut out = head;
    if !tail_lines.is_empty() {
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(&tail_lines);
    }
    out.push_str(&notice);
    if out.chars().count() > max_chars {
        take_chars(&out, max_chars)
    } else {
        out
    }
}

#[cfg(test)]
#[path = "brief.test.rs"]
mod tests;

#[cfg(test)]
mod cap_tests {
    use super::{AGENT_OUTPUT_CAP, cap_agent_output};

    #[test]
    fn cap_agent_output_keeps_head_errors_and_top_three_fixes() {
        let mut lines = vec!["summary: gearbox check run".to_owned()];
        for i in 0..80 {
            lines.push(format!("detail line {i} {}", "x".repeat(40)));
        }
        lines.push("error: [E0403] clash between housing and gear".to_owned());
        lines.push("fix: increase center distance by 2 mm".to_owned());
        lines.push("fix: shrink tooth addendum".to_owned());
        lines.push("fix: shift axial mount".to_owned());
        lines.push("fix: fourth fix should be dropped".to_owned());
        let text = lines.join("\n");
        let capped = cap_agent_output(&text, AGENT_OUTPUT_CAP);
        assert!(capped.chars().count() <= AGENT_OUTPUT_CAP);
        assert!(capped.contains("summary: gearbox check run"));
        assert!(capped.contains("[E0403] clash"));
        assert!(capped.contains("fix: increase center distance"));
        assert!(capped.contains("fix: shrink tooth addendum"));
        assert!(capped.contains("fix: shift axial mount"));
        assert!(!capped.contains("fourth fix should be dropped"));
        assert!(capped.contains("truncated:"));
    }

    #[test]
    fn cap_agent_output_is_noop_within_limit_and_utf8_safe() {
        let short = "ok: 3 checks passed";
        assert_eq!(cap_agent_output(short, AGENT_OUTPUT_CAP), short);
        let unicode = "đường kính 42 mm ".repeat(120);
        let capped = cap_agent_output(&unicode, 120);
        assert!(capped.chars().count() <= 120);
        assert_eq!(cap_agent_output(&unicode, 0), "");
    }
}
