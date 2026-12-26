mod typed;

pub use typed::{FitError, FitKind, FitZone, ResolvedFit, TypedFit, ZoneDeviationUm};

const TABLE: &str = include_str!("../data/iso286.txt");
const ZERO_SLACK_MM: f64 = 1e-12;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FitLimits {
    pub lower_mm: f64,
    pub upper_mm: f64,
}

impl FitLimits {
    #[must_use]
    pub fn min_mm(&self, nominal_mm: f64) -> f64 {
        nominal_mm + self.lower_mm
    }

    #[must_use]
    pub fn max_mm(&self, nominal_mm: f64) -> f64 {
        nominal_mm + self.upper_mm
    }

    #[must_use]
    pub fn span_mm(&self) -> f64 {
        self.upper_mm - self.lower_mm
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FitClass {
    Clearance,
    Transition,
    Interference,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MateClearance {
    pub min_clearance_mm: f64,
    pub max_clearance_mm: f64,
    pub kind: FitClass,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StackTerm {
    pub nominal_mm: f64,
    pub lower_mm: f64,
    pub upper_mm: f64,
    pub sign: f64,
}

impl StackTerm {
    #[must_use]
    pub const fn add(nominal_mm: f64, limits: FitLimits) -> Self {
        Self {
            nominal_mm,
            lower_mm: limits.lower_mm,
            upper_mm: limits.upper_mm,
            sign: 1.0,
        }
    }

    #[must_use]
    pub const fn sub(nominal_mm: f64, limits: FitLimits) -> Self {
        Self {
            nominal_mm,
            lower_mm: limits.lower_mm,
            upper_mm: limits.upper_mm,
            sign: -1.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StackResult {
    pub nominal_mm: f64,
    pub mean_mm: f64,
    pub min_mm: f64,
    pub max_mm: f64,
    pub rss_min_mm: f64,
    pub rss_max_mm: f64,
}

fn row(name: &str) -> impl Iterator<Item = f64> {
    TABLE
        .lines()
        .filter_map(|line| line.split_once(' '))
        .filter(move |(known, _)| *known == name)
        .flat_map(|(_, values)| values.split(' '))
        .filter_map(|value| value.parse().ok())
}

fn look(name: &str, size: f64) -> Option<f64> {
    let count = row(name).count();
    let ranges = if count == row("size").count() {
        "size"
    } else {
        "fine"
    };
    row(ranges)
        .zip(row(name))
        .find(|(upto, _)| size <= *upto)
        .map(|(_, value)| value)
}

#[must_use]
pub fn it_width_um(nominal_mm: f64, grade: u32) -> Option<f64> {
    if !nominal_mm.is_finite() || nominal_mm <= 0.0 {
        return None;
    }
    look(&format!("IT{grade}"), nominal_mm)
}

#[must_use]
pub fn limits_um(nominal_mm: f64, class: &str) -> Option<(f64, f64)> {
    let at = class.find(|c: char| c.is_ascii_digit())?;
    let (letters, number) = class.split_at(at);
    let number: u32 = number.parse().ok()?;
    let wide = it_width_um(nominal_mm, number)?;
    let low = letters.to_ascii_lowercase();
    let hole = letters != low;
    if low == "js" {
        return Some((wide / 2.0, -wide / 2.0));
    }
    let mut base = look(&low, nominal_mm)?;
    let early = matches!(low.as_str(), "c" | "d" | "e" | "f" | "g" | "h");
    match (early, hole) {
        (true, true) => return Some((base + wide, base)),
        (true, false) => return Some((-base, -base - wide)),
        _ => {}
    }
    if !hole {
        if low == "k" && !(4..=7).contains(&number) {
            base = 0.0;
        }
        return Some((base + wide, base));
    }
    let soft = matches!(low.as_str(), "k" | "m" | "n");
    let last = if soft { 8 } else { 7 };
    let lift = if nominal_mm > 3.0 && number <= last {
        wide - it_width_um(nominal_mm, number - 1)?
    } else {
        0.0
    };
    let upper = match low.as_str() {
        "k" if number > 8 => return None,
        "n" if number > 8 && nominal_mm > 3.0 => 0.0,
        "m" if number == 6 && nominal_mm > 250.0 && nominal_mm <= 315.0 => -9.0,
        _ => lift - base,
    };
    Some((upper, upper - wide))
}

#[must_use]
pub fn fit_limits(nominal_mm: f64, class: &str) -> Option<FitLimits> {
    let (upper_um, lower_um) = limits_um(nominal_mm, class)?;
    Some(FitLimits {
        lower_mm: lower_um / 1e3,
        upper_mm: upper_um / 1e3,
    })
}

#[must_use]
pub fn mate_fit(
    hole_mm: f64,
    hole_fit: &str,
    outer_mm: f64,
    outer_fit: &str,
) -> Option<MateClearance> {
    if !hole_mm.is_finite() || !outer_mm.is_finite() {
        return None;
    }
    let hole = fit_limits(hole_mm, hole_fit)?;
    let outer = fit_limits(outer_mm, outer_fit)?;
    let min_clearance_mm = hole.min_mm(hole_mm) - outer.max_mm(outer_mm);
    let max_clearance_mm = hole.max_mm(hole_mm) - outer.min_mm(outer_mm);
    let kind = if min_clearance_mm >= -ZERO_SLACK_MM {
        FitClass::Clearance
    } else if max_clearance_mm <= ZERO_SLACK_MM {
        FitClass::Interference
    } else {
        FitClass::Transition
    };
    Some(MateClearance {
        min_clearance_mm,
        max_clearance_mm,
        kind,
    })
}

#[must_use]
pub fn stack_1d(terms: &[StackTerm]) -> StackResult {
    let mut nominal_mm = 0.0;
    let mut mean_mm = 0.0;
    let mut wc_half = 0.0;
    let mut rss_sq = 0.0;
    for term in terms {
        let mid = 0.5 * (term.lower_mm + term.upper_mm);
        let half = 0.5 * (term.upper_mm - term.lower_mm).abs();
        let weighted_half = (term.sign * half).abs();
        nominal_mm += term.sign * term.nominal_mm;
        mean_mm += term.sign * (term.nominal_mm + mid);
        wc_half += weighted_half;
        rss_sq += weighted_half * weighted_half;
    }
    let rss_half = rss_sq.sqrt();
    StackResult {
        nominal_mm,
        mean_mm,
        min_mm: mean_mm - wc_half,
        max_mm: mean_mm + wc_half,
        rss_min_mm: mean_mm - rss_half,
        rss_max_mm: mean_mm + rss_half,
    }
}

#[cfg(test)]
#[path = "fit.test.rs"]
mod tests;
