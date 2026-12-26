use std::collections::BTreeSet;

use super::{ExportFormat, ExportIssue, ExportProof, push_unique};

fn has_non_finite_token(text: &str) -> bool {
    let bytes = text.as_bytes();
    let mut i = 0_usize;
    let mut in_quote = false;
    while let Some(&b) = bytes.get(i) {
        if in_quote {
            if b == b'\'' {
                if bytes.get(i.saturating_add(1)) == Some(&b'\'') {
                    i = i.saturating_add(2);
                    continue;
                }
                in_quote = false;
            }
            i = i.saturating_add(1);
            continue;
        }
        if b == b'\'' {
            in_quote = true;
            i = i.saturating_add(1);
            continue;
        }
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            i = i.saturating_add(1);
            while let Some(&c) = bytes.get(i) {
                if c.is_ascii_alphanumeric() || c == b'_' {
                    i = i.saturating_add(1);
                } else {
                    break;
                }
            }
            if let Some(word) = text.get(start..i)
                && (word.eq_ignore_ascii_case("nan")
                    || word.eq_ignore_ascii_case("inf")
                    || word.eq_ignore_ascii_case("infinity"))
            {
                return true;
            }
            continue;
        }
        i = i.saturating_add(1);
    }
    false
}

fn split_step_statements(text: &str) -> Result<Vec<&str>, ExportIssue> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut start = 0_usize;
    let mut i = 0_usize;
    let mut in_quote = false;
    while let Some(&b) = bytes.get(i) {
        if in_quote {
            if b == b'\'' {
                if bytes.get(i.saturating_add(1)) == Some(&b'\'') {
                    i = i.saturating_add(2);
                    continue;
                }
                in_quote = false;
            }
            i = i.saturating_add(1);
            continue;
        }
        if b == b'\'' {
            in_quote = true;
            i = i.saturating_add(1);
            continue;
        }
        if b == b';' {
            if let Some(stmt) = text.get(start..i) {
                let trimmed = stmt.trim();
                if !trimmed.is_empty() {
                    out.push(trimmed);
                }
            }
            i = i.saturating_add(1);
            start = i;
            continue;
        }
        i = i.saturating_add(1);
    }
    if in_quote {
        return Err(ExportIssue::UnbalancedSection);
    }
    if let Some(tail) = text.get(start..)
        && !tail.trim().is_empty()
    {
        return Err(ExportIssue::InvalidTrailer);
    }
    Ok(out)
}

fn scan_entity_refs(body: &str, refs: &mut Vec<usize>, issues: &mut Vec<ExportIssue>) {
    let bytes = body.as_bytes();
    let mut i = 0_usize;
    let mut in_quote = false;
    while let Some(&b) = bytes.get(i) {
        if in_quote {
            if b == b'\'' {
                if bytes.get(i.saturating_add(1)) == Some(&b'\'') {
                    i = i.saturating_add(2);
                    continue;
                }
                in_quote = false;
            }
            i = i.saturating_add(1);
            continue;
        }
        if b == b'\'' {
            in_quote = true;
            i = i.saturating_add(1);
            continue;
        }
        if b == b'#' {
            let start = i.saturating_add(1);
            i = start;
            while bytes.get(i).is_some_and(u8::is_ascii_digit) {
                i = i.saturating_add(1);
            }
            let Some(digits) = body.get(start..i) else {
                push_unique(issues, ExportIssue::InvalidEntityId);
                continue;
            };
            match digits.parse::<usize>() {
                Ok(id) if id >= 1 => refs.push(id),
                _ => push_unique(issues, ExportIssue::InvalidEntityId),
            }
            continue;
        }
        i = i.saturating_add(1);
    }
}

