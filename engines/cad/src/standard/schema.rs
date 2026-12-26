use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use super::Margins;
use super::infer::{AdoptionRelation, ChainError, Projection, StandardId};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ProfileId {
    Iso,
    Tcvn,
    Din,
    Asme,
    Ansi,
    Jis,
    Gb,
    Gost,
    Bs,
    Is,
    Ks,
    Nf,
}

impl ProfileId {
    pub const ALL: [Self; 12] = [
        Self::Iso,
        Self::Tcvn,
        Self::Din,
        Self::Asme,
        Self::Ansi,
        Self::Jis,
        Self::Gb,
        Self::Gost,
        Self::Bs,
        Self::Is,
        Self::Ks,
        Self::Nf,
    ];

    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::Iso => "ISO",
            Self::Tcvn => "TCVN",
            Self::Din => "DIN",
            Self::Asme => "ASME",
            Self::Ansi => "ANSI",
            Self::Jis => "JIS",
            Self::Gb => "GB",
            Self::Gost => "GOST",
            Self::Bs => "BS",
            Self::Is => "IS",
            Self::Ks => "KS",
            Self::Nf => "NF",
        }
    }

    #[must_use]
    pub const fn standard_id(self) -> StandardId {
        match self {
            Self::Iso => StandardId::Iso,
            Self::Tcvn => StandardId::Tcvn,
            Self::Din => StandardId::Din,
            Self::Asme | Self::Ansi => StandardId::Asme,
            Self::Jis => StandardId::Jis,
            Self::Gb => StandardId::Gb,
            Self::Gost => StandardId::Gost,
            Self::Bs => StandardId::Bs,
            Self::Is => StandardId::Is,
            Self::Ks => StandardId::Ks,
            Self::Nf => StandardId::Nf,
        }
    }

    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text.trim().to_ascii_uppercase().as_str() {
            "ISO" => Some(Self::Iso),
            "TCVN" => Some(Self::Tcvn),
            "DIN" => Some(Self::Din),
            "ASME" => Some(Self::Asme),
            "ANSI" => Some(Self::Ansi),
            "JIS" => Some(Self::Jis),
            "GB" | "GB/T" => Some(Self::Gb),
            "GOST" => Some(Self::Gost),
            "BS" => Some(Self::Bs),
            "IS" => Some(Self::Is),
            "KS" => Some(Self::Ks),
            "NF" => Some(Self::Nf),
            _ => None,
        }
    }
}

impl fmt::Display for ProfileId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

impl FromStr for ProfileId {
    type Err = StandardParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s).ok_or_else(|| StandardParseError {
            input: s.trim().to_owned(),
            suggestion: suggest_profile(s),
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StandardParseError {
    pub input: String,
    pub suggestion: Option<&'static str>,
}

impl fmt::Display for StandardParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.suggestion {
            Some(best) => write!(
                f,
                "unknown standard \"{}\"; did you mean \"{best}\"?",
                self.input
            ),
            None => write!(f, "unknown standard \"{}\"", self.input),
        }
    }
}

impl Error for StandardParseError {}

fn get_cell(dp: &[Vec<usize>], i: usize, j: usize) -> usize {
    dp.get(i)
        .and_then(|r| r.get(j))
        .copied()
        .unwrap_or(usize::MAX)
}

fn damerau_levenshtein(a: &str, b: &str) -> usize {
    let left: Vec<char> = a.chars().collect();
    let right: Vec<char> = b.chars().collect();
    let (m, n) = (left.len(), right.len());
    let mut dp = vec![vec![0usize; n + 1]; m + 1];
    for (i, row) in dp.iter_mut().enumerate() {
        if let Some(cell) = row.first_mut() {
            *cell = i;
        }
    }
    if let Some(first) = dp.first_mut() {
        for (j, cell) in first.iter_mut().enumerate() {
            *cell = j;
        }
    }
    for i in 1..=m {
        for j in 1..=n {
            let cost = usize::from(left.get(i - 1) != right.get(j - 1));
            let del = get_cell(&dp, i - 1, j).saturating_add(1);
            let ins = get_cell(&dp, i, j - 1).saturating_add(1);
            let sub = get_cell(&dp, i - 1, j - 1).saturating_add(cost);
            let mut best = del.min(ins).min(sub);
            if i > 1
                && j > 1
                && left.get(i - 1) == right.get(j - 2)
                && left.get(i - 2) == right.get(j - 1)
            {
                best = best.min(get_cell(&dp, i - 2, j - 2).saturating_add(1));
            }
            if let Some(cell) = dp.get_mut(i).and_then(|r| r.get_mut(j)) {
                *cell = best;
            }
        }
    }
    get_cell(&dp, m, n)
}

