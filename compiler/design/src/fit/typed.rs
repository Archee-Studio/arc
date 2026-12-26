use std::error::Error;
use std::fmt;

use super::limits_um;
use serde::{Deserialize, Serialize};

const ZERO_SLACK_UM: f64 = 1e-9;

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct FitZone {
    pub zone: String,
    pub grade: u32,
    pub is_hole: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FitKind {
    Clearance,
    Transition,
    Interference,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ZoneDeviationUm {
    pub upper_um: f64,
    pub lower_um: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ResolvedFit {
    pub nominal_mm: f64,
    pub hole: Option<ZoneDeviationUm>,
    pub journal: Option<ZoneDeviationUm>,
    pub kind: Option<FitKind>,
    pub min_clearance_um: Option<f64>,
    pub max_clearance_um: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum FitError {
    InvalidFormat(String),
    UnknownClass(String),
    OutOfRange(f64),
}

impl fmt::Display for FitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidFormat(spec) => {
                write!(f, "invalid ISO 286 fit specification \"{spec}\"")
            }
            Self::UnknownClass(zone) => {
                write!(f, "unknown ISO 286 tolerance class \"{zone}\"")
            }
            Self::OutOfRange(mm) => {
                write!(f, "nominal size {mm} mm is outside ISO 286 range (0, 500]")
            }
        }
    }
}

impl Error for FitError {}

fn parse_zone(raw: &str) -> Result<FitZone, FitError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(FitError::InvalidFormat(raw.to_owned()));
    }
    let Some(split) = trimmed.find(|c: char| c.is_ascii_digit()) else {
        return Err(FitError::InvalidFormat(trimmed.to_owned()));
    };
    let (letters, digits) = trimmed.split_at(split);
    if letters.is_empty()
        || digits.is_empty()
        || !letters.bytes().all(|b| b.is_ascii_alphabetic())
        || !digits.bytes().all(|b| b.is_ascii_digit())
    {
        return Err(FitError::InvalidFormat(trimmed.to_owned()));
    }
    let all_upper = letters.bytes().all(|b| b.is_ascii_uppercase());
    let all_lower = letters.bytes().all(|b| b.is_ascii_lowercase());
    if !all_upper && !all_lower {
        return Err(FitError::InvalidFormat(trimmed.to_owned()));
    }
    let grade = digits
        .parse::<u32>()
        .ok()
        .ok_or_else(|| FitError::UnknownClass(trimmed.to_owned()))?;
    if !(3..=14).contains(&grade) {
        return Err(FitError::UnknownClass(trimmed.to_owned()));
    }
    if limits_um(40.0, trimmed).is_none() {
        return Err(FitError::UnknownClass(trimmed.to_owned()));
    }
    Ok(FitZone {
        zone: trimmed.to_owned(),
        grade,
        is_hole: all_upper,
    })
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TypedFit {
    pub hole: Option<FitZone>,
    pub journal: Option<FitZone>,
    pub raw: String,
}

impl TypedFit {
    pub fn parse(spec: &str) -> Result<Self, FitError> {
        let trimmed = spec
            .trim()
            .trim_start_matches('\u{2300}')
            .trim_start_matches('\u{00d8}')
            .trim();
        if trimmed.is_empty() {
            return Err(FitError::InvalidFormat(spec.to_owned()));
        }
        let mut parts = trimmed.split('/');
        let first = parts
            .next()
            .ok_or_else(|| FitError::InvalidFormat(spec.to_owned()))?;
        let second = parts.next();
        if parts.next().is_some() {
            return Err(FitError::InvalidFormat(spec.to_owned()));
        }
        match second {
            Some(right) => {
                let hole = parse_zone(first)?;
                let journal = parse_zone(right)?;
                if !hole.is_hole || journal.is_hole {
                    return Err(FitError::InvalidFormat(spec.to_owned()));
                }
                let raw = format!("{}/{}", hole.zone, journal.zone);
                Ok(Self {
                    hole: Some(hole),
                    journal: Some(journal),
                    raw,
                })
            }
            None => {
                let zone = parse_zone(first)?;
                let raw = zone.zone.clone();
                if zone.is_hole {
                    Ok(Self {
                        hole: Some(zone),
                        journal: None,
                        raw,
                    })
                } else {
                    Ok(Self {
                        hole: None,
                        journal: Some(zone),
                        raw,
                    })
                }
            }
        }
    }

    pub fn resolve(&self, nominal_mm: f64) -> Result<ResolvedFit, FitError> {
        if !nominal_mm.is_finite() || nominal_mm <= 0.0 || nominal_mm > 500.0 {
            return Err(FitError::OutOfRange(nominal_mm));
        }
        let hole = match &self.hole {
            Some(zone) => {
                let (upper_um, lower_um) = limits_um(nominal_mm, &zone.zone)
                    .ok_or_else(|| FitError::UnknownClass(zone.zone.clone()))?;
                Some(ZoneDeviationUm { upper_um, lower_um })
            }
            None => None,
        };
        let journal = match &self.journal {
            Some(zone) => {
                let (upper_um, lower_um) = limits_um(nominal_mm, &zone.zone)
                    .ok_or_else(|| FitError::UnknownClass(zone.zone.clone()))?;
                Some(ZoneDeviationUm { upper_um, lower_um })
            }
            None => None,
        };
        let (kind, min_clearance_um, max_clearance_um) = match (hole, journal) {
            (Some(h), Some(s)) => {
                let min_c = h.lower_um - s.upper_um;
                let max_c = h.upper_um - s.lower_um;
                let kind = if min_c >= -ZERO_SLACK_UM {
                    FitKind::Clearance
                } else if max_c <= ZERO_SLACK_UM {
                    FitKind::Interference
                } else {
                    FitKind::Transition
                };
                (Some(kind), Some(min_c), Some(max_c))
            }
            _ => (None, None, None),
        };
        Ok(ResolvedFit {
            nominal_mm,
            hole,
            journal,
            kind,
            min_clearance_um,
            max_clearance_um,
        })
    }
}
