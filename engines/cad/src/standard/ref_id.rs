use std::error::Error;
use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use super::infer::StandardId;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum StandardStatus {
    Active,
    Legacy,
    Superseded,
    Withdrawn,
}

impl StandardStatus {
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Legacy => "legacy",
            Self::Superseded => "superseded",
            Self::Withdrawn => "withdrawn",
        }
    }

    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "active" => Some(Self::Active),
            "legacy" => Some(Self::Legacy),
            "superseded" => Some(Self::Superseded),
            "withdrawn" => Some(Self::Withdrawn),
            _ => None,
        }
    }

    #[must_use]
    pub const fn is_active(self) -> bool {
        matches!(self, Self::Active)
    }

    #[must_use]
    pub const fn is_obsolete(self) -> bool {
        matches!(self, Self::Superseded | Self::Withdrawn)
    }
}

impl fmt::Display for StandardStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct StandardRef {
    pub body: StandardId,
    pub series: Option<String>,
    pub number: u32,
    pub part: Option<u16>,
    pub year: Option<u16>,
    pub clause: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StandardRefParseError {
    pub input: String,
    pub reason: &'static str,
}

impl fmt::Display for StandardRefParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "invalid standard reference \"{}\": {}",
            self.input, self.reason
        )
    }
}

impl Error for StandardRefParseError {}

fn err(input: &str, reason: &'static str) -> StandardRefParseError {
    StandardRefParseError {
        input: input.trim().to_owned(),
        reason,
    }
}

fn expand_two_digit_year(year: u16) -> u16 {
    if year < 100 {
        if year >= 30 { 1900 + year } else { 2000 + year }
    } else {
        year
    }
}

fn is_year_value(text: &str) -> bool {
    text.len() == 4
        && text.bytes().all(|b| b.is_ascii_digit())
        && text
            .parse::<u16>()
            .is_ok_and(|y| (1900..=2099).contains(&y))
}

fn is_short_year_value(text: &str, body: StandardId) -> bool {
    matches!(body, StandardId::Tcvn | StandardId::Gost)
        && text.len() == 2
        && text.bytes().all(|b| b.is_ascii_digit())
}

fn split_clause(input: &str) -> (&str, Option<String>) {
    if let Some((head, tail)) = input.split_once('\u{00a7}') {
        let c = tail.trim();
        return (head.trim(), (!c.is_empty()).then(|| c.to_owned()));
    }
    let lower = input.to_ascii_lowercase();
    for marker in [" clause ", " cl. ", " cl "] {
        if let Some(pos) = lower.find(marker) {
            let head = input.get(..pos).unwrap_or(input).trim();
            let tail = input.get(pos + marker.len()..).unwrap_or("").trim();
            return (head, (!tail.is_empty()).then(|| tail.to_owned()));
        }
    }
    (input.trim(), None)
}

fn split_body(input: &str) -> Option<(StandardId, Option<String>, &str)> {
    let trimmed = input.trim();
    let upper = trimmed.to_ascii_uppercase();
    if let Some(rest) = upper.strip_prefix("GB/T")
        && (rest.is_empty() || rest.starts_with(char::is_whitespace) || rest.starts_with('-'))
    {
        let tail = trimmed.get(4..).unwrap_or("").trim();
        return Some((StandardId::Gb, Some("T".to_owned()), tail));
    }
    let split = trimmed
        .find(|c: char| c.is_whitespace() || c == '-')
        .unwrap_or(trimmed.len());
    let head = trimmed.get(..split)?;
    let tail = trimmed
        .get(split..)
        .unwrap_or("")
        .trim_start_matches([' ', '\t', '-']);
    let body = StandardId::parse(head)?;
    Some((body, None, tail))
}

