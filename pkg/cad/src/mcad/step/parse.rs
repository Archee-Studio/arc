use std::collections::BTreeMap;

use crate::mcad::error::StepError;
use crate::mcad::step::model::{StepDocument, StepEntity, StepHeader};

pub(crate) fn split_statements(section: &str) -> Result<Vec<String>, StepError> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut in_string = false;
    let mut chars = section.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\'' {
            current.push(ch);
            if in_string {
                if chars.peek().copied() == Some('\'') {
                    if let Some(esc) = chars.next() {
                        current.push(esc);
                    }
                } else {
                    in_string = false;
                }
            } else {
                in_string = true;
            }
        } else if ch == ';' && !in_string {
            let trimmed = current.trim();
            if !trimmed.is_empty() {
                out.push(trimmed.to_owned());
            }
            current.clear();
        } else {
            current.push(ch);
        }
    }
    if in_string {
        return Err(StepError::MalformedStep { reason: "unterminated string literal".to_owned() });
    }
    if !current.trim().is_empty() {
        return Err(StepError::MalformedStep { reason: "missing trailing semicolon".to_owned() });
    }
    Ok(out)
}

pub(crate) fn split_top_level_csv(s: &str) -> Result<Vec<String>, StepError> {
    let mut parts = Vec::new();
    let mut cur = String::new();
    let mut depth = 0_usize;
    let mut in_string = false;
    let mut chars = s.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\'' {
            cur.push(ch);
            if in_string {
                if chars.peek().copied() == Some('\'') {
                    if let Some(esc) = chars.next() {
                        cur.push(esc);
                    }
                } else {
                    in_string = false;
                }
            } else {
                in_string = true;
            }
        } else if !in_string {
            match ch {
                '(' => {
                    depth = depth
                        .checked_add(1)
                        .ok_or(StepError::IntegerOverflow { context: "step.paren_depth" })?;
                    cur.push(ch);
                }
                ')' => {
                    depth = depth
                        .checked_sub(1)
                        .ok_or(StepError::MalformedStep { reason: "unmatched ')'".to_owned() })?;
                    cur.push(ch);
                }
                ',' if depth == 0 => {
                    parts.push(cur.trim().to_owned());
                    cur.clear();
                }
                _ => cur.push(ch),
            }
        } else {
            cur.push(ch);
        }
    }
    if in_string {
        return Err(StepError::MalformedStep { reason: "unterminated string in args".to_owned() });
    }
    if depth != 0 {
        return Err(StepError::MalformedStep { reason: "unclosed '(' in args".to_owned() });
    }
    let trimmed = cur.trim();
    if !trimmed.is_empty() {
        parts.push(trimmed.to_owned());
    }
    Ok(parts)
}

pub(crate) fn unquote_step_str(raw: &str) -> Option<String> {
    let t = raw.trim();
    let inner = t.strip_prefix('\'')?.strip_suffix('\'')?;
    Some(inner.replace("''", "'"))
}

pub(crate) fn strip_parens(raw: &str) -> Option<&str> {
    let t = raw.trim();
    t.strip_prefix('(')?.strip_suffix(')')
}

pub(crate) fn parse_entity_ref(raw: &str) -> Option<u64> {
    let digits = raw.trim().strip_prefix('#')?;
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse::<u64>().ok()
}

const COMPLEX_INSTANCE: &str = "COMPLEX_INSTANCE";

fn parse_name_and_args(stmt: &str) -> Result<(String, String), StepError> {
    if let Some(parts) = strip_parens(stmt) {
        return Ok((COMPLEX_INSTANCE.to_owned(), parts.trim().to_owned()));
    }
    let open = stmt
        .find('(')
        .ok_or_else(|| StepError::MalformedStep { reason: format!("missing '(' in {stmt}") })?;
    let name = stmt
        .get(..open)
        .ok_or_else(|| StepError::MalformedStep { reason: "invalid entity name slice".to_owned() })?
        .trim()
        .to_ascii_uppercase();
    if name.is_empty() {
        return Err(StepError::MalformedStep { reason: "empty entity name".to_owned() });
    }
    let rest = stmt
        .get(open..)
        .ok_or_else(|| StepError::MalformedStep { reason: "invalid entity args slice".to_owned() })?
        .trim();
    let args = strip_parens(rest)
        .ok_or_else(|| StepError::MalformedStep { reason: format!("missing ')' in {stmt}") })?;
    Ok((name, args.to_owned()))
}

