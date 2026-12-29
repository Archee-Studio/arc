use std::collections::{BTreeMap, BTreeSet};

use crate::bim::error::BimError;
use crate::bim::guid::validate_ifc_guid;
use crate::bim::ifc_emit::IFC_SCHEMA_VERSION;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IfcLooksReport {
    pub schema: String,
    pub entity_count: usize,
    pub counts_by_type: BTreeMap<String, usize>,
    pub storey_names: Vec<String>,
    pub guids: Vec<String>,
    pub ref_edge_count: usize,
}

fn is_guid_entity(name: &str) -> bool {
    matches!(
        name,
        "IFCPROJECT"
            | "IFCSITE"
            | "IFCBUILDING"
            | "IFCBUILDINGSTOREY"
            | "IFCCOLUMN"
            | "IFCBEAM"
            | "IFCMEMBER"
            | "IFCSLAB"
            | "IFCFOOTING"
            | "IFCPIPESEGMENT"
    )
}

fn malformed(detail: impl Into<String>) -> BimError {
    BimError::MalformedIfc { detail: detail.into() }
}

fn extract_schema(header: &str) -> Result<String, BimError> {
    let marker = "FILE_SCHEMA(";
    let pos = header
        .find(marker)
        .ok_or_else(|| malformed("missing FILE_SCHEMA in HEADER"))?;
    let rest = header
        .get(pos + marker.len()..)
        .ok_or_else(|| malformed("truncated FILE_SCHEMA"))?;
    let start_q = rest
        .find('\'')
        .ok_or_else(|| malformed("missing quote in FILE_SCHEMA"))?;
    let after_q = rest
        .get(start_q + 1..)
        .ok_or_else(|| malformed("truncated FILE_SCHEMA quote"))?;
    let end_q = after_q
        .find('\'')
        .ok_or_else(|| malformed("unterminated quote in FILE_SCHEMA"))?;
    let schema = after_q
        .get(..end_q)
        .ok_or_else(|| malformed("invalid FILE_SCHEMA slice"))?;
    Ok(schema.to_owned())
}

fn parse_entity_line(line: &str) -> Result<(u64, String, String), BimError> {
    let trimmed = line.trim();
    let without_hash = trimmed
        .strip_prefix('#')
        .ok_or_else(|| malformed(format!("expected '#' at start of entity line: {trimmed}")))?;
    let (id_str, rest) = without_hash
        .split_once('=')
        .ok_or_else(|| malformed(format!("missing '=' in entity line: {trimmed}")))?;
    let id = id_str
        .trim()
        .parse::<u64>()
        .map_err(|err| malformed(format!("invalid entity id '{id_str}': {err}")))?;
    if id == 0 {
        return Err(BimError::InvalidEntityId { id });
    }
    let rhs = rest.trim();
    let rhs_no_semi = rhs
        .strip_suffix(';')
        .ok_or_else(|| malformed(format!("missing ';' in entity #{id}")))?;
    let open_p = rhs_no_semi
        .find('(')
        .ok_or_else(|| malformed(format!("missing '(' in entity #{id}")))?;
    let close_p = rhs_no_semi
        .rfind(')')
        .ok_or_else(|| malformed(format!("missing ')' in entity #{id}")))?;
    if close_p < open_p {
        return Err(malformed(format!("inverted parens in entity #{id}")));
    }
    let name = rhs_no_semi
        .get(..open_p)
        .ok_or_else(|| malformed(format!("bad name slice in entity #{id}")))?
        .trim()
        .to_ascii_uppercase();
    if name.is_empty() {
        return Err(malformed(format!("empty entity name in #{id}")));
    }
    let args = rhs_no_semi
        .get(open_p + 1..close_p)
        .ok_or_else(|| malformed(format!("bad args slice in entity #{id}")))?;
    Ok((id, name, args.to_owned()))
}

fn split_top_level_args(args: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut depth = 0_usize;
    let mut in_str = false;
    let mut chars = args.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\'' {
            current.push(ch);
            if in_str {
                if chars.peek() == Some(&'\'') {
                    if let Some(esc) = chars.next() {
                        current.push(esc);
                    }
                } else {
                    in_str = false;
                }
            } else {
                in_str = true;
            }
        } else if !in_str && ch == '(' {
            depth += 1;
            current.push(ch);
        } else if !in_str && ch == ')' {
            depth = depth.saturating_sub(1);
            current.push(ch);
        } else if !in_str && depth == 0 && ch == ',' {
            parts.push(current.trim().to_owned());
            current.clear();
        } else {
            current.push(ch);
        }
    }
    if !current.trim().is_empty() {
        parts.push(current.trim().to_owned());
    }
    parts
}

