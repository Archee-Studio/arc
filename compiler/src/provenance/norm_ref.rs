use std::fmt;

use crate::provenance::error::ProvenanceError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum NormBody {
    Iso,
    Tcvn,
    Asme,
    Iec,
}

pub const FIRST_CLASS_BODIES: [NormBody; 4] = [
    NormBody::Iso,
    NormBody::Tcvn,
    NormBody::Asme,
    NormBody::Iec,
];

impl NormBody {
    #[must_use]
    pub fn parse(body: &str) -> Option<Self> {
        let trimmed = body.trim();
        if trimmed.eq_ignore_ascii_case("ISO")
            || trimmed.eq_ignore_ascii_case("ISO/TS")
            || trimmed.eq_ignore_ascii_case("ISO/TR")
        {
            Some(Self::Iso)
        } else if trimmed.eq_ignore_ascii_case("TCVN") || trimmed.eq_ignore_ascii_case("QCVN") {
            Some(Self::Tcvn)
        } else if trimmed.eq_ignore_ascii_case("ASME") {
            Some(Self::Asme)
        } else if trimmed.eq_ignore_ascii_case("IEC") {
            Some(Self::Iec)
        } else {
            None
        }
    }

    #[must_use]
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::Iso => "ISO",
            Self::Tcvn => "TCVN",
            Self::Asme => "ASME",
            Self::Iec => "IEC",
        }
    }

    #[must_use]
    pub const fn pack_path(&self) -> &'static str {
        match self {
            Self::Iso => "std/norms/iso",
            Self::Tcvn => "std/norms/tcvn",
            Self::Asme => "std/norms/asme",
            Self::Iec => "std/norms/iec",
        }
    }
}

impl fmt::Display for NormBody {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NormRef {
    pub body: String,
    pub code: String,
    pub edition: Option<String>,
    pub clause: Option<String>,
    pub source_digest: Option<[u8; 32]>,
}

impl NormRef {
    #[must_use]
    pub fn with_edition(mut self, edition: impl Into<String>) -> Self {
        self.edition = Some(edition.into());
        self
    }

    #[must_use]
    pub fn with_clause(mut self, clause: impl Into<String>) -> Self {
        self.clause = Some(clause.into());
        self
    }

    #[must_use]
    pub fn with_source_digest(mut self, digest: [u8; 32]) -> Self {
        self.source_digest = Some(digest);
        self
    }

    #[must_use]
    pub fn is_dated(&self) -> bool {
        self.edition.is_some()
    }

    #[must_use]
    pub fn known_body(&self) -> Option<NormBody> {
        NormBody::parse(&self.body)
    }

    #[must_use]
    pub fn is_first_class(&self) -> bool {
        self.known_body().is_some()
    }

    #[must_use]
    pub fn family_key(&self) -> (String, String) {
        (
            self.body.to_ascii_uppercase(),
            self.code.to_ascii_uppercase(),
        )
    }

    #[must_use]
    pub fn canonical_id(&self) -> String {
        self.to_string()
    }
}

impl fmt::Display for NormRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.body, self.code)?;
        if let Some(edition) = &self.edition {
            write!(f, ":{edition}")?;
        }
        if let Some(clause) = &self.clause {
            write!(f, "#{clause}")?;
        }
        Ok(())
    }
}

fn invalid(input: &str, reason: &str) -> ProvenanceError {
    ProvenanceError::InvalidNormRef {
        input: input.to_owned(),
        reason: reason.to_owned(),
    }
}

fn has_control(text: &str) -> bool {
    text.chars().any(char::is_control)
}

fn is_four_digit_year(text: &str) -> bool {
    if text.len() != 4 || !text.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    match text.parse::<u16>() {
        Ok(year) => (1800..=2199).contains(&year),
        Err(_parse_err) => false,
    }
}