fn closest_match(input: &str, candidates: &[&'static str]) -> Option<&'static str> {
    let query = input.trim().to_ascii_uppercase();
    if query.is_empty() {
        return None;
    }
    let mut best: Option<(usize, &'static str)> = None;
    for &candidate in candidates {
        let dist = damerau_levenshtein(&query, candidate);
        let max_len = query.len().max(candidate.len());
        let allowed = if max_len <= 2 { 1 } else { 2 };
        if dist <= allowed && best.is_none_or(|(prev, _)| dist < prev) {
            best = Some((dist, candidate));
        }
    }
    best.map(|(_, name)| name)
}

#[must_use]
pub fn suggest_standard(input: &str) -> Option<&'static str> {
    const CODES: [&str; 11] = [
        "ISO", "DIN", "TCVN", "GOST", "ASME", "JIS", "GB", "BS", "KS", "IS", "NF",
    ];
    closest_match(input, &CODES)
}

#[must_use]
pub fn suggest_profile(input: &str) -> Option<&'static str> {
    const CODES: [&str; 12] = [
        "ISO", "DIN", "TCVN", "GOST", "ASME", "ANSI", "JIS", "GB", "BS", "KS", "IS", "NF",
    ];
    closest_match(input, &CODES)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DecimalSep {
    Comma,
    Dot,
}

impl DecimalSep {
    #[must_use]
    pub const fn as_char(self) -> char {
        match self {
            Self::Comma => ',',
            Self::Dot => '.',
        }
    }

    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::Comma => "comma",
            Self::Dot => "dot",
        }
    }

    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text.trim().to_ascii_lowercase().as_str() {
            "comma" | "," => Some(Self::Comma),
            "dot" | "point" | "." => Some(Self::Dot),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ToothMark {
    ThreeLine,
    TwoLine,
}

impl ToothMark {
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::ThreeLine => "three_line",
            Self::TwoLine => "two_line",
        }
    }

    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text.trim().to_ascii_lowercase().as_str() {
            "three_line" | "three-line" | "three" => Some(Self::ThreeLine),
            "two_line" | "two-line" | "two" => Some(Self::TwoLine),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum OilLevelStyle {
    Dashed,
    Thin,
}

impl OilLevelStyle {
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::Dashed => "dashed",
            Self::Thin => "thin",
        }
    }

    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text.trim().to_ascii_lowercase().as_str() {
            "dashed" | "hidden" => Some(Self::Dashed),
            "thin" | "solid" | "continuous" => Some(Self::Thin),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GeneralTol {
    Iso2768mK,
    TcvnIt14,
    AsmeY14_5,
    Din7168,
    Gost30893,
    Custom(String),
}

impl GeneralTol {
    #[must_use]
    pub fn code(&self) -> &str {
        match self {
            Self::Iso2768mK => "ISO 2768-mK",
            Self::TcvnIt14 => "H14, h14, \u{b1}IT14/2",
            Self::AsmeY14_5 => "ASME Y14.5",
            Self::Din7168 => "DIN 7168",
            Self::Gost30893 => "GOST 30893.1-mK",
            Self::Custom(text) => text.as_str(),
        }
    }

    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return None;
        }
        let upper = trimmed.to_ascii_uppercase();
        if upper == "ISO 2768-MK" || upper == "ISO 2768-M" || upper == "ISO2768-MK" {
            Some(Self::Iso2768mK)
        } else if upper.contains("IT14") {
            Some(Self::TcvnIt14)
        } else if upper.starts_with("ASME Y14.5") {
            Some(Self::AsmeY14_5)
        } else if upper.starts_with("DIN 7168") {
            Some(Self::Din7168)
        } else if upper.starts_with("GOST 30893") {
            Some(Self::Gost30893)
        } else {
            Some(Self::Custom(trimmed.to_owned()))
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TorqueUnit {
    Nm,
    Nmm,
    LbfIn,
}

impl TorqueUnit {
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::Nm => "Nm",
            Self::Nmm => "N*mm",
            Self::LbfIn => "lbf*in",
        }
    }

    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text.trim().to_ascii_lowercase().as_str() {
            "nm" | "n*m" | "n\u{b7}m" | "n-m" => Some(Self::Nm),
            "nmm" | "n*mm" | "n\u{b7}mm" | "n-mm" => Some(Self::Nmm),
            "lbfin" | "lbf*in" | "lbf-in" | "lbf\u{b7}in" | "in-lbf" | "in*lbf" => {
                Some(Self::LbfIn)
            }
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TypedLayerPen {
    pub name: String,
    pub color: i16,
    pub width_mm: f64,
    pub line: String,
    pub dash_mm: Vec<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StandardProfile {
    pub id: ProfileId,
    pub adoption: Option<AdoptionRelation>,
    pub language: String,
    pub projection: Projection,
    pub decimal: DecimalSep,
    pub tooth_mark: ToothMark,
    pub oil_level: OilLevelStyle,
    pub torque_unit: TorqueUnit,
    pub general_tol: GeneralTol,
    pub basic_rack: String,
    pub margins: Margins,
    pub font: String,
    pub numbers: String,
    pub layers: BTreeMap<String, TypedLayerPen>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SchemaError {
    UnknownProfile(String),
    UnknownKey {
        profile: String,
        scope: String,
        key: String,
    },
    InvalidValue {
        profile: String,
        key: String,
        value: String,
        expected: &'static str,
    },
    MissingLayer {
        profile: String,
        layer: &'static str,
    },
    MissingField {
        profile: String,
        key: &'static str,
    },
    Chain {
        profile: String,
        error: ChainError,
    },
}

impl fmt::Display for SchemaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownProfile(name) => write!(f, "unknown standard profile \"{name}\""),
            Self::UnknownKey {
                profile,
                scope,
                key,
            } => write!(f, "{profile}: unknown key `{scope}.{key}`"),
            Self::InvalidValue {
                profile,
                key,
                value,
                expected,
            } => write!(
                f,
                "{profile}: invalid value `{value}` for `{key}`; expected {expected}"
            ),
            Self::MissingLayer { profile, layer } => {
                write!(f, "{profile}: missing required layer `{layer}`")
            }
            Self::MissingField { profile, key } => {
                write!(f, "{profile}: missing required field `{key}`")
            }
            Self::Chain { profile, error } => {
                write!(f, "{profile}: inheritance error {error:?}")
            }
        }
    }
}

impl Error for SchemaError {}