fn split_year(body: StandardId, text: &str) -> (&str, Option<u16>) {
    if let Some((head, tail)) = text.rsplit_once(':') {
        let y_text = tail.trim();
        if y_text.bytes().all(|b| b.is_ascii_digit())
            && (y_text.len() == 4 || y_text.len() == 2)
            && let Ok(y) = y_text.parse::<u16>()
        {
            return (head.trim(), Some(expand_two_digit_year(y)));
        }
    }
    if let Some((head, tail)) = text.rsplit_once('-') {
        let y_text = tail.trim();
        if (is_year_value(y_text) || is_short_year_value(y_text, body))
            && !head.trim().is_empty()
            && let Ok(y) = y_text.parse::<u16>()
        {
            return (head.trim(), Some(expand_two_digit_year(y)));
        }
    }
    (text.trim(), None)
}

fn parse_prefix_tokens(rest: &str) -> (Vec<String>, &str) {
    let mut prefix = Vec::new();
    let mut remaining = rest.trim();
    while let Some(split) = remaining.find(char::is_whitespace) {
        let token = remaining.get(..split).unwrap_or("");
        if token.is_empty() || !token.bytes().all(|b| b.is_ascii_alphabetic()) {
            break;
        }
        prefix.push(token.to_ascii_uppercase());
        remaining = remaining.get(split..).unwrap_or("").trim();
    }
    (prefix, remaining)
}

fn parse_numeric_core(
    core: &str,
    body: StandardId,
) -> Result<(Option<String>, u32, Option<u16>), &'static str> {
    let trimmed = core.trim();
    if trimmed.is_empty() {
        return Err("missing standard number");
    }
    let clean = trimmed.trim_end_matches(['M', 'm']);
    let had_m = clean.len() < trimmed.len();
    let letter_end = clean
        .find(|c: char| c.is_ascii_digit())
        .ok_or("missing numeric identifier")?;
    let (letter_prefix, digits_part) = clean.split_at(letter_end);
    let mut extra_series = if letter_prefix.is_empty() {
        None
    } else {
        Some(letter_prefix.trim().to_ascii_uppercase())
    };
    if digits_part.contains('.') && digits_part.split('.').count() > 2 {
        let mut iter = digits_part.rsplitn(2, '.');
        let last = iter.next().unwrap_or("");
        let lead = iter.next().unwrap_or("");
        let num = last
            .parse::<u32>()
            .ok()
            .ok_or("invalid multi-part standard number")?;
        let combined = match extra_series {
            Some(prev) => format!("{prev}{lead}"),
            None => lead.to_owned(),
        };
        let combined = if had_m {
            format!("{combined}M")
        } else {
            combined
        };
        return Ok((Some(combined), num, None));
    }
    if let Some((a, b)) = digits_part.split_once('.') {
        if body == StandardId::Gost {
            let num = b
                .parse::<u32>()
                .ok()
                .ok_or("invalid GOST standard number")?;
            let combined = match extra_series {
                Some(prev) => format!("{prev} {a}"),
                None => a.to_owned(),
            };
            return Ok((Some(combined), num, None));
        }
        let num = a.parse::<u32>().ok().ok_or("invalid standard number")?;
        let part = b.parse::<u16>().ok().ok_or("invalid part number")?;
        if had_m {
            extra_series = Some(match extra_series {
                Some(prev) => format!("{prev}M"),
                None => "M".to_owned(),
            });
        }
        return Ok((extra_series, num, Some(part)));
    }
    if let Some((a, b)) = digits_part.split_once('-') {
        let num = a.parse::<u32>().ok().ok_or("invalid standard number")?;
        let part = b.parse::<u16>().ok().ok_or("invalid part number")?;
        return Ok((extra_series, num, Some(part)));
    }
    let num = digits_part
        .parse::<u32>()
        .ok()
        .ok_or("invalid standard number")?;
    if had_m {
        extra_series = Some(match extra_series {
            Some(prev) => format!("{prev}M"),
            None => "M".to_owned(),
        });
    }
    Ok((extra_series, num, None))
}