fn parse_step_entity(
    stmt: &str,
    defined: &mut BTreeSet<usize>,
    refs: &mut Vec<usize>,
    issues: &mut Vec<ExportIssue>,
) {
    let Some(rest) = stmt.strip_prefix('#') else {
        push_unique(issues, ExportIssue::InvalidEntityId);
        return;
    };
    let digit_len = rest.bytes().take_while(u8::is_ascii_digit).count();
    let (Some(digits), Some(after)) = (rest.get(..digit_len), rest.get(digit_len..)) else {
        push_unique(issues, ExportIssue::InvalidEntityId);
        return;
    };
    let id = match digits.parse::<usize>() {
        Ok(id) if id >= 1 => id,
        _ => {
            push_unique(issues, ExportIssue::InvalidEntityId);
            return;
        }
    };
    let Some(body) = after.trim_start().strip_prefix('=') else {
        push_unique(issues, ExportIssue::InvalidEntityId);
        return;
    };
    let body = body.trim();
    if body.is_empty() {
        push_unique(issues, ExportIssue::InvalidEntityId);
        return;
    }
    if !defined.insert(id) {
        push_unique(issues, ExportIssue::DuplicateEntityId);
    }
    if has_non_finite_token(body) {
        push_unique(issues, ExportIssue::NonFiniteNumber);
    }
    scan_entity_refs(body, refs, issues);
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum StepState {
    Start,
    Header,
    Between,
    Data,
    AfterData,
    Done,
}

fn is_data_open(stmt: &str) -> bool {
    stmt == "DATA"
        || stmt
            .strip_prefix("DATA(")
            .is_some_and(|rest| rest.ends_with(')'))
}

#[must_use]
pub fn verify_step_bytes(bytes: &[u8]) -> ExportProof {
    let mut issues = Vec::new();
    let byte_len = bytes.len();
    if bytes.is_empty() {
        push_unique(&mut issues, ExportIssue::EmptyInput);
        return ExportProof {
            passed: false,
            format: ExportFormat::Step,
            byte_len,
            element_count: 0,
            issues,
        };
    }
    let Ok(text) = std::str::from_utf8(bytes) else {
        push_unique(&mut issues, ExportIssue::InvalidUtf8);
        return ExportProof {
            passed: false,
            format: ExportFormat::Step,
            byte_len,
            element_count: 0,
            issues,
        };
    };
    let trimmed = text.trim();
    if !trimmed.starts_with("ISO-10303-21;") {
        push_unique(&mut issues, ExportIssue::InvalidHeader);
    }
    if !trimmed.ends_with("END-ISO-10303-21;") {
        push_unique(&mut issues, ExportIssue::InvalidTrailer);
    }
    let statements = match split_step_statements(trimmed) {
        Ok(list) => list,
        Err(issue) => {
            push_unique(&mut issues, issue);
            return ExportProof {
                passed: false,
                format: ExportFormat::Step,
                byte_len,
                element_count: 0,
                issues,
            };
        }
    };

    let mut state = StepState::Start;
    let mut saw_header = false;
    let mut saw_data = false;
    let mut defined = BTreeSet::new();
    let mut refs = Vec::new();

    for stmt in statements {
        match (state, stmt) {
            (StepState::Start, "ISO-10303-21") => state = StepState::Start,
            (StepState::Start, "HEADER") => {
                saw_header = true;
                state = StepState::Header;
            }
            (StepState::Header, "ENDSEC") => state = StepState::Between,
            (StepState::Header, _) => {
                if has_non_finite_token(stmt) {
                    push_unique(&mut issues, ExportIssue::NonFiniteNumber);
                }
            }
            (StepState::Between, s) if is_data_open(s) => {
                saw_data = true;
                state = StepState::Data;
            }
            (StepState::Data, "ENDSEC") => state = StepState::AfterData,
            (StepState::Data, _) => parse_step_entity(stmt, &mut defined, &mut refs, &mut issues),
            (StepState::AfterData, "END-ISO-10303-21") => state = StepState::Done,
            _ => push_unique(&mut issues, ExportIssue::UnbalancedSection),
        }
    }

    if !saw_header || !saw_data {
        push_unique(&mut issues, ExportIssue::MissingSection);
    }
    if state != StepState::Done {
        push_unique(&mut issues, ExportIssue::UnbalancedSection);
    }
    if defined.is_empty() {
        push_unique(&mut issues, ExportIssue::ZeroEntities);
    }
    for id in refs {
        if !defined.contains(&id) {
            push_unique(&mut issues, ExportIssue::DanglingEntityRef);
        }
    }

    ExportProof {
        passed: issues.is_empty(),
        format: ExportFormat::Step,
        byte_len,
        element_count: defined.len(),
        issues,
    }
}