fn is_valid_edition(text: &str) -> bool {
    let mut chars = text.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !first.is_ascii_digit() {
        return false;
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.')
}

fn split_body_and_rest(doc: &str, raw: &str) -> Result<(String, String), ProvenanceError> {
    if let Some((body, rest)) = doc.split_once(char::is_whitespace) {
        let body = body.trim();
        let rest = rest.trim();
        if body.is_empty() || rest.is_empty() {
            return Err(invalid(raw, "empty body or standard code"));
        }
        return Ok((body.to_owned(), rest.to_owned()));
    }

    let mut split_idx: Option<usize> = None;
    for (idx, ch) in doc.char_indices() {
        if ch == '-' {
            let next_start = idx.saturating_add(1);
            if let Some(after) = doc.get(next_start..)
                && after.chars().next().is_some_and(|c| c.is_ascii_digit())
            {
                split_idx = Some(idx);
                break;
            }
        }
    }

    let Some(pos) = split_idx else {
        return Err(invalid(
            raw,
            "missing separator between standard body and code",
        ));
    };

    let body = doc
        .get(..pos)
        .ok_or_else(|| invalid(raw, "invalid body boundary"))?
        .trim();
    let rest = doc
        .get(pos.saturating_add(1)..)
        .ok_or_else(|| invalid(raw, "invalid code boundary"))?
        .trim();
    if body.is_empty() || rest.is_empty() {
        return Err(invalid(raw, "empty body or standard code"));
    }
    Ok((body.to_owned(), rest.to_owned()))
}

fn split_code_and_edition(
    rest: &str,
    raw: &str,
) -> Result<(String, Option<String>), ProvenanceError> {
    if let Some((code_part, ed_part)) = rest.rsplit_once(':') {
        let code = code_part.trim();
        let edition = ed_part.trim();
        if code.is_empty() {
            return Err(invalid(raw, "empty standard code before edition"));
        }
        if !is_valid_edition(edition) {
            return Err(invalid(
                raw,
                "invalid edition token after ':'; expected <Standard>:<Year>#<Clause> (e.g. \"ISO 606:2015#20B-2\")",
            ));
        }
        return Ok((code.to_owned(), Some(edition.to_owned())));
    }

    if let Some((code_part, suffix)) = rest.rsplit_once('-') {
        let code = code_part.trim();
        let candidate = suffix.trim();
        if !code.is_empty() && is_four_digit_year(candidate) {
            return Ok((code.to_owned(), Some(candidate.to_owned())));
        }
    }

    Ok((rest.to_owned(), None))
}

const STANDARD_BODIES: [&str; 22] = [
    "AGMA", "ANSI", "API", "ARC", "ASME", "ASTM", "AWS", "BS", "DIN", "EN", "GB", "GB/T", "IEC",
    "IPC", "ISO", "JIS", "NASA", "NASA-STD", "QCVN", "SAE", "TCVN", "VDI",
];

#[must_use]
pub fn cites_standard(text: &str) -> bool {
    let first = text.split_whitespace().next().unwrap_or_default();
    STANDARD_BODIES.iter().any(|body| {
        let Some(head) = first.get(..body.len()) else {
            return false;
        };
        let tail = first.get(body.len()..).unwrap_or_default();
        head.eq_ignore_ascii_case(body)
            && (tail.is_empty()
                || tail.starts_with('/')
                || tail.strip_prefix('-').is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit())))
    })
}

pub fn parse_norm_ref(input: &str) -> Result<NormRef, ProvenanceError> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(invalid(input, "empty normative reference"));
    }
    if has_control(trimmed) {
        return Err(invalid(input, "contains control characters"));
    }

    let (doc_part, clause) = match trimmed.split_once('#') {
        Some((doc, frag)) => {
            if frag.contains('#') {
                return Err(invalid(input, "multiple '#' clause separators"));
            }
            let frag = frag.trim();
            if frag.is_empty() {
                return Err(invalid(input, "empty clause after '#'"));
            }
            if frag.chars().any(char::is_whitespace) {
                return Err(invalid(input, "clause contains whitespace"));
            }
            (doc.trim(), Some(frag.to_owned()))
        }
        None => (trimmed, None),
    };

    if doc_part.is_empty() {
        return Err(invalid(input, "empty document identifier"));
    }

    let (body, rest) = split_body_and_rest(doc_part, input)?;
    let (code, edition) = split_code_and_edition(&rest, input)?;
    if !code.bytes().any(|b| b.is_ascii_digit()) {
        return Err(invalid(
            input,
            "standard code must contain at least one numeric designation",
        ));
    }

    Ok(NormRef {
        body,
        code,
        edition,
        clause,
        source_digest: None,
    })
}