impl StandardRef {
    pub fn parse(input: &str) -> Result<Self, StandardRefParseError> {
        let trimmed = input.trim();
        if trimmed.is_empty() {
            return Err(err(input, "empty reference"));
        }
        let (no_clause, clause) = split_clause(trimmed);
        let (body, body_series, after_body) =
            split_body(no_clause).ok_or_else(|| err(input, "unknown standard body"))?;
        if after_body.is_empty() {
            return Err(err(input, "missing standard number"));
        }
        let (no_year, year) = split_year(body, after_body);
        let (prefix_tokens, core) = parse_prefix_tokens(no_year);
        let (core_series, number, part) =
            parse_numeric_core(core, body).map_err(|reason| err(input, reason))?;
        let mut parts = Vec::new();
        if let Some(s) = body_series {
            parts.push(s);
        }
        parts.extend(prefix_tokens);
        if let Some(s) = core_series {
            parts.push(s);
        }
        let series = (!parts.is_empty()).then(|| parts.join(" "));
        Ok(Self {
            body,
            series,
            number,
            part,
            year,
            clause,
        })
    }

    #[must_use]
    pub fn base_key(&self) -> String {
        let mut out = String::new();
        out.push_str(self.body.code());
        if let Some(series) = &self.series {
            let norm = series.replace([' ', '/'], "").to_ascii_uppercase();
            if !norm.is_empty() {
                out.push(':');
                out.push_str(&norm);
            }
        }
        out.push(':');
        out.push_str(&self.number.to_string());
        if let Some(part) = self.part {
            out.push('.');
            out.push_str(&part.to_string());
        }
        out
    }

    #[must_use]
    pub fn matches_base(&self, other: &Self) -> bool {
        self.body == other.body
            && self.number == other.number
            && self.part == other.part
            && normalized_series(self.series.as_deref())
                == normalized_series(other.series.as_deref())
    }

    #[must_use]
    pub fn is_legacy_tcvn_year(&self) -> bool {
        self.body == StandardId::Tcvn && self.year.is_some_and(|y| y < 1995)
    }

    #[must_use]
    pub fn canonical_string(&self) -> String {
        self.to_string()
    }
}

fn normalized_series(series: Option<&str>) -> String {
    series
        .unwrap_or("")
        .replace([' ', '/'], "")
        .to_ascii_uppercase()
}

impl fmt::Display for StandardRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match (self.body, self.series.as_deref()) {
            (StandardId::Gb, Some("T")) => write!(f, "GB/T {}", self.number)?,
            (StandardId::Gost, Some(series)) => write!(f, "GOST {series}.{}", self.number)?,
            (StandardId::Asme, Some(series)) if series.contains('.') => {
                write!(f, "ASME {series}.{}", self.number)?;
            }
            (StandardId::Asme, Some(series)) => write!(f, "ASME {series}{}", self.number)?,
            (body, Some(series)) if body == StandardId::Gb => {
                if let Some(rest) = series.strip_prefix("T ") {
                    write!(f, "GB/T {rest} {}", self.number)?;
                } else {
                    write!(f, "{} {series} {}", body.code(), self.number)?;
                }
            }
            (body, Some(series)) => write!(f, "{} {series} {}", body.code(), self.number)?,
            (body, None) => write!(f, "{} {}", body.code(), self.number)?,
        }
        if let Some(part) = self.part {
            let sep = if self.body == StandardId::Gb || self.body == StandardId::Asme {
                '.'
            } else {
                '-'
            };
            write!(f, "{sep}{part}")?;
        }
        if let Some(year) = self.year {
            let sep = if self.body == StandardId::Asme || self.body == StandardId::Gost {
                '-'
            } else {
                ':'
            };
            write!(f, "{sep}{year}")?;
        }
        if let Some(clause) = &self.clause {
            write!(f, " \u{00a7}{clause}")?;
        }
        Ok(())
    }
}

impl FromStr for StandardRef {
    type Err = StandardRefParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}
