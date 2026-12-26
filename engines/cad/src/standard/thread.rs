use std::error::Error;
use std::f64::consts::PI;
use std::fmt;

use serde::{Deserialize, Serialize};

const MINOR_FACTOR: f64 = 1.082_531_755;
const STRESS_FACTOR: f64 = 0.938_194;
const SAME_MM: f64 = 1e-4;

const ISO_261_COARSE: [(f64, f64, f64); 39] = [
    (1.6, 0.35, 1.25),
    (2.0, 0.4, 1.6),
    (2.5, 0.45, 2.05),
    (3.0, 0.5, 2.5),
    (3.5, 0.6, 2.9),
    (4.0, 0.7, 3.3),
    (5.0, 0.8, 4.2),
    (6.0, 1.0, 5.0),
    (7.0, 1.0, 6.0),
    (8.0, 1.25, 6.8),
    (9.0, 1.25, 7.8),
    (10.0, 1.5, 8.5),
    (12.0, 1.75, 10.2),
    (14.0, 2.0, 12.0),
    (16.0, 2.0, 14.0),
    (18.0, 2.5, 15.5),
    (20.0, 2.5, 17.5),
    (22.0, 2.5, 19.5),
    (24.0, 3.0, 21.0),
    (27.0, 3.0, 24.0),
    (30.0, 3.5, 26.5),
    (33.0, 3.5, 29.5),
    (36.0, 4.0, 32.0),
    (39.0, 4.0, 35.0),
    (42.0, 4.5, 37.5),
    (45.0, 4.5, 40.5),
    (48.0, 5.0, 43.0),
    (52.0, 5.0, 47.0),
    (56.0, 5.5, 50.5),
    (60.0, 5.5, 54.5),
    (64.0, 6.0, 58.0),
    (68.0, 6.0, 62.0),
    (72.0, 6.0, 66.0),
    (76.0, 6.0, 70.0),
    (80.0, 6.0, 74.0),
    (85.0, 6.0, 79.0),
    (90.0, 6.0, 84.0),
    (95.0, 6.0, 89.0),
    (100.0, 6.0, 94.0),
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ThreadError {
    InvalidFormat(String),
    NonStandardNominal(String),
    InvalidPitch(String),
}

impl fmt::Display for ThreadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidFormat(spec) => {
                write!(f, "invalid ISO metric thread specification \"{spec}\"")
            }
            Self::NonStandardNominal(spec) => {
                write!(
                    f,
                    "\"{spec}\" is not a standard ISO 261 metric coarse thread diameter"
                )
            }
            Self::InvalidPitch(spec) => {
                write!(f, "invalid pitch in ISO metric thread \"{spec}\"")
            }
        }
    }
}

impl Error for ThreadError {}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TypedThread {
    pub nominal_mm: f64,
    pub pitch_mm: f64,
    pub minor_mm: f64,
    pub tap_drill_mm: f64,
    pub tensile_stress_area_mm2: f64,
    pub coarse: bool,
    pub designation: String,
}

fn parse_positive(text: &str) -> Option<f64> {
    let val = text.parse::<f64>().ok()?;
    (val.is_finite() && val > 0.0).then_some(val)
}

fn coarse_entry(nominal_mm: f64) -> Option<(f64, f64)> {
    ISO_261_COARSE
        .iter()
        .find(|(d, _, _)| (*d - nominal_mm).abs() < SAME_MM)
        .map(|(_, pitch, drill)| (*pitch, *drill))
}

fn fmt_num(value: f64) -> String {
    let rounded = (value * 1000.0).round() / 1000.0;
    let text = format!("{rounded:.3}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

impl TypedThread {
    pub fn parse(spec: &str) -> Result<Self, ThreadError> {
        let compact: String = spec.chars().filter(|c| !c.is_whitespace()).collect();
        let Some(rest) = compact
            .strip_prefix('M')
            .or_else(|| compact.strip_prefix('m'))
        else {
            return Err(ThreadError::InvalidFormat(spec.to_owned()));
        };
        if rest.is_empty() {
            return Err(ThreadError::InvalidFormat(spec.to_owned()));
        }
        let (nominal_mm, pitch_mm, tap_drill_mm, coarse, designation) =
            if let Some((d_str, p_str)) = rest.split_once(['x', 'X', '\u{00d7}']) {
                let d = parse_positive(d_str)
                    .ok_or_else(|| ThreadError::InvalidFormat(spec.to_owned()))?;
                let p = parse_positive(p_str)
                    .ok_or_else(|| ThreadError::InvalidPitch(spec.to_owned()))?;
                if p >= d || d - MINOR_FACTOR * p <= 0.0 {
                    return Err(ThreadError::InvalidPitch(spec.to_owned()));
                }
                let matched = coarse_entry(d).filter(|(cp, _)| (*cp - p).abs() < SAME_MM);
                let (drill, is_coarse) = match matched {
                    Some((_, drill)) => (drill, true),
                    None => (d - p, false),
                };
                let label = format!("M{}x{}", fmt_num(d), fmt_num(p));
                (d, p, drill, is_coarse, label)
            } else {
                let d = parse_positive(rest)
                    .ok_or_else(|| ThreadError::InvalidFormat(spec.to_owned()))?;
                let (p, drill) = coarse_entry(d)
                    .ok_or_else(|| ThreadError::NonStandardNominal(spec.to_owned()))?;
                let label = format!("M{}", fmt_num(d));
                (d, p, drill, true, label)
            };
        let minor_mm = MINOR_FACTOR.mul_add(-pitch_mm, nominal_mm);
        let stress_d = STRESS_FACTOR.mul_add(-pitch_mm, nominal_mm);
        let tensile_stress_area_mm2 = (PI / 4.0) * stress_d * stress_d;
        Ok(Self {
            nominal_mm,
            pitch_mm,
            minor_mm,
            tap_drill_mm,
            tensile_stress_area_mm2,
            coarse,
            designation,
        })
    }
}
