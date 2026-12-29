use std::f64::consts::TAU;

use crate::back::solve::error::SolveError;

pub const DEFAULT_MC_SAMPLES: usize = 10_000;
pub const DEFAULT_MC_SEED: u64 = 0x9E37_79B9_7F4A_7C15;

#[derive(Clone, Debug, PartialEq)]
pub struct StackContrib {
    pub name: String,
    pub nominal: f64,
    pub tol_plus: f64,
    pub tol_minus: f64,
    pub sensitivity: f64,
    pub sigma_level: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct StackupSpec {
    pub target_min: f64,
    pub target_max: f64,
    pub contribs: Vec<StackContrib>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct StackupReport {
    pub mean: f64,
    pub wc_min: f64,
    pub wc_max: f64,
    pub wc_pass: bool,
    pub rss_sigma: f64,
    pub rss_min: f64,
    pub rss_max: f64,
    pub rss_pass: bool,
    pub mc_samples: usize,
    pub mc_mean: f64,
    pub mc_sigma: f64,
    pub cp: f64,
    pub cpk: f64,
    pub yield_pct: f64,
    pub ppm_defect: f64,
    pub p00135: f64,
    pub p99865: f64,
}

struct XorShift64Star {
    state: u64,
    spare: Option<f64>,
}

impl XorShift64Star {
    fn new(seed: u64) -> Self {
        let state = if seed == 0 { DEFAULT_MC_SEED } else { seed };
        Self { state, spare: None }
    }

    fn next_u64(&mut self) -> u64 {
        let mut x = self.state;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.state = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn next_open_unit(&mut self) -> f64 {
        let bits = self.next_u64();
        let hi = u32::try_from(bits >> 32).unwrap_or(0);
        let lo = u32::try_from((bits >> 11) & 0x001F_FFFF).unwrap_or(0);
        let num = f64::from(hi) * 2_097_152.0 + f64::from(lo);
        (num + 0.5) * (1.0 / 9_007_199_254_740_992.0)
    }

    fn next_normal(&mut self) -> f64 {
        if let Some(z) = self.spare.take() {
            return z;
        }
        let u1 = self.next_open_unit();
        let u2 = self.next_open_unit();
        let r = (-2.0 * u1.ln()).sqrt();
        let theta = TAU * u2;
        let z0 = r * theta.cos();
        let z1 = r * theta.sin();
        self.spare = Some(z1);
        z0
    }
}

fn usize_to_f64(value: usize) -> f64 {
    let mut rem = u64::try_from(value).unwrap_or(u64::MAX);
    let mut scale = 1.0_f64;
    let mut acc = 0.0_f64;
    while rem > 0 {
        let chunk = u32::try_from(rem & 0xFFFF_FFFF).unwrap_or(0);
        acc += f64::from(chunk) * scale;
        rem >>= 32;
        scale *= 4_294_967_296.0;
    }
    acc
}

fn percentile_rational(sorted: &[f64], numer: u128, denom: u128) -> f64 {
    let Some(last) = sorted.len().checked_sub(1) else {
        return f64::NAN;
    };
    let last_u128 = u128::try_from(last).unwrap_or(0);
    let scaled = last_u128.saturating_mul(numer);
    let lo_idx = usize::try_from(scaled / denom).unwrap_or(last);
    let rem = scaled % denom;
    let lo_val = sorted.get(lo_idx).copied().unwrap_or(f64::NAN);
    if rem == 0 || lo_idx >= last {
        return lo_val;
    }
    let hi_val = sorted.get(lo_idx.saturating_add(1)).copied().unwrap_or(lo_val);
    let frac_num = u32::try_from(rem).unwrap_or(0);
    let frac_den = u32::try_from(denom).unwrap_or(1);
    let frac = f64::from(frac_num) / f64::from(frac_den);
    lo_val + frac * (hi_val - lo_val)
}

fn validate_spec(spec: &StackupSpec, samples: usize) -> Result<(), SolveError> {
    if samples == 0 {
        return Err(SolveError::InvalidStackup {
            detail: "sample count must be greater than zero".to_owned(),
        });
    }
    if !spec.target_min.is_finite()
        || !spec.target_max.is_finite()
        || spec.target_min > spec.target_max
    {
        return Err(SolveError::InvalidStackup {
            detail: format!("invalid target range [{}, {}]", spec.target_min, spec.target_max),
        });
    }
    for c in &spec.contribs {
        if !c.nominal.is_finite()
            || !c.tol_plus.is_finite()
            || !c.tol_minus.is_finite()
            || !c.sensitivity.is_finite()
            || !c.sigma_level.is_finite()
        {
            return Err(SolveError::InvalidStackup {
                detail: format!("non-finite parameter in contributor '{}'", c.name),
            });
        }
        if c.tol_plus < 0.0 || c.tol_minus < 0.0 {
            return Err(SolveError::InvalidStackup {
                detail: format!("negative tolerance in contributor '{}'", c.name),
            });
        }
        if c.sigma_level <= 0.0 {
            return Err(SolveError::InvalidStackup {
                detail: format!("sigma_level must be positive in contributor '{}'", c.name),
            });
        }
    }
    Ok(())
}

pub fn analyze_stackup(spec: &StackupSpec) -> Result<StackupReport, SolveError> {
    analyze_stackup_with_config(spec, DEFAULT_MC_SAMPLES, DEFAULT_MC_SEED)
}

pub fn analyze_stackup_with_config(
    spec: &StackupSpec,
    samples: usize,
    seed: u64,
) -> Result<StackupReport, SolveError> {
    validate_spec(spec, samples)?;

    let mut mean = 0.0_f64;
    let mut wc_min = 0.0_f64;
    let mut wc_max = 0.0_f64;
    let mut var_sum = 0.0_f64;
    let mut term_params = Vec::with_capacity(spec.contribs.len());

    for c in &spec.contribs {
        let half = 0.5 * (c.tol_plus + c.tol_minus);
        let center = c.nominal + 0.5 * (c.tol_plus - c.tol_minus);
        let scaled_mean = c.sensitivity * center;
        let sigma_i = c.sensitivity.abs() * (half / c.sigma_level);
        mean += scaled_mean;
        var_sum += sigma_i * sigma_i;

        let lo_raw = c.nominal - c.tol_minus;
        let hi_raw = c.nominal + c.tol_plus;
        if c.sensitivity >= 0.0 {
            wc_min += c.sensitivity * lo_raw;
            wc_max += c.sensitivity * hi_raw;
        } else {
            wc_min += c.sensitivity * hi_raw;
            wc_max += c.sensitivity * lo_raw;
        }
        term_params.push((scaled_mean, sigma_i));
    }

    let rss_sigma = var_sum.sqrt();
    let rss_min = mean - 3.0 * rss_sigma;
    let rss_max = mean + 3.0 * rss_sigma;
    let wc_pass = wc_min >= spec.target_min && wc_max <= spec.target_max;
    let rss_pass = rss_min >= spec.target_min && rss_max <= spec.target_max;

    let mut rng = XorShift64Star::new(seed);
    let mut mc_vals = Vec::with_capacity(samples);
    let mut in_spec = 0_usize;
    let mut sum = 0.0_f64;

    for _ in 0..samples {
        let mut draw = 0.0_f64;
        for &(t_mean, t_sigma) in &term_params {
            draw += t_mean + t_sigma * rng.next_normal();
        }
        if draw >= spec.target_min && draw <= spec.target_max {
            in_spec = in_spec.saturating_add(1);
        }
        sum += draw;
        mc_vals.push(draw);
    }

    let n_f64 = usize_to_f64(samples);
    let mc_mean = sum / n_f64;
    let mc_sigma = if samples > 1 {
        let mut sq_sum = 0.0_f64;
        for &v in &mc_vals {
            let d = v - mc_mean;
            sq_sum += d * d;
        }
        (sq_sum / usize_to_f64(samples.saturating_sub(1))).sqrt()
    } else {
        0.0
    };

    mc_vals.sort_by(f64::total_cmp);
    let p00135 = percentile_rational(&mc_vals, 135, 100_000);
    let p99865 = percentile_rational(&mc_vals, 99_865, 100_000);

    let spec_width = spec.target_max - spec.target_min;
    let cp = if mc_sigma > 0.0 {
        spec_width / (6.0 * mc_sigma)
    } else if wc_pass {
        f64::INFINITY
    } else {
        0.0
    };
    let cpu = if mc_sigma > 0.0 {
        (spec.target_max - mc_mean) / (3.0 * mc_sigma)
    } else if mc_mean <= spec.target_max {
        f64::INFINITY
    } else {
        f64::NEG_INFINITY
    };
    let cpl = if mc_sigma > 0.0 {
        (mc_mean - spec.target_min) / (3.0 * mc_sigma)
    } else if mc_mean >= spec.target_min {
        f64::INFINITY
    } else {
        f64::NEG_INFINITY
    };
    let cpk = cpu.min(cpl);

    let yield_frac = usize_to_f64(in_spec) / n_f64;
    let yield_pct = yield_frac * 100.0;
    let ppm_defect = (1.0 - yield_frac) * 1_000_000.0;

    Ok(StackupReport {
        mean,
        wc_min,
        wc_max,
        wc_pass,
        rss_sigma,
        rss_min,
        rss_max,
        rss_pass,
        mc_samples: samples,
        mc_mean,
        mc_sigma,
        cp,
        cpk,
        yield_pct,
        ppm_defect,
        p00135,
        p99865,
    })
}

#[cfg(test)]
mod tests {
    use super::{DEFAULT_MC_SAMPLES, StackContrib, StackupSpec, analyze_stackup};
    use crate::back::solve::error::SolveError;

    #[test]
    fn matches_textbook_three_dim_rss_and_high_cpk_yield() {
        let spec = StackupSpec {
            target_min: 59.76,
            target_max: 60.24,
            contribs: vec![
                StackContrib {
                    name: "a".to_owned(),
                    nominal: 10.0,
                    tol_plus: 0.1,
                    tol_minus: 0.1,
                    sensitivity: 1.0,
                    sigma_level: 3.0,
                },
                StackContrib {
                    name: "b".to_owned(),
                    nominal: 20.0,
                    tol_plus: 0.1,
                    tol_minus: 0.1,
                    sensitivity: 1.0,
                    sigma_level: 3.0,
                },
                StackContrib {
                    name: "c".to_owned(),
                    nominal: 30.0,
                    tol_plus: 0.1,
                    tol_minus: 0.1,
                    sensitivity: 1.0,
                    sigma_level: 3.0,
                },
            ],
        };
        let res = analyze_stackup(&spec);
        assert!(res.is_ok());
        if let Ok(report) = res {
            let expected_half_rss = (3.0_f64).sqrt() * 0.1;
            let expected_sigma = expected_half_rss / 3.0;
            assert!((report.mean - 60.0).abs() < 1e-12);
            assert!((report.wc_min - 59.7).abs() < 1e-12);
            assert!((report.wc_max - 60.3).abs() < 1e-12);
            assert!(!report.wc_pass);
            assert!((report.rss_sigma - expected_sigma).abs() < 1e-12);
            assert!((report.rss_min - (60.0 - expected_half_rss)).abs() < 1e-12);
            assert!((report.rss_max - (60.0 + expected_half_rss)).abs() < 1e-12);
            assert!(report.rss_pass);
            assert_eq!(report.mc_samples, DEFAULT_MC_SAMPLES);
            assert!((report.mc_mean - 60.0).abs() < 0.01);
            assert!((report.mc_sigma - expected_sigma).abs() < 0.005);
            assert!(report.cp >= 1.33);
            assert!(report.cpk >= 1.33);
            assert!(report.yield_pct > 99.99);
            assert!(report.ppm_defect < 100.0);
            assert!((report.p00135 - report.rss_min).abs() < 0.03);
            assert!((report.p99865 - report.rss_max).abs() < 0.03);
        }
    }

    #[test]
    fn is_deterministic_and_handles_negative_sensitivity() {
        let spec = StackupSpec {
            target_min: 1.5,
            target_max: 2.5,
            contribs: vec![
                StackContrib {
                    name: "hole".to_owned(),
                    nominal: 12.0,
                    tol_plus: 0.1,
                    tol_minus: 0.0,
                    sensitivity: 1.0,
                    sigma_level: 3.0,
                },
                StackContrib {
                    name: "shaft".to_owned(),
                    nominal: 10.0,
                    tol_plus: 0.0,
                    tol_minus: 0.1,
                    sensitivity: -1.0,
                    sigma_level: 3.0,
                },
            ],
        };
        let r1 = analyze_stackup(&spec);
        let r2 = analyze_stackup(&spec);
        assert!(r1.is_ok() && r2.is_ok());
        if let (Ok(r1), Ok(r2)) = (r1, r2) {
            assert_eq!(r1, r2);
            assert!((r1.mean - 2.1).abs() < 1e-12);
            assert!((r1.wc_min - 2.0).abs() < 1e-12);
            assert!((r1.wc_max - 2.2).abs() < 1e-12);
            assert!(r1.wc_pass);
        }
    }

    #[test]
    fn rejects_invalid_sigma_level() {
        let spec = StackupSpec {
            target_min: 0.0,
            target_max: 1.0,
            contribs: vec![StackContrib {
                name: "bad".to_owned(),
                nominal: 0.5,
                tol_plus: 0.1,
                tol_minus: 0.1,
                sensitivity: 1.0,
                sigma_level: 0.0,
            }],
        };
        assert!(matches!(
            analyze_stackup(&spec),
            Err(SolveError::InvalidStackup { .. })
        ));
    }
}
