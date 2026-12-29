use arc_sys::hw::{CACHE_LINE_BYTES, DeterministicPool, HwError, HwProfile};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn check(cond: bool, msg: &str) -> TestResult {
    if cond {
        Ok(())
    } else {
        Err(msg.into())
    }
}

fn turbopump_impeller_cloud(count: usize) -> Vec<[f64; 3]> {
    let mut samples = Vec::with_capacity(count);
    for idx in 0..count {
        let i = u32::try_from(idx % 65_536).unwrap_or(0);
        let t = f64::from(i) * 0.017_453_292_519_943_295;
        let ring = f64::from(i % 64) * 0.0015;
        let radius = 0.062 + ring;
        let z = -0.040 + f64::from(i % 128) * 0.0008;
        samples.push([radius * t.cos(), radius * t.sin(), z]);
    }
    samples
}

#[test]
fn hw_profile_detects_cores_cache_line_and_simd_tier() -> TestResult {
    let profile = HwProfile::detect();
    check(profile.logical_cores >= 1, "logical_cores must be >= 1")?;
    check(
        profile.cache_line_bytes == CACHE_LINE_BYTES && profile.cache_line_bytes == 64,
        "cache_line_bytes must be 64",
    )?;
    check(
        profile.simd_tier.lane_width_f64() >= 1,
        "simd lane width must be >= 1",
    )?;
    #[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
    check(
        profile.simd_tier == arc_sys::hw::SimdTier::Neon,
        "aarch64 with neon must detect SimdTier::Neon",
    )?;
    Ok(())
}

#[test]
fn deterministic_pool_matches_sequential_order_across_workers() -> TestResult {
    let samples = turbopump_impeller_cloud(4_096);

    let eval = |p: &[f64; 3]| {
        let [x, y, z] = *p;
        (x * x + y * y).sqrt() + z * z * 12.5
    };

    let seq: Vec<f64> = samples.iter().map(eval).collect();
    let pool_1 = DeterministicPool::new(1).with_min_batch_len(8);
    let pool_4 = DeterministicPool::new(4).with_min_batch_len(8);
    let pool_8 = DeterministicPool::new(8).with_min_batch_len(8);

    let out_1 = pool_1.par_map_ordered(&samples, eval)?;
    let out_4 = pool_4.par_map_ordered(&samples, eval)?;
    let out_8 = pool_8.par_map_ordered(&samples, eval)?;

    check(out_1 == seq, "1-worker output must match sequential")?;
    check(out_4 == seq, "4-worker output must match sequential")?;
    check(out_8 == seq, "8-worker output must match sequential")?;

    let indexed_seq: Vec<f64> = samples
        .iter()
        .enumerate()
        .map(|(idx, p)| eval(p) + f64::from(u32::try_from(idx).unwrap_or(0)) * 0.001)
        .collect();
    let indexed_par = pool_4.par_map_indexed(&samples, |idx, p| {
        eval(p) + f64::from(u32::try_from(idx).unwrap_or(0)) * 0.001
    })?;
    check(
        indexed_par == indexed_seq,
        "par_map_indexed must match sequential indices identically",
    )?;
    check(
        HwError::ThreadJoinFailed.to_string().contains("join"),
        "HwError display must mention join",
    )
}
