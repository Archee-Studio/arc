use core::f64::consts::PI;

use crate::math::error::MathError;
use crate::math::interval::Interval;
use crate::math::tape::Tape;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ToleranceBand {
    pub nominal: f64,
    pub upper: f64,
    pub lower: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StackupTerm {
    pub sensitivity: f64,
    pub band: ToleranceBand,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MonteCarloReport {
    pub mean: f64,
    pub std_dev: f64,
    pub min: f64,
    pub max: f64,
    pub cp: f64,
    pub cpk: f64,
    pub in_spec_count: usize,
    pub total_samples: usize,
    pub replay_token: String,
}

fn validate_band(band: ToleranceBand) -> Result<(), MathError> {
    if !band.nominal.is_finite() || !band.upper.is_finite() || !band.lower.is_finite() {
        return Err(MathError::NonFinite);
    }
    if band.upper < band.lower {
        return Err(MathError::InvalidInterval {
            lo: band.lower,
            hi: band.upper,
        });
    }
    let lo = band.nominal + band.lower;
    let hi = band.nominal + band.upper;
    if !lo.is_finite() || !hi.is_finite() {
        return Err(MathError::NonFinite);
    }
    Ok(())
}

fn u64_to_f64(value: u64) -> f64 {
    let lo = u32::try_from(value & 0xFFFF_FFFF).unwrap_or(0);
    let hi = u32::try_from(value >> 32).unwrap_or(0);
    let scale_hi = f64::from(hi) * f64::from(1_u32 << 20) * 4096.0;
    scale_hi + f64::from(lo)
}

fn next_standard_normal(tape: &mut Tape, spare: &mut Option<f64>) -> f64 {
    if let Some(z) = spare.take() {
        return z;
    }
    let u1 = tape.next_f64_unit().max(f64::MIN_POSITIVE);
    let u2 = tape.next_f64_unit();
    let mag = (-2.0 * u1.ln()).sqrt();
    let angle = 2.0 * PI * u2;
    *spare = Some(mag * angle.sin());
    mag * angle.cos()
}

impl ToleranceBand {
    pub fn symmetric(nom: f64, tol: f64) -> Result<Self, MathError> {
        if !nom.is_finite() || !tol.is_finite() {
            return Err(MathError::NonFinite);
        }
        if tol < 0.0 {
            return Err(MathError::InvalidInterval { lo: -tol, hi: tol });
        }
        Ok(Self {
            nominal: nom,
            upper: tol,
            lower: -tol,
        })
    }

    pub fn asymmetric(nom: f64, upper: f64, lower: f64) -> Result<Self, MathError> {
        if !nom.is_finite() || !upper.is_finite() || !lower.is_finite() {
            return Err(MathError::NonFinite);
        }
        if upper < lower {
            return Err(MathError::InvalidInterval {
                lo: lower,
                hi: upper,
            });
        }
        Ok(Self {
            nominal: nom,
            upper,
            lower,
        })
    }

    pub fn from_limits(min: f64, max: f64) -> Result<Self, MathError> {
        if !min.is_finite() || !max.is_finite() {
            return Err(MathError::NonFinite);
        }
        if max < min {
            return Err(MathError::InvalidInterval { lo: min, hi: max });
        }
        let half_span = 0.5 * (max - min);
        let mid = if half_span.is_finite() {
            min + half_span
        } else {
            0.5 * min + 0.5 * max
        };
        let upper = max - mid;
        let lower = min - mid;
        if !mid.is_finite() || !upper.is_finite() || !lower.is_finite() {
            return Err(MathError::NonFinite);
        }
        Ok(Self {
            nominal: mid,
            upper,
            lower,
        })
    }

    #[must_use]
    pub fn to_interval(self) -> Interval {
        let lo = (self.nominal + self.lower).next_down();
        let hi = (self.nominal + self.upper).next_up();
        Interval::new(lo, hi).unwrap_or(Interval::ZERO)
    }

    #[must_use]
    pub fn width(self) -> f64 {
        self.upper - self.lower
    }

    #[must_use]
    pub fn midpoint(self) -> f64 {
        self.nominal + 0.5 * (self.upper + self.lower)
    }
}

pub fn worst_case_stackup(terms: &[StackupTerm]) -> Result<ToleranceBand, MathError> {
    let mut acc = Interval::ZERO;
    for term in terms {
        if !term.sensitivity.is_finite() {
            return Err(MathError::NonFinite);
        }
        validate_band(term.band)?;
        let sens_iv = Interval::point(term.sensitivity)?;
        let term_iv = term.band.to_interval();
        acc = acc + sens_iv * term_iv;
    }
    if !acc.lo().is_finite() || !acc.hi().is_finite() {
        return Err(MathError::NonFinite);
    }
    ToleranceBand::from_limits(acc.lo(), acc.hi())
}

pub fn rss_stackup(
    terms: &[StackupTerm],
    sigma: f64,
    shift_factor: f64,
) -> Result<ToleranceBand, MathError> {
    if !sigma.is_finite() || !shift_factor.is_finite() {
        return Err(MathError::NonFinite);
    }
    if sigma <= 0.0 || shift_factor <= 0.0 {
        return Err(MathError::DomainError { op: "rss_stackup" });
    }
    let mut mean = 0.0_f64;
    let mut max_contrib = 0.0_f64;
    for term in terms {
        if !term.sensitivity.is_finite() {
            return Err(MathError::NonFinite);
        }
        validate_band(term.band)?;
        mean += term.sensitivity * term.band.midpoint();
        let half_tol = 0.5 * term.band.width();
        let contrib = (term.sensitivity * half_tol).abs();
        if !contrib.is_finite() {
            return Err(MathError::NonFinite);
        }
        if contrib > max_contrib {
            max_contrib = contrib;
        }
    }
    if !mean.is_finite() {
        return Err(MathError::NonFinite);
    }
    if max_contrib == 0.0 {
        return ToleranceBand::symmetric(mean, 0.0);
    }
    let mut scaled_sq = 0.0_f64;
    for term in terms {
        let half_tol = 0.5 * term.band.width();
        let scaled = (term.sensitivity * half_tol).abs() / max_contrib;
        scaled_sq += scaled * scaled;
    }
    let rss_half = shift_factor * (sigma / 3.0) * max_contrib * scaled_sq.sqrt();
    if !rss_half.is_finite() {
        return Err(MathError::NonFinite);
    }
    ToleranceBand::symmetric(mean, rss_half)
}

pub fn monte_carlo_stackup(
    terms: &[StackupTerm],
    samples: usize,
    seed: u64,
    spec_limits: (f64, f64),
) -> Result<MonteCarloReport, MathError> {
    if samples == 0 {
        return Err(MathError::DomainError {
            op: "monte_carlo_stackup",
        });
    }
    let (lsl, usl) = spec_limits;
    if !lsl.is_finite() || !usl.is_finite() {
        return Err(MathError::NonFinite);
    }
    if usl <= lsl {
        return Err(MathError::InvalidInterval { lo: lsl, hi: usl });
    }
    let mut params = Vec::with_capacity(terms.len());
    for term in terms {
        if !term.sensitivity.is_finite() {
            return Err(MathError::NonFinite);
        }
        validate_band(term.band)?;
        let mean_i = term.band.midpoint();
        let sigma_i = term.band.width() / 6.0;
        params.push((term.sensitivity, mean_i, sigma_i));
    }

    let mut tape = Tape::new(seed);
    let mut spare = None;
    let mut mean = 0.0_f64;
    let mut m2 = 0.0_f64;
    let mut min_val = 0.0_f64;
    let mut max_val = 0.0_f64;
    let mut in_spec_count = 0_usize;

    for idx in 0..samples {
        let mut y = 0.0_f64;
        for &(sens, mean_i, sigma_i) in &params {
            let draw = if sigma_i == 0.0 {
                mean_i
            } else {
                mean_i + sigma_i * next_standard_normal(&mut tape, &mut spare)
            };
            y += sens * draw;
        }
        if !y.is_finite() {
            return Err(MathError::NonFinite);
        }
        if idx == 0 {
            min_val = y;
            max_val = y;
        } else {
            if y < min_val {
                min_val = y;
            }
            if y > max_val {
                max_val = y;
            }
        }
        if y >= lsl && y <= usl {
            in_spec_count = in_spec_count.saturating_add(1);
        }
        let n_u64 = u64::try_from(idx.saturating_add(1)).unwrap_or(u64::MAX);
        let n_f64 = u64_to_f64(n_u64);
        let delta = y - mean;
        mean += delta / n_f64;
        let delta2 = y - mean;
        m2 += delta * delta2;
    }

    let std_dev = if samples > 1 {
        let denom_u64 = u64::try_from(samples.saturating_sub(1)).unwrap_or(1);
        (m2 / u64_to_f64(denom_u64)).max(0.0).sqrt()
    } else {
        0.0
    };
    let (cp, cpk) = if std_dev > 0.0 {
        let cp_val = (usl - lsl) / (6.0 * std_dev);
        let cpk_upper = (usl - mean) / (3.0 * std_dev);
        let cpk_lower = (mean - lsl) / (3.0 * std_dev);
        (cp_val, cpk_upper.min(cpk_lower))
    } else if mean >= lsl && mean <= usl {
        (f64::INFINITY, f64::INFINITY)
    } else {
        (f64::INFINITY, f64::NEG_INFINITY)
    };

    Ok(MonteCarloReport {
        mean,
        std_dev,
        min: min_val,
        max: max_val,
        cp,
        cpk,
        in_spec_count,
        total_samples: samples,
        replay_token: tape.replay_token(),
    })
}

pub fn bonus_tolerance(
    actual_size: f64,
    mmc_size: f64,
    lmc_size: f64,
    is_internal: bool,
    use_lmc: bool,
) -> Result<f64, MathError> {
    if !actual_size.is_finite() || !mmc_size.is_finite() || !lmc_size.is_finite() {
        return Err(MathError::NonFinite);
    }
    if is_internal {
        if mmc_size > lmc_size {
            return Err(MathError::InvalidInterval {
                lo: mmc_size,
                hi: lmc_size,
            });
        }
        if actual_size < mmc_size || actual_size > lmc_size {
            return Err(MathError::DomainError {
                op: "bonus_tolerance",
            });
        }
        let bonus = if use_lmc {
            lmc_size - actual_size
        } else {
            actual_size - mmc_size
        };
        Ok(bonus)
    } else {
        if lmc_size > mmc_size {
            return Err(MathError::InvalidInterval {
                lo: lmc_size,
                hi: mmc_size,
            });
        }
        if actual_size < lmc_size || actual_size > mmc_size {
            return Err(MathError::DomainError {
                op: "bonus_tolerance",
            });
        }
        let bonus = if use_lmc {
            actual_size - lmc_size
        } else {
            mmc_size - actual_size
        };
        Ok(bonus)
    }
}

pub fn virtual_condition(
    mmc_size: f64,
    geom_tol: f64,
    is_internal: bool,
) -> Result<f64, MathError> {
    if !mmc_size.is_finite() || !geom_tol.is_finite() {
        return Err(MathError::NonFinite);
    }
    if geom_tol < 0.0 {
        return Err(MathError::DomainError {
            op: "virtual_condition",
        });
    }
    let result = if is_internal {
        mmc_size - geom_tol
    } else {
        mmc_size + geom_tol
    };
    if !result.is_finite() {
        return Err(MathError::NonFinite);
    }
    Ok(result)
}
