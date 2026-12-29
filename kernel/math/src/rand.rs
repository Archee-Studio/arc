use core::f64::consts::PI;

const SPLITMIX_INCREMENT: u64 = 0x9e37_79b9_7f4a_7c15;
const SPLITMIX_MUL_A: u64 = 0xbf58_476d_1ce4_e5b9;
const SPLITMIX_MUL_B: u64 = 0x94d0_49bb_1331_11eb;

const PCG_MULTIPLIER: u64 = 6_364_136_223_846_793_005;
const PCG_DEFAULT_STREAM: u64 = 0xda3e_39cb_94b9_5bdb;

const UNIT_SCALE: f64 = f64::from_bits(0x3ca0_0000_0000_0000);

fn u64_to_unit_f64(value: u64) -> f64 {
    let bits = value >> 11;
    let lo = u32::try_from(bits & 0xFFFF_FFFF).unwrap_or(0);
    let hi = u32::try_from(bits >> 32).unwrap_or(0);
    let scale_hi = f64::from(hi) * f64::from(1_u32 << 20) * 4096.0;
    (scale_hi + f64::from(lo)) * UNIT_SCALE
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SplitMix64 {
    state: u64,
}

impl SplitMix64 {
    #[must_use]
    pub const fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(SPLITMIX_INCREMENT);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(SPLITMIX_MUL_A);
        z = (z ^ (z >> 27)).wrapping_mul(SPLITMIX_MUL_B);
        z ^ (z >> 31)
    }

    pub fn next_f64(&mut self) -> f64 {
        u64_to_unit_f64(self.next_u64())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pcg32 {
    state: u64,
    inc: u64,
}

impl Pcg32 {
    #[must_use]
    pub fn new(seed: u64) -> Self {
        Self::with_stream(seed, PCG_DEFAULT_STREAM)
    }

    #[must_use]
    pub fn with_stream(seed: u64, stream: u64) -> Self {
        let inc = (stream << 1) | 1;
        let mut rng = Self { state: 0, inc };
        let _ = rng.next_u32();
        rng.state = rng.state.wrapping_add(seed);
        let _ = rng.next_u32();
        rng
    }

    pub fn next_u32(&mut self) -> u32 {
        let old_state = self.state;
        self.state = old_state
            .wrapping_mul(PCG_MULTIPLIER)
            .wrapping_add(self.inc);
        let xorshifted_u64 = ((old_state >> 18) ^ old_state) >> 27;
        let xorshifted = u32::try_from(xorshifted_u64 & 0xFFFF_FFFF).unwrap_or(0);
        let rot = u32::try_from(old_state >> 59).unwrap_or(0);
        xorshifted.rotate_right(rot)
    }

    pub fn next_u64(&mut self) -> u64 {
        let hi = u64::from(self.next_u32());
        let lo = u64::from(self.next_u32());
        (hi << 32) | lo
    }

    pub fn next_f64(&mut self) -> f64 {
        u64_to_unit_f64(self.next_u64())
    }

    pub fn range_f64(&mut self, lo: f64, hi: f64) -> f64 {
        if !lo.is_finite() || !hi.is_finite() {
            return 0.0;
        }
        if hi <= lo {
            return lo;
        }
        let u = self.next_f64();
        let span = hi - lo;
        let raw = if span.is_finite() {
            lo + u * span
        } else {
            (1.0 - u) * lo + u * hi
        };
        let upper = hi.next_down();
        let bounded = if upper >= lo {
            raw.clamp(lo, upper)
        } else {
            lo
        };
        if bounded.is_finite() { bounded } else { lo }
    }

    pub fn normal_f64(&mut self, mean: f64, std_dev: f64) -> f64 {
        if !mean.is_finite() || !std_dev.is_finite() {
            return 0.0;
        }
        let u1 = self.next_f64().max(f64::MIN_POSITIVE);
        let u2 = self.next_f64();
        let radius = (-2.0 * u1.ln()).max(0.0).sqrt();
        let theta = 2.0 * PI * u2;
        let z = radius * theta.cos();
        let res = mean + std_dev.abs() * z;
        if res.is_finite() { res } else { mean }
    }

    pub fn range_u32(&mut self, upper: u32) -> u32 {
        if upper <= 1 {
            return 0;
        }
        let threshold = upper.wrapping_neg() % upper;
        loop {
            let r = self.next_u32();
            if r >= threshold {
                return r % upper;
            }
        }
    }

    fn range_usize(&mut self, upper: usize) -> usize {
        if upper <= 1 {
            return 0;
        }
        if let Ok(upper_u32) = u32::try_from(upper) {
            let picked = self.range_u32(upper_u32);
            return usize::try_from(picked).unwrap_or(0);
        }
        let upper_u64 = u64::try_from(upper).unwrap_or(u64::MAX);
        let threshold = upper_u64.wrapping_neg() % upper_u64;
        loop {
            let r = self.next_u64();
            if r >= threshold {
                return usize::try_from(r % upper_u64).unwrap_or(0);
            }
        }
    }

    pub fn shuffle<T>(&mut self, slice: &mut [T]) {
        let len = slice.len();
        if len <= 1 {
            return;
        }
        let mut i = len.saturating_sub(1);
        while i > 0 {
            let j = self.range_usize(i.saturating_add(1));
            if i < len && j < len {
                slice.swap(i, j);
            }
            i = i.saturating_sub(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Pcg32, SplitMix64};

    #[test]
    fn splitmix64_deterministic_replay_and_distinct_seeds() {
        let mut a = SplitMix64::new(0x1234_5678_9abc_def0);
        let mut b = SplitMix64::new(0x1234_5678_9abc_def0);
        let mut c = SplitMix64::new(0x1234_5678_9abc_def1);
        let mut differ = false;
        for _ in 0..64 {
            let va = a.next_u64();
            let vb = b.next_u64();
            let vc = c.next_u64();
            assert_eq!(va, vb);
            if va != vc {
                differ = true;
            }
        }
        assert!(differ);
    }

    #[test]
    fn pcg32_deterministic_replay_and_distinct_seeds_and_streams() {
        let mut a = Pcg32::new(42);
        let mut b = Pcg32::new(42);
        let mut other_seed = Pcg32::new(43);
        let mut s1 = Pcg32::with_stream(42, 1);
        let mut s2 = Pcg32::with_stream(42, 2);
        let mut seed_differs = false;
        let mut stream_differs = false;
        for _ in 0..64 {
            let va = a.next_u32();
            let vb = b.next_u32();
            assert_eq!(va, vb);
            if va != other_seed.next_u32() {
                seed_differs = true;
            }
            if s1.next_u32() != s2.next_u32() {
                stream_differs = true;
            }
        }
        assert!(seed_differs);
        assert!(stream_differs);
    }

    #[test]
    fn uniform_unit_and_range_bounds() {
        let mut sm = SplitMix64::new(7);
        let mut pcg = Pcg32::new(7);
        let mut sum_sm = 0.0_f64;
        let mut sum_pcg = 0.0_f64;
        let samples = 4_000_u32;
        for _ in 0..samples {
            let u_sm = sm.next_f64();
            assert!((0.0..1.0).contains(&u_sm));
            sum_sm += u_sm;

            let u_pcg = pcg.next_f64();
            assert!((0.0..1.0).contains(&u_pcg));
            sum_pcg += u_pcg;

            let r = pcg.range_f64(-3.5, 2.25);
            assert!((-3.5..2.25).contains(&r));

            let idx = pcg.range_u32(17);
            assert!(idx < 17);
        }
        let n = f64::from(samples);
        assert!((sum_sm / n - 0.5).abs() < 0.03);
        assert!((sum_pcg / n - 0.5).abs() < 0.03);
        assert_eq!(pcg.range_u32(0), 0);
        assert_eq!(pcg.range_u32(1), 0);
        assert_eq!(pcg.range_f64(5.0, 5.0).to_bits(), 5.0_f64.to_bits());
        assert_eq!(pcg.range_f64(f64::NAN, 1.0).to_bits(), 0.0_f64.to_bits());
    }

    #[test]
    fn gaussian_mean_and_variance_sanity() {
        let mut rng = Pcg32::new(0x00c0_ffee);
        let target_mean = 5.0_f64;
        let target_std = 2.0_f64;
        let samples = 20_000_u32;
        let mut sum = 0.0_f64;
        let mut sum_sq = 0.0_f64;
        for _ in 0..samples {
            let x = rng.normal_f64(target_mean, target_std);
            assert!(x.is_finite());
            sum += x;
            sum_sq += x * x;
        }
        let n = f64::from(samples);
        let mean = sum / n;
        let variance = (sum_sq / n) - mean * mean;
        let std_dev = variance.max(0.0).sqrt();
        assert!((mean - target_mean).abs() < 0.08);
        assert!((std_dev - target_std).abs() < 0.08);
        assert_eq!(rng.normal_f64(3.0, 0.0).to_bits(), 3.0_f64.to_bits());
        assert_eq!(rng.normal_f64(f64::INFINITY, 1.0).to_bits(), 0.0_f64.to_bits());
    }

    #[test]
    fn fisher_yates_shuffle_preserves_elements_and_replays() {
        let original: Vec<u32> = (0..64).collect();
        let mut a = original.clone();
        let mut b = original.clone();
        let mut rng_a = Pcg32::new(999);
        let mut rng_b = Pcg32::new(999);
        rng_a.shuffle(&mut a);
        rng_b.shuffle(&mut b);
        assert_eq!(a, b);
        assert_ne!(a, original);
        a.sort_unstable();
        assert_eq!(a, original);

        let mut empty: [u32; 0] = [];
        rng_a.shuffle(&mut empty);
        let mut single = [7_u32];
        rng_a.shuffle(&mut single);
        assert_eq!(single, [7_u32]);
    }
}
