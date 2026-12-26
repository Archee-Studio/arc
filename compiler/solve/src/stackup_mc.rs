use std::f64::consts::TAU;

use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const MIN_PASS_YIELD_PCT: f64 = 99.73;
pub const MIN_PASS_CPK: f64 = 1.33;

#[derive(Clone, Debug, Error, PartialEq)]
pub enum StackupError {
    #[error("stack-up requires at least one contributor")]
    EmptyContributors,
    #[error("sample count must be at least 1")]
    ZeroSamples,
    #[error("contributor {name} has non-finite parameter {field}")]
    NonFiniteContributor { name: String, field: &'static str },
    #[error("contributor {name} has negative tolerance {field}: {value}")]
    NegativeTolerance {
        name: String,
        field: &'static str,
        value: f64,
    },
    #[error("contributor {name} has invalid cpk_assumed: {value}")]
    InvalidCpk { name: String, value: f64 },
    #[error("clearance limits must be finite and ordered")]
    InvalidLimits,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StackContributor {
    pub name: String,
    pub sign: f64,
    pub nominal_mm: f64,
    pub plus_tol_mm: f64,
    pub minus_tol_mm: f64,
    pub cpk_assumed: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StackSpec {
    pub name: String,
    pub contributors: Vec<StackContributor>,
    pub min_clearance_mm: f64,
    pub max_clearance_mm: Option<f64>,
    pub samples: usize,
    pub seed: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StackupSensitivity {
    pub name: String,
    pub variance_share_pct: f64,
    pub sigma_mm: f64,
    pub worst_case_contrib_mm: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StackupReport {
    pub name: String,
    pub nominal_gap_mm: f64,
    pub worst_case_min_mm: f64,
    pub worst_case_max_mm: f64,
    pub rss_sigma_mm: f64,
    pub mc_mean_mm: f64,
    pub mc_sigma_mm: f64,
    pub mc_p01_mm: f64,
    pub mc_p99_mm: f64,
    pub cpk: f64,
    pub yield_pct: f64,
    pub passed: bool,
    pub top_driver: String,
    pub sensitivities: Vec<StackupSensitivity>,
}

struct XorShift64Star {
    state: u64,
    spare: Option<f64>,
}

impl XorShift64Star {
    fn new(seed: u64) -> Self {
        let state = if seed == 0 {
            0x9e37_79b9_7f4a_7c15
        } else {
            seed
        };
        Self { state, spare: None }
    }

    fn next_u64(&mut self) -> u64 {
        let mut x = self.state;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.state = x;
        x.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn next_unit(&mut self) -> f64 {
        let bits = 0x3ff0_0000_0000_0000_u64 | (self.next_u64() >> 12);
        f64::from_bits(bits) - 1.0
    }

    fn next_normal(&mut self) -> f64 {
        if let Some(z) = self.spare.take() {
            return z;
        }
        let u1 = self.next_unit().max(1e-12);
        let u2 = self.next_unit();
        let radius = (-2.0 * u1.ln()).sqrt();
        let theta = TAU * u2;
        self.spare = Some(radius * theta.sin());
        radius * theta.cos()
    }
}

struct TermMoments {
    mean: f64,
    sigma: f64,
    half_band: f64,
}

fn usize_to_f64(value: usize) -> f64 {
    let raw = u64::try_from(value).unwrap_or(u64::MAX);
    let hi = u32::try_from(raw >> 32).unwrap_or(u32::MAX);
    let lo = u32::try_from(raw & 0xffff_ffff).unwrap_or(u32::MAX);
    f64::from(hi) * 4_294_967_296.0 + f64::from(lo)
}

fn validate_spec(spec: &StackSpec) -> Result<(), StackupError> {
    if spec.contributors.is_empty() {
        return Err(StackupError::EmptyContributors);
    }
    if spec.samples == 0 {
        return Err(StackupError::ZeroSamples);
    }
    if !spec.min_clearance_mm.is_finite() {
        return Err(StackupError::InvalidLimits);
    }
    if let Some(max_c) = spec.max_clearance_mm
        && (!max_c.is_finite() || max_c < spec.min_clearance_mm)
    {
        return Err(StackupError::InvalidLimits);
    }
    for c in &spec.contributors {
        validate_contributor(c)?;
    }
    Ok(())
}

fn validate_contributor(c: &StackContributor) -> Result<(), StackupError> {
    for (field, val) in [
        ("sign", c.sign),
        ("nominal_mm", c.nominal_mm),
        ("plus_tol_mm", c.plus_tol_mm),
        ("minus_tol_mm", c.minus_tol_mm),
        ("cpk_assumed", c.cpk_assumed),
    ] {
        if !val.is_finite() {
            return Err(StackupError::NonFiniteContributor {
                name: c.name.clone(),
                field,
            });
        }
    }
    if c.plus_tol_mm < 0.0 {
        return Err(StackupError::NegativeTolerance {
            name: c.name.clone(),
            field: "plus_tol_mm",
            value: c.plus_tol_mm,
        });
    }
    if c.minus_tol_mm < 0.0 {
        return Err(StackupError::NegativeTolerance {
            name: c.name.clone(),
            field: "minus_tol_mm",
            value: c.minus_tol_mm,
        });
    }
    if c.cpk_assumed <= 0.0 {
        return Err(StackupError::InvalidCpk {
            name: c.name.clone(),
            value: c.cpk_assumed,
        });
    }
    Ok(())
}

fn percentile_sorted(sorted: &[f64], p: f64) -> f64 {
    let n = sorted.len();
    if n == 0 {
        return 0.0;
    }
    if n == 1 {
        return sorted.first().copied().unwrap_or(0.0);
    }
    let pos = p.clamp(0.0, 1.0) * usize_to_f64(n - 1);
    let idx_lo_f = pos.floor();
    let frac = pos - idx_lo_f;
    let mut lo = 0usize;
    let mut acc = 0.0;
    while lo + 1 < n && acc + 1.0 <= idx_lo_f {
        lo += 1;
        acc += 1.0;
    }
    let hi = (lo + 1).min(n - 1);
    let v_lo = sorted.get(lo).copied().unwrap_or(0.0);
    let v_hi = sorted.get(hi).copied().unwrap_or(v_lo);
    v_lo + (v_hi - v_lo) * frac
}

fn compute_cpk(mean: f64, sigma: f64, min_c: f64, max_c: Option<f64>) -> f64 {
    let inside = mean >= min_c && max_c.is_none_or(|mx| mean <= mx);
    if sigma <= 1e-15 {
        return if inside { 99.99 } else { -99.99 };
    }
    let cpl = (mean - min_c) / (3.0 * sigma);
    max_c.map_or(cpl, |mx| {
        let cpu = (mx - mean) / (3.0 * sigma);
        cpl.min(cpu)
    })
}

fn build_moments(contributors: &[StackContributor]) -> (Vec<TermMoments>, f64, f64, f64, f64) {
    let mut nominal_gap = 0.0;
    let mut wc_min = 0.0;
    let mut wc_max = 0.0;
    let mut var_sum = 0.0;
    let mut terms = Vec::with_capacity(contributors.len());
    for c in contributors {
        nominal_gap += c.sign * c.nominal_mm;
        let mean = c.sign * (c.nominal_mm + 0.5 * (c.plus_tol_mm - c.minus_tol_mm));
        let half_band = c.sign.abs() * 0.5 * (c.plus_tol_mm + c.minus_tol_mm);
        let sigma = half_band / (3.0 * c.cpk_assumed);
        wc_min += mean - half_band;
        wc_max += mean + half_band;
        var_sum += sigma * sigma;
        terms.push(TermMoments {
            mean,
            sigma,
            half_band,
        });
    }
    (terms, nominal_gap, wc_min, wc_max, var_sum)
}

fn build_sensitivities(
    contributors: &[StackContributor],
    terms: &[TermMoments],
    var_sum: f64,
) -> (Vec<StackupSensitivity>, String) {
    let mut sensitivities = Vec::with_capacity(contributors.len());
    let mut top_driver = String::new();
    let mut top_score = -1.0;
    for (c, t) in contributors.iter().zip(terms.iter()) {
        let share = if var_sum > 1e-24 {
            100.0 * (t.sigma * t.sigma) / var_sum
        } else {
            0.0
        };
        let score = if var_sum > 1e-24 { share } else { t.half_band };
        if score > top_score {
            top_score = score;
            top_driver.clone_from(&c.name);
        }
        sensitivities.push(StackupSensitivity {
            name: c.name.clone(),
            variance_share_pct: share,
            sigma_mm: t.sigma,
            worst_case_contrib_mm: t.half_band,
        });
    }
    sensitivities.sort_by(|a, b| b.variance_share_pct.total_cmp(&a.variance_share_pct));
    (sensitivities, top_driver)
}

pub fn run_stackup_mc(spec: &StackSpec) -> Result<StackupReport, StackupError> {
    validate_spec(spec)?;
    let (terms, nominal_gap_mm, worst_case_min_mm, worst_case_max_mm, var_sum) =
        build_moments(&spec.contributors);
    let rss_sigma_mm = var_sum.sqrt();
    let (sensitivities, top_driver) = build_sensitivities(&spec.contributors, &terms, var_sum);

    let mut rng = XorShift64Star::new(spec.seed);
    let mut draws = Vec::with_capacity(spec.samples);
    let mut passed_count = 0usize;
    let mut sum = 0.0;
    for _ in 0..spec.samples {
        let mut gap = 0.0;
        for t in &terms {
            gap += t.mean + t.sigma * rng.next_normal();
        }
        if gap >= spec.min_clearance_mm && spec.max_clearance_mm.is_none_or(|mx| gap <= mx) {
            passed_count += 1;
        }
        sum += gap;
        draws.push(gap);
    }

    let n_f = usize_to_f64(spec.samples);
    let mc_mean_mm = sum / n_f;
    let mc_sigma_mm = if spec.samples > 1 {
        let mut sq = 0.0;
        for &g in &draws {
            let d = g - mc_mean_mm;
            sq += d * d;
        }
        (sq / usize_to_f64(spec.samples - 1)).sqrt()
    } else {
        0.0
    };

    draws.sort_by(f64::total_cmp);
    let mc_p01_mm = percentile_sorted(&draws, 0.01);
    let mc_p99_mm = percentile_sorted(&draws, 0.99);
    let yield_pct = 100.0 * usize_to_f64(passed_count) / n_f;
    let cpk = compute_cpk(
        mc_mean_mm,
        mc_sigma_mm,
        spec.min_clearance_mm,
        spec.max_clearance_mm,
    );
    let passed = yield_pct >= MIN_PASS_YIELD_PCT && cpk >= MIN_PASS_CPK;

    Ok(StackupReport {
        name: spec.name.clone(),
        nominal_gap_mm,
        worst_case_min_mm,
        worst_case_max_mm,
        rss_sigma_mm,
        mc_mean_mm,
        mc_sigma_mm,
        mc_p01_mm,
        mc_p99_mm,
        cpk,
        yield_pct,
        passed,
        top_driver,
        sensitivities,
    })
}

#[cfg(test)]
#[path = "stackup_mc.test.rs"]
mod tests;
