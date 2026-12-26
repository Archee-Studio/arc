use std::f64::consts::{FRAC_2_SQRT_PI, PI, SQRT_2, TAU};

use serde::{Deserialize, Serialize};
use thiserror::Error;

const SQRT_3: f64 = 1.732_050_807_568_877_2;
const SQRT_6: f64 = 2.449_489_742_783_178;
const INV_SQRT_2PI: f64 = 0.398_942_280_401_432_7;
const INV_SQRT_PI: f64 = 0.564_189_583_547_756_3;
const INV_U32_MAX: f64 = 1.0 / 4_294_967_295.0;

#[derive(Debug, Clone, PartialEq, Error)]
pub enum ToleranceError {
    #[error("tolerance stack must contain finite values")]
    NonFinite,
    #[error("tolerance contributor '{label}' has negative half-tolerance")]
    NegativeTolerance { label: String },
    #[error("tolerance contributor '{label}' has invalid distribution parameter")]
    InvalidDistribution { label: String },
    #[error("specification limits must satisfy usl > lsl")]
    InvalidSpecLimits,
    #[error("overall sigma must be non-negative")]
    NegativeOverallSigma,
    #[error("correlation matrix must be {expected}x{expected}")]
    CorrelationShape { expected: usize },
    #[error("correlation matrix must be symmetric with unit diagonal and entries in [-1, 1]")]
    CorrelationInvalid,
    #[error("correlation matrix yields negative variance")]
    NegativeVariance,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Distribution {
    Normal { sigma_level: f64 },
    Uniform,
    Triangular,
    TruncatedNormal { sigma_level: f64 },
    Rayleigh { scale: f64 },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StackContributor {
    pub label: String,
    pub nominal: f64,
    pub half_tol: f64,
    pub sensitivity: f64,
    pub mean_shift: f64,
    pub distribution: Distribution,
}

impl StackContributor {
    #[must_use]
    pub fn normal(label: impl Into<String>, nominal: f64, half_tol: f64, sensitivity: f64) -> Self {
        Self {
            label: label.into(),
            nominal,
            half_tol,
            sensitivity,
            mean_shift: 0.0,
            distribution: Distribution::Normal { sigma_level: 3.0 },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StackSpec {
    pub lsl: Option<f64>,
    pub usl: Option<f64>,
    pub overall_sigma: Option<f64>,
    pub target_cpk: Option<f64>,
}

impl Default for StackSpec {
    fn default() -> Self {
        Self {
            lsl: None,
            usl: None,
            overall_sigma: None,
            target_cpk: Some(1.33),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ContributorContribution {
    pub label: String,
    pub sigma: f64,
    pub variance: f64,
    pub variance_share: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MonteCarloSummary {
    pub samples: usize,
    pub seed: u64,
    pub p0_135: f64,
    pub p50: f64,
    pub p99_865: f64,
    pub reject_ppm: f64,
    pub yield_pct: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToleranceStackReport {
    pub passed: bool,
    pub nominal: f64,
    pub mean: f64,
    pub worst_case_low: f64,
    pub worst_case_high: f64,
    pub sigma: f64,
    pub overall_sigma: f64,
    pub rss_3sigma: f64,
    pub rss_6sigma: f64,
    pub cp: Option<f64>,
    pub cpk: Option<f64>,
    pub pp: Option<f64>,
    pub ppk: Option<f64>,
    pub reject_ppm: f64,
    pub yield_pct: f64,
    pub contributors: Vec<ContributorContribution>,
    pub reason: Option<String>,
}

fn erf_series(x: f64) -> f64 {
    let x2 = x * x;
    let mut term = x;
    let mut sum = x;
    for n in 1..128 {
        let nf = f64::from(n);
        term *= -x2 / nf;
        let delta = term / (2.0 * nf + 1.0);
        sum += delta;
        if delta.abs() <= sum.abs() * 1e-16 {
            break;
        }
    }
    FRAC_2_SQRT_PI * sum
}

fn erfc_continued_fraction(x: f64) -> f64 {
    let tiny = 1e-300_f64;
    let mut f = x;
    if f.abs() < tiny {
        f = tiny;
    }
    let mut c = f;
    let mut d = 0.0_f64;
    for n in 1..256 {
        let a = 0.5 * f64::from(n);
        d = x + a * d;
        if d.abs() < tiny {
            d = tiny;
        }
        c = x + a / c;
        if c.abs() < tiny {
            c = tiny;
        }
        d = 1.0 / d;
        let delta = c * d;
        f *= delta;
        if (delta - 1.0).abs() <= 1e-15 {
            break;
        }
    }
    INV_SQRT_PI * (-x * x).exp() / f
}

#[must_use]
pub fn erfc(x: f64) -> f64 {
    if !x.is_finite() {
        return if x.is_sign_positive() { 0.0 } else { 2.0 };
    }
    if x < 0.0 {
        return 2.0 - erfc(-x);
    }
    if x <= 1.5 {
        (1.0 - erf_series(x)).clamp(0.0, 2.0)
    } else if x > 27.0 {
        0.0
    } else {
        erfc_continued_fraction(x)
    }
}

#[must_use]
pub fn normal_cdf(z: f64) -> f64 {
    0.5 * erfc(-z / SQRT_2)
}

fn contributor_stats(c: &StackContributor) -> Result<(f64, f64), ToleranceError> {
    if !c.nominal.is_finite()
        || !c.half_tol.is_finite()
        || !c.sensitivity.is_finite()
        || !c.mean_shift.is_finite()
    {
        return Err(ToleranceError::NonFinite);
    }
    if c.half_tol < 0.0 {
        return Err(ToleranceError::NegativeTolerance {
            label: c.label.clone(),
        });
    }
    let (extra_mean, raw_sigma) = match c.distribution {
        Distribution::Normal { sigma_level } => {
            if !sigma_level.is_finite() || sigma_level <= 0.0 {
                return Err(ToleranceError::InvalidDistribution {
                    label: c.label.clone(),
                });
            }
            (0.0, c.half_tol / sigma_level)
        }
        Distribution::Uniform => (0.0, c.half_tol / SQRT_3),
        Distribution::Triangular => (0.0, c.half_tol / SQRT_6),
        Distribution::TruncatedNormal { sigma_level } => {
            if !sigma_level.is_finite() || sigma_level <= 0.0 {
                return Err(ToleranceError::InvalidDistribution {
                    label: c.label.clone(),
                });
            }
            let phi_k = INV_SQRT_2PI * (-0.5 * sigma_level * sigma_level).exp();
            let mass = 1.0 - erfc(sigma_level / SQRT_2);
            let var_factor = if mass > 0.0 {
                (1.0 - (2.0 * sigma_level * phi_k) / mass).max(0.0)
            } else {
                0.0
            };
            (0.0, (c.half_tol / sigma_level) * var_factor.sqrt())
        }
        Distribution::Rayleigh { scale } => {
            if !scale.is_finite() || scale < 0.0 {
                return Err(ToleranceError::InvalidDistribution {
                    label: c.label.clone(),
                });
            }
            let mean = scale * (PI * 0.5).sqrt();
            let sigma = scale * ((4.0 - PI) * 0.5).sqrt();
            (mean, sigma)
        }
    };
    let mean = c.sensitivity * (c.nominal + c.mean_shift + extra_mean);
    let sigma = c.sensitivity.abs() * raw_sigma;
    Ok((mean, sigma))
}

fn validate_spec(spec: &StackSpec) -> Result<(), ToleranceError> {
    if let Some(lsl) = spec.lsl
        && !lsl.is_finite()
    {
        return Err(ToleranceError::NonFinite);
    }
    if let Some(usl) = spec.usl
        && !usl.is_finite()
    {
        return Err(ToleranceError::NonFinite);
    }
    if let (Some(lsl), Some(usl)) = (spec.lsl, spec.usl)
        && usl <= lsl
    {
        return Err(ToleranceError::InvalidSpecLimits);
    }
    if let Some(overall) = spec.overall_sigma {
        if !overall.is_finite() {
            return Err(ToleranceError::NonFinite);
        }
        if overall < 0.0 {
            return Err(ToleranceError::NegativeOverallSigma);
        }
    }
    if let Some(target) = spec.target_cpk
        && !target.is_finite()
    {
        return Err(ToleranceError::NonFinite);
    }
    Ok(())
}

fn capability(
    mean: f64,
    sigma: f64,
    lsl: Option<f64>,
    usl: Option<f64>,
) -> (Option<f64>, Option<f64>) {
    let cp = match (lsl, usl) {
        (Some(lo), Some(hi)) => {
            if sigma > 0.0 {
                Some((hi - lo) / (6.0 * sigma))
            } else {
                Some(f64::INFINITY)
            }
        }
        _ => None,
    };
    let side = |gap: f64| -> f64 {
        if sigma > 0.0 {
            gap / (3.0 * sigma)
        } else if gap > 0.0 {
            f64::INFINITY
        } else if gap < 0.0 {
            f64::NEG_INFINITY
        } else {
            0.0
        }
    };
    let cpk = match (lsl, usl) {
        (Some(lo), Some(hi)) => Some(side(hi - mean).min(side(mean - lo))),
        (None, Some(hi)) => Some(side(hi - mean)),
        (Some(lo), None) => Some(side(mean - lo)),
        (None, None) => None,
    };
    (cp, cpk)
}

fn reject_ppm(mean: f64, sigma: f64, lsl: Option<f64>, usl: Option<f64>) -> f64 {
    if sigma.abs() <= 0.0 {
        let below = lsl.is_some_and(|lo| mean < lo);
        let above = usl.is_some_and(|hi| mean > hi);
        return if below || above { 1_000_000.0 } else { 0.0 };
    }
    let denom = sigma * SQRT_2;
    let p_low = lsl.map_or(0.0, |lo| 0.5 * erfc((mean - lo) / denom));
    let p_high = usl.map_or(0.0, |hi| 0.5 * erfc((hi - mean) / denom));
    ((p_low + p_high).clamp(0.0, 1.0)) * 1_000_000.0
}

fn correlated_variance(signed_sigmas: &[f64], corr: &[Vec<f64>]) -> Result<f64, ToleranceError> {
    let n = signed_sigmas.len();
    if corr.len() != n {
        return Err(ToleranceError::CorrelationShape { expected: n });
    }
    for (i, row) in corr.iter().enumerate() {
        if row.len() != n {
            return Err(ToleranceError::CorrelationShape { expected: n });
        }
        let diag = row.get(i).copied().unwrap_or(f64::NAN);
        if !diag.is_finite() || (diag - 1.0).abs() > 1e-12 {
            return Err(ToleranceError::CorrelationInvalid);
        }
        for (j, &rij) in row.iter().enumerate() {
            let rji = corr
                .get(j)
                .and_then(|r| r.get(i))
                .copied()
                .unwrap_or(f64::NAN);
            if !rij.is_finite() || rij.abs() > 1.0 + 1e-12 || (rij - rji).abs() > 1e-12 {
                return Err(ToleranceError::CorrelationInvalid);
            }
        }
    }
    let mut total = 0.0_f64;
    for (i, &si) in signed_sigmas.iter().enumerate() {
        let Some(row) = corr.get(i) else {
            continue;
        };
        for (j, &sj) in signed_sigmas.iter().enumerate() {
            let rij = row.get(j).copied().unwrap_or(0.0);
            total += si * sj * rij;
        }
    }
    if total < -1e-12 {
        return Err(ToleranceError::NegativeVariance);
    }
    Ok(total.max(0.0))
}

pub fn prove_tolerance_stack(
    contributors: &[StackContributor],
    spec: &StackSpec,
) -> Result<ToleranceStackReport, ToleranceError> {
    prove_tolerance_stack_impl(contributors, spec, None)
}

pub fn prove_tolerance_stack_correlated(
    contributors: &[StackContributor],
    spec: &StackSpec,
    correlation: &[Vec<f64>],
) -> Result<ToleranceStackReport, ToleranceError> {
    prove_tolerance_stack_impl(contributors, spec, Some(correlation))
}

fn prove_tolerance_stack_impl(
    contributors: &[StackContributor],
    spec: &StackSpec,
    correlation: Option<&[Vec<f64>]>,
) -> Result<ToleranceStackReport, ToleranceError> {
    validate_spec(spec)?;
    let mut nominal = 0.0_f64;
    let mut mean = 0.0_f64;
    let mut wc_half = 0.0_f64;
    let mut signed_sigmas = Vec::with_capacity(contributors.len());
    let mut items = Vec::with_capacity(contributors.len());
    let mut diag_variance = 0.0_f64;

    for c in contributors {
        let (c_mean, c_sigma) = contributor_stats(c)?;
        nominal += c.sensitivity * c.nominal;
        mean += c_mean;
        wc_half += c.sensitivity.abs() * c.half_tol;
        let var = c_sigma * c_sigma;
        diag_variance += var;
        signed_sigmas.push(if c.sensitivity.is_sign_negative() {
            -c_sigma
        } else {
            c_sigma
        });
        items.push((c.label.clone(), c_sigma, var));
    }

    let total_variance = match correlation {
        Some(corr) => correlated_variance(&signed_sigmas, corr)?,
        None => diag_variance,
    };
    let sigma = total_variance.sqrt();
    let overall_sigma = spec.overall_sigma.unwrap_or(sigma);
    let (cp, cpk) = capability(mean, sigma, spec.lsl, spec.usl);
    let (pp, ppk) = capability(mean, overall_sigma, spec.lsl, spec.usl);
    let ppm = reject_ppm(mean, sigma, spec.lsl, spec.usl);
    let yield_pct = (100.0 - ppm / 10_000.0).clamp(0.0, 100.0);

    let mut ranked: Vec<ContributorContribution> = items
        .into_iter()
        .map(|(label, c_sigma, variance)| ContributorContribution {
            label,
            sigma: c_sigma,
            variance,
            variance_share: if diag_variance > 0.0 {
                variance / diag_variance
            } else {
                0.0
            },
        })
        .collect();
    ranked.sort_by(|a, b| b.variance.total_cmp(&a.variance));

    let (passed, reason) = match (spec.target_cpk, cpk) {
        (Some(target), Some(actual)) if actual < target => (
            false,
            Some(format!("Cpk {actual:.4} < required {target:.4}")),
        ),
        _ => (true, None),
    };

    Ok(ToleranceStackReport {
        passed,
        nominal,
        mean,
        worst_case_low: nominal - wc_half,
        worst_case_high: nominal + wc_half,
        sigma,
        overall_sigma,
        rss_3sigma: 3.0 * sigma,
        rss_6sigma: 6.0 * sigma,
        cp,
        cpk,
        pp,
        ppk,
        reject_ppm: ppm,
        yield_pct,
        contributors: ranked,
        reason,
    })
}

struct NormalRng {
    state: u64,
    spare: Option<f64>,
}

impl NormalRng {
    fn new(seed: u64) -> Self {
        Self {
            state: seed,
            spare: None,
        }
    }

    fn next_unit(&mut self) -> f64 {
        self.state = self
            .state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        let bits = (self.state >> 11) | 1;
        f64::from(u32::try_from(bits >> 21).unwrap_or(1)) * INV_U32_MAX
    }

    fn next_normal(&mut self) -> f64 {
        if let Some(z) = self.spare.take() {
            return z;
        }
        let u1 = self.next_unit().max(1e-12);
        let u2 = self.next_unit();
        let r = (-2.0 * u1.ln()).sqrt();
        let (s, c) = (TAU * u2).sin_cos();
        self.spare = Some(r * s);
        r * c
    }
}

#[derive(Clone, Copy)]
enum PreparedDist {
    Normal {
        scale: f64,
    },
    Uniform {
        scale: f64,
    },
    Triangular {
        scale: f64,
    },
    TruncatedNormal {
        raw: f64,
        sigma_level: f64,
        sens: f64,
    },
    Rayleigh {
        scale: f64,
        sens: f64,
    },
}

#[derive(Clone, Copy)]
struct PreparedContributor {
    base: f64,
    dist: PreparedDist,
}

fn prepare_contributors(
    contributors: &[StackContributor],
) -> Result<Vec<PreparedContributor>, ToleranceError> {
    let mut prepared = Vec::with_capacity(contributors.len());
    for c in contributors {
        let (_, _) = contributor_stats(c)?;
        let base = c.sensitivity * (c.nominal + c.mean_shift);
        let dist = match c.distribution {
            Distribution::Normal { sigma_level } => PreparedDist::Normal {
                scale: c.sensitivity * (c.half_tol / sigma_level),
            },
            Distribution::Uniform => PreparedDist::Uniform {
                scale: c.sensitivity * c.half_tol,
            },
            Distribution::Triangular => PreparedDist::Triangular {
                scale: c.sensitivity * c.half_tol,
            },
            Distribution::TruncatedNormal { sigma_level } => PreparedDist::TruncatedNormal {
                raw: c.half_tol / sigma_level,
                sigma_level,
                sens: c.sensitivity,
            },
            Distribution::Rayleigh { scale } => PreparedDist::Rayleigh {
                scale,
                sens: c.sensitivity,
            },
        };
        prepared.push(PreparedContributor { base, dist });
    }
    Ok(prepared)
}

fn sample_prepared(p: PreparedContributor, rng: &mut NormalRng) -> f64 {
    let delta = match p.dist {
        PreparedDist::Normal { scale } => scale * rng.next_normal(),
        PreparedDist::Uniform { scale } => (2.0 * rng.next_unit() - 1.0) * scale,
        PreparedDist::Triangular { scale } => {
            let u = rng.next_unit();
            let t = if u < 0.5 {
                (2.0 * u).sqrt() - 1.0
            } else {
                1.0 - (2.0 * (1.0 - u)).sqrt()
            };
            t * scale
        }
        PreparedDist::TruncatedNormal {
            raw,
            sigma_level,
            sens,
        } => {
            let mut value = 0.0;
            for _ in 0..32 {
                let z = rng.next_normal();
                if z.abs() <= sigma_level {
                    value = sens * z * raw;
                    break;
                }
            }
            value
        }
        PreparedDist::Rayleigh { scale, sens } => {
            let u = rng.next_unit().max(1e-12);
            sens * scale * (-2.0 * u.ln()).sqrt()
        }
    };
    p.base + delta
}

fn percentile_index(len: usize, p_ppm: u64) -> usize {
    let last = len.saturating_sub(1);
    let max_idx = u64::try_from(last).unwrap_or(u64::MAX);
    let idx = u128::from(max_idx) * u128::from(p_ppm.min(1_000_000)) / 1_000_000;
    usize::try_from(idx).unwrap_or(last)
}

fn select_quantiles(values: &mut [f64]) -> (f64, f64, f64) {
    let len = values.len();
    if len == 0 {
        return (0.0, 0.0, 0.0);
    }
    let idx_lo = percentile_index(len, 1_350);
    let idx_mid = percentile_index(len, 500_000);
    let idx_hi = percentile_index(len, 998_650);

    let (left, mid_ref, right) = values.select_nth_unstable_by(idx_mid, f64::total_cmp);
    let p50 = *mid_ref;
    let p0_135 = if idx_lo < idx_mid && !left.is_empty() {
        let (_, lo_ref, _) = left.select_nth_unstable_by(idx_lo, f64::total_cmp);
        *lo_ref
    } else {
        p50
    };
    let p99_865 = if idx_hi > idx_mid && !right.is_empty() {
        let rel = idx_hi - idx_mid - 1;
        let (_, hi_ref, _) = right.select_nth_unstable_by(rel, f64::total_cmp);
        *hi_ref
    } else {
        p50
    };
    (p0_135, p50, p99_865)
}

pub fn monte_carlo_stack(
    contributors: &[StackContributor],
    spec: &StackSpec,
    samples: usize,
    seed: u64,
) -> Result<MonteCarloSummary, ToleranceError> {
    validate_spec(spec)?;
    let prepared = prepare_contributors(contributors)?;
    let n = samples.max(1);
    let mut rng = NormalRng::new(seed);
    let mut values = Vec::with_capacity(n);
    let mut rejects = 0_usize;
    let lsl = spec.lsl;
    let usl = spec.usl;
    for _ in 0..n {
        let mut total = 0.0;
        for &p in &prepared {
            total += sample_prepared(p, &mut rng);
        }
        let below = lsl.is_some_and(|lo| total < lo);
        let above = usl.is_some_and(|hi| total > hi);
        if below || above {
            rejects += 1;
        }
        values.push(total);
    }
    let (p0_135, p50, p99_865) = select_quantiles(&mut values);
    let denom = f64::from(u32::try_from(n).unwrap_or(u32::MAX));
    let rej_f = f64::from(u32::try_from(rejects).unwrap_or(u32::MAX));
    let rej_ppm = (rej_f / denom) * 1_000_000.0;
    Ok(MonteCarloSummary {
        samples: n,
        seed,
        p0_135,
        p50,
        p99_865,
        reject_ppm: rej_ppm,
        yield_pct: (100.0 - rej_ppm / 10_000.0).clamp(0.0, 100.0),
    })
}

#[cfg(test)]
#[path = "tolerance.test.rs"]
mod tests;
