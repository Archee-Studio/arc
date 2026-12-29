use crate::math::error::MathError;
use crate::math::interval::Interval;

const SPLITMIX_INCREMENT: u64 = 0x9e37_79b9_7f4a_7c15;
const SPLITMIX_MUL_A: u64 = 0xbf58_476d_1ce4_e5b9;
const SPLITMIX_MUL_B: u64 = 0x94d0_49bb_1331_11eb;
const TOKEN_PREFIX: &str = "at010_";
const UNIT_SCALE: f64 = f64::from_bits(0x3ca0_0000_0000_0000);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tape {
    seed: u64,
    state: u64,
    draws: u64,
}

impl Tape {
    #[must_use]
    pub const fn new(seed: u64) -> Self {
        Self {
            seed,
            state: seed,
            draws: 0,
        }
    }

    #[must_use]
    pub const fn seed(&self) -> u64 {
        self.seed
    }

    #[must_use]
    pub const fn draws(&self) -> u64 {
        self.draws
    }

    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(SPLITMIX_INCREMENT);
        self.draws = self.draws.wrapping_add(1);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(SPLITMIX_MUL_A);
        z = (z ^ (z >> 27)).wrapping_mul(SPLITMIX_MUL_B);
        z ^ (z >> 31)
    }

    pub fn next_f64_unit(&mut self) -> f64 {
        let bits = self.next_u64() >> 11;
        let mantissa = u32::try_from(bits & 0xFFFF_FFFF).unwrap_or(0);
        let hi = u32::try_from(bits >> 32).unwrap_or(0);
        let scale_hi = f64::from(hi) * f64::from(1_u32 << 20) * 4096.0;
        (scale_hi + f64::from(mantissa)) * UNIT_SCALE
    }

    pub fn next_in_interval(&mut self, iv: Interval) -> f64 {
        let u = self.next_f64_unit();
        let span = iv.hi() - iv.lo();
        let raw = if span.is_finite() {
            iv.lo() + u * span
        } else {
            (1.0 - u) * iv.lo() + u * iv.hi()
        };
        raw.clamp(iv.lo(), iv.hi())
    }

    pub fn next_range_u64(&mut self, bound: u64) -> Option<u64> {
        if bound == 0 {
            return None;
        }
        let threshold = bound.wrapping_neg() % bound;
        loop {
            let r = self.next_u64();
            if r >= threshold {
                return Some(r % bound);
            }
        }
    }

    #[must_use]
    pub fn replay_token(&self) -> String {
        format!("{TOKEN_PREFIX}{:016x}_{:016x}", self.seed, self.draws)
    }

    pub fn from_replay_token(token: &str) -> Result<Self, MathError> {
        let rest = token
            .strip_prefix(TOKEN_PREFIX)
            .ok_or_else(|| MathError::InvalidReplayToken {
                token: token.to_owned(),
            })?;
        let (seed_hex, draws_hex) =
            rest.split_once('_')
                .ok_or_else(|| MathError::InvalidReplayToken {
                    token: token.to_owned(),
                })?;
        if seed_hex.len() != 16 || draws_hex.len() != 16 {
            return Err(MathError::InvalidReplayToken {
                token: token.to_owned(),
            });
        }
        if !seed_hex.bytes().all(|b| b.is_ascii_hexdigit())
            || !draws_hex.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Err(MathError::InvalidReplayToken {
                token: token.to_owned(),
            });
        }
        let seed = u64::from_str_radix(seed_hex, 16).map_err(|err| {
            let _ = err;
            MathError::InvalidReplayToken {
                token: token.to_owned(),
            }
        })?;
        let draws = u64::from_str_radix(draws_hex, 16).map_err(|err| {
            let _ = err;
            MathError::InvalidReplayToken {
                token: token.to_owned(),
            }
        })?;
        let state = seed.wrapping_add(draws.wrapping_mul(SPLITMIX_INCREMENT));
        Ok(Self { seed, state, draws })
    }
}

pub fn shrink_interval_counterexample<F>(
    failing: &[f64],
    domain: &[Interval],
    max_steps: usize,
    mut predicate_fails: F,
) -> Result<Vec<f64>, MathError>
where
    F: FnMut(&[f64]) -> bool,
{
    if failing.len() != domain.len() {
        return Err(MathError::InvalidDimension {
            expected: domain.len(),
            actual: failing.len(),
        });
    }
    let mut best = failing.to_vec();
    let mut steps = 0usize;
    for (idx, &iv) in domain.iter().enumerate() {
        if steps >= max_steps {
            break;
        }
        let anchor = if iv.contains(0.0) { 0.0 } else { iv.midpoint() };
        let Some(&orig) = best.get(idx) else {
            continue;
        };
        if (orig - anchor).abs() == 0.0 {
            continue;
        }
        let mut trial = best.clone();
        if let Some(slot) = trial.get_mut(idx) {
            *slot = anchor;
        }
        steps = steps.saturating_add(1);
        if predicate_fails(&trial) {
            best = trial;
            continue;
        }
        let mut safe = anchor;
        let mut bad = orig;
        while steps < max_steps {
            let span = bad - safe;
            let mid = if span.is_finite() {
                safe + 0.5 * span
            } else {
                0.5 * safe + 0.5 * bad
            };
            if mid == safe || mid == bad {
                break;
            }
            let mut probe = best.clone();
            if let Some(slot) = probe.get_mut(idx) {
                *slot = mid;
            }
            steps = steps.saturating_add(1);
            if predicate_fails(&probe) {
                bad = mid;
                best = probe;
            } else {
                safe = mid;
            }
        }
    }
    Ok(best)
}