fn unquote_step_str(token: &str) -> Option<String> {
    let inner = token.strip_prefix('\'')?.strip_suffix('\'')?;
    Some(inner.replace("''", "'"))
}

fn extract_refs_outside_strings(args: &str) -> Result<Vec<u64>, BimError> {
    let mut refs = Vec::new();
    let mut in_str = false;
    let mut chars = args.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\'' {
            if in_str {
                if chars.peek() == Some(&'\'') {
                    let _esc = chars.next();
                } else {
                    in_str = false;
                }
            } else {
                in_str = true;
            }
        } else if !in_str && ch == '#' {
            let mut digits = String::new();
            while let Some(&next) = chars.peek() {
                if next.is_ascii_digit() {
                    digits.push(next);
                    let _adv = chars.next();
                } else {
                    break;
                }
            }
            if digits.is_empty() {
                return Err(malformed("empty entity reference '#'"));
            }
            let target = digits
                .parse::<u64>()
                .map_err(|err| malformed(format!("invalid entity ref '#{digits}': {err}")))?;
            if target == 0 {
                return Err(BimError::InvalidEntityId { id: 0 });
            }
            refs.push(target);
        }
    }
    Ok(refs)
}

pub fn looks_ifc4(content: &str) -> Result<IfcLooksReport, BimError> {
    let trimmed = content.trim();
    if !trimmed.starts_with("ISO-10303-21;") {
        return Err(malformed("missing ISO-10303-21; header"));
    }
    if !trimmed.ends_with("END-ISO-10303-21;") {
        return Err(malformed("missing END-ISO-10303-21; trailer"));
    }
    let h_start = trimmed
        .find("HEADER;")
        .ok_or_else(|| malformed("missing HEADER; section"))?;
    let h_end_rel = trimmed
        .get(h_start..)
        .ok_or_else(|| malformed("bad HEADER offset"))?
        .find("ENDSEC;")
        .ok_or_else(|| malformed("missing ENDSEC; for HEADER"))?;
    let header = trimmed
        .get(h_start..h_start + h_end_rel)
        .ok_or_else(|| malformed("bad HEADER bounds"))?;
    let schema = extract_schema(header)?;
    if schema != IFC_SCHEMA_VERSION {
        return Err(BimError::InvalidSchema { schema });
    }

    let d_start_rel = trimmed
        .get(h_start + h_end_rel..)
        .ok_or_else(|| malformed("bad offset before DATA"))?
        .find("DATA;")
        .ok_or_else(|| malformed("missing DATA; section"))?;
    let d_start = h_start + h_end_rel + d_start_rel + "DATA;".len();
    let d_end_rel = trimmed
        .get(d_start..)
        .ok_or_else(|| malformed("bad DATA offset"))?
        .find("ENDSEC;")
        .ok_or_else(|| malformed("missing ENDSEC; for DATA"))?;
    let data = trimmed
        .get(d_start..d_start + d_end_rel)
        .ok_or_else(|| malformed("bad DATA bounds"))?;

    let mut entity_ids = BTreeSet::new();
    let mut counts_by_type = BTreeMap::new();
    let mut storey_names = Vec::new();
    let mut guids = Vec::new();
    let mut ref_edges: Vec<(u64, u64)> = Vec::new();

    for line in data.lines() {
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        let (id, name, args) = parse_entity_line(t)?;
        if !entity_ids.insert(id) {
            return Err(BimError::DuplicateEntityId { id });
        }
        let entry = counts_by_type.entry(name.clone()).or_insert(0_usize);
        *entry += 1;

        let parsed_args = split_top_level_args(&args);
        if is_guid_entity(&name)
            && let Some(first_tok) = parsed_args.first()
            && let Some(guid) = unquote_step_str(first_tok)
        {
            validate_ifc_guid(&guid)?;
            guids.push(guid);
        }
        if name == "IFCBUILDINGSTOREY"
            && let Some(name_tok) = parsed_args.get(2)
            && let Some(st_name) = unquote_step_str(name_tok)
        {
            storey_names.push(st_name);
        }
        for target in extract_refs_outside_strings(&args)? {
            ref_edges.push((id, target));
        }
    }

    if entity_ids.is_empty() {
        return Err(malformed("DATA section contains no entities"));
    }
    for &(from_id, target_id) in &ref_edges {
        if !entity_ids.contains(&target_id) {
            return Err(BimError::DanglingEntityRef { from_id, target_id });
        }
    }

    Ok(IfcLooksReport {
        schema,
        entity_count: entity_ids.len(),
        counts_by_type,
        storey_names,
        guids,
        ref_edge_count: ref_edges.len(),
    })
}