fn parse_header(section: &str) -> Result<StepHeader, StepError> {
    let mut header = StepHeader {
        descriptions: Vec::new(),
        file_name: String::new(),
        timestamp: String::new(),
        author: String::new(),
        organization: String::new(),
        preprocessor_version: String::new(),
        originating_system: String::new(),
        authorization: String::new(),
        schema: String::new(),
    };
    for stmt in split_statements(section)? {
        let (name, args) = parse_name_and_args(&stmt)?;
        let fields = split_top_level_csv(&args)?;
        match name.as_str() {
            "FILE_DESCRIPTION" => {
                if let Some(desc_list) = fields.first().and_then(|s| strip_parens(s)) {
                    for item in split_top_level_csv(desc_list)? {
                        if let Some(val) = unquote_step_str(&item) {
                            header.descriptions.push(val);
                        }
                    }
                }
            }
            "FILE_NAME" => {
                header.file_name = fields.first().and_then(|s| unquote_step_str(s)).unwrap_or_default();
                header.timestamp = fields.get(1).and_then(|s| unquote_step_str(s)).unwrap_or_default();
                header.author = fields.get(2).cloned().unwrap_or_default();
                header.organization = fields.get(3).cloned().unwrap_or_default();
                header.preprocessor_version = fields.get(4).and_then(|s| unquote_step_str(s)).unwrap_or_default();
                header.originating_system = fields.get(5).and_then(|s| unquote_step_str(s)).unwrap_or_default();
                header.authorization = fields.get(6).and_then(|s| unquote_step_str(s)).unwrap_or_default();
            }
            "FILE_SCHEMA" => {
                if let Some(first) = fields.first().and_then(|s| strip_parens(s)) {
                    let schemas = split_top_level_csv(first)?;
                    if let Some(s) = schemas.first().and_then(|item| unquote_step_str(item)) {
                        header.schema = s;
                    }
                }
            }
            _ => {}
        }
    }
    Ok(header)
}

fn parse_data(section: &str) -> Result<BTreeMap<u64, StepEntity>, StepError> {
    let mut entities = BTreeMap::new();
    for stmt in split_statements(section)? {
        let after_hash = stmt
            .strip_prefix('#')
            .ok_or_else(|| StepError::MalformedStep { reason: format!("expected '#id' in {stmt}") })?;
        let eq_pos = after_hash
            .find('=')
            .ok_or_else(|| StepError::MalformedStep { reason: format!("missing '=' in {stmt}") })?;
        let id_str = after_hash
            .get(..eq_pos)
            .ok_or_else(|| StepError::MalformedStep { reason: "invalid id slice".to_owned() })?
            .trim();
        let id = id_str
            .parse::<u64>()
            .map_err(|err| StepError::MalformedStep { reason: format!("invalid id '{id_str}': {err}") })?;
        if id == 0 {
            return Err(StepError::MalformedStep { reason: "entity id #0 is invalid".to_owned() });
        }
        let rhs = after_hash
            .get(eq_pos.saturating_add(1)..)
            .ok_or_else(|| StepError::MalformedStep { reason: "missing entity body".to_owned() })?
            .trim();
        let (name, args) = parse_name_and_args(rhs)?;
        if entities.contains_key(&id) {
            return Err(StepError::DuplicateStepEntity { id });
        }
        let _ = entities.insert(id, StepEntity { id, name, args });
    }
    Ok(entities)
}

pub fn parse_step(input: &str) -> Result<StepDocument, StepError> {
    let trimmed = input.trim();
    let after_start = trimmed
        .strip_prefix("ISO-10303-21;")
        .ok_or_else(|| StepError::MalformedStep { reason: "missing ISO-10303-21; header".to_owned() })?;
    let body = after_start
        .strip_suffix("END-ISO-10303-21;")
        .ok_or_else(|| StepError::MalformedStep { reason: "missing END-ISO-10303-21; trailer".to_owned() })?;

    let header_marker = "HEADER;";
    let data_marker = "DATA;";
    let endsec = "ENDSEC;";

    let h_pos = body
        .find(header_marker)
        .ok_or_else(|| StepError::MalformedStep { reason: "missing HEADER; section".to_owned() })?;
    let h_rest = body
        .get(h_pos.saturating_add(header_marker.len())..)
        .ok_or_else(|| StepError::MalformedStep { reason: "truncated HEADER; section".to_owned() })?;
    let h_end = h_rest
        .find(endsec)
        .ok_or_else(|| StepError::MalformedStep { reason: "missing HEADER ENDSEC;".to_owned() })?;
    let header_text = h_rest
        .get(..h_end)
        .ok_or_else(|| StepError::MalformedStep { reason: "invalid HEADER slice".to_owned() })?;
    let after_header = h_rest
        .get(h_end.saturating_add(endsec.len())..)
        .ok_or_else(|| StepError::MalformedStep { reason: "truncated after HEADER".to_owned() })?;

    let d_pos = after_header
        .find(data_marker)
        .ok_or_else(|| StepError::MalformedStep { reason: "missing DATA; section".to_owned() })?;
    let d_rest = after_header
        .get(d_pos.saturating_add(data_marker.len())..)
        .ok_or_else(|| StepError::MalformedStep { reason: "truncated DATA; section".to_owned() })?;
    let d_end = d_rest
        .rfind(endsec)
        .ok_or_else(|| StepError::MalformedStep { reason: "missing DATA ENDSEC;".to_owned() })?;
    let data_text = d_rest
        .get(..d_end)
        .ok_or_else(|| StepError::MalformedStep { reason: "invalid DATA slice".to_owned() })?;

    let header = parse_header(header_text)?;
    let entities = parse_data(data_text)?;
    Ok(StepDocument { header, entities })
}
