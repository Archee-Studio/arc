use std::time::Instant;

use arc_sys_hw::{
    CACHE_LINE_BYTES, CpuFallbackDevice, DeterministicPool, GpuCapability, GpuDevice, HwError,
    HwProfile, SoaVec3Mut, SoaVec3Ref, aabb_min_max_soa, add_scaled_soa, dot_soa,
};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn check(cond: bool, msg: &str) -> TestResult {
    if cond {
        Ok(())
    } else {
        Err(msg.into())
    }
}

fn turbopump_impeller_cloud(count: usize) -> (Vec<f64>, Vec<f64>, Vec<f64>) {
    let mut xs = Vec::with_capacity(count);
    let mut ys = Vec::with_capacity(count);
    let mut zs = Vec::with_capacity(count);
    for idx in 0..count {
        let i = u32::try_from(idx % 65_536).unwrap_or(0);
        let t = f64::from(i) * 0.017_453_292_519_943_295;
        let ring = f64::from(i % 64) * 0.0015;
        let radius = 0.062 + ring;
        let z = -0.040 + f64::from(i % 128) * 0.0008;
        xs.push(radius * t.cos());
        ys.push(radius * t.sin());
        zs.push(z);
    }
    (xs, ys, zs)
}

fn actuator_force_field(count: usize) -> (Vec<f64>, Vec<f64>, Vec<f64>) {
    let mut fx = Vec::with_capacity(count);
    let mut fy = Vec::with_capacity(count);
    let mut fz = Vec::with_capacity(count);
    for idx in 0..count {
        let i = u32::try_from(idx % 65_536).unwrap_or(0);
        let f = f64::from(i);
        fx.push(140.0 + (f * 0.03).sin() * 25.0);
        fy.push(-85.0 + (f * 0.05).cos() * 18.0);
        fz.push(310.0 + (f % 17.0) * 1.25);
    }
    (fx, fy, fz)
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
        profile.simd_tier == arc_sys_hw::SimdTier::Neon,
        "aarch64 with neon must detect SimdTier::Neon",
    )?;
    Ok(())
}

#[test]
fn deterministic_pool_matches_sequential_order_across_workers() -> TestResult {
    let sample_count = 4_096_usize;
    let (px, py, pz) = turbopump_impeller_cloud(sample_count);
    let samples: Vec<[f64; 3]> = px
        .iter()
        .zip(py.iter())
        .zip(pz.iter())
        .map(|((&x, &y), &z)| [x, y, z])
        .collect();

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
    )
}

#[test]
fn gpu_capability_gates_cpu_fallback_dispatch() -> TestResult {
    let fallback = CpuFallbackDevice::new();
    check(
        fallback.name() == "cpu-fallback",
        "unexpected fallback device name",
    )?;
    check(
        !fallback.supports(GpuCapability::COMPUTE_F64),
        "default cpu fallback must not advertise hardware f64 gpu",
    )?;

    let (mut ax, mut ay, mut az) = turbopump_impeller_cloud(13);
    let (bx, by, bz) = actuator_force_field(13);
    let mut out = vec![0.0_f64; 13];

    let gated = fallback.dispatch_dot_soa(
        SoaVec3Ref::new(&ax, &ay, &az),
        SoaVec3Ref::new(&bx, &by, &bz),
        &mut out,
        GpuCapability::COMPUTE_F64,
    );
    check(
        gated
            == Err(HwError::GpuUnavailable {
                required: GpuCapability::COMPUTE_F64,
                available: GpuCapability::NONE,
            }),
        "gated dispatch must return GpuUnavailable",
    )?;

    fallback.dispatch_dot_soa(
        SoaVec3Ref::new(&ax, &ay, &az),
        SoaVec3Ref::new(&bx, &by, &bz),
        &mut out,
        GpuCapability::NONE,
    )?;
    fallback.dispatch_add_scaled_soa(
        SoaVec3Mut::new(&mut ax, &mut ay, &mut az),
        SoaVec3Ref::new(&bx, &by, &bz),
        0.001,
        GpuCapability::NONE,
    )?;
    let bounds = fallback.dispatch_aabb_soa(
        SoaVec3Ref::new(&ax, &ay, &az),
        GpuCapability::NONE,
    )?;
    let [min_x, _min_y, min_z] = bounds.min;
    let [max_x, _max_y, max_z] = bounds.max;
    check(
        max_x > min_x && max_z > min_z,
        "fallback aabb must bracket displaced cloud",
    )?;

    let emu_gpu = CpuFallbackDevice::with_capabilities(
        GpuCapability::COMPUTE_F32.union(GpuCapability::COMPUTE_F64),
    );
    check(
        emu_gpu.supports(GpuCapability::COMPUTE_F64),
        "explicit capability union must pass supports check",
    )?;
    let _ = emu_gpu.dispatch_aabb_soa(
        SoaVec3Ref::new(&ax, &ay, &az),
        GpuCapability::COMPUTE_F64,
    )?;
    Ok(())
}

#[test]
fn soa_batch_kernels_validate_and_benchmark_turbopump_mesh() -> TestResult {
    let count = 65_539_usize;
    let (mut px, mut py, mut pz) = turbopump_impeller_cloud(count);
    let (fx, fy, fz) = actuator_force_field(count);
    let mut work = vec![0.0_f64; count];

    let start_dot = Instant::now();
    dot_soa(
        SoaVec3Ref::new(&px, &py, &pz),
        SoaVec3Ref::new(&fx, &fy, &fz),
        &mut work,
    )?;
    let dot_elapsed = start_dot.elapsed();

    let Some(&w0) = work.first() else {
        return Err("missing work[0]".into());
    };
    let (Some(&x0), Some(&y0), Some(&z0)) = (px.first(), py.first(), pz.first()) else {
        return Err("missing p[0]".into());
    };
    let (Some(&fx0), Some(&fy0), Some(&fz0)) = (fx.first(), fy.first(), fz.first()) else {
        return Err("missing f[0]".into());
    };
    let ref0 = x0 * fx0 + y0 * fy0 + z0 * fz0;
    check((w0 - ref0).abs() < 1e-9, "dot_soa[0] mismatch")?;

    let start_axpy = Instant::now();
    add_scaled_soa(
        SoaVec3Mut::new(&mut px, &mut py, &mut pz),
        SoaVec3Ref::new(&fx, &fy, &fz),
        1.0e-5,
    )?;
    let axpy_elapsed = start_axpy.elapsed();

    let start_aabb = Instant::now();
    let bounds = aabb_min_max_soa(SoaVec3Ref::new(&px, &py, &pz))?;
    let aabb_elapsed = start_aabb.elapsed();

    let [min_x, _min_y, min_z] = bounds.min;
    let [max_x, _max_y, max_z] = bounds.max;
    check(
        min_x < 0.0 && max_x > 0.0,
        "turbopump cloud x bounds must span impeller diameter",
    )?;
    check(
        max_z > min_z,
        "turbopump cloud z bounds must span impeller axial height",
    )?;
    check(
        dot_elapsed.as_secs() < 5 && axpy_elapsed.as_secs() < 5 && aabb_elapsed.as_secs() < 5,
        "soa batch kernels exceeded sanity timing budget",
    )?;

    let empty = aabb_min_max_soa(SoaVec3Ref::new(&[], &[], &[]));
    check(
        empty == Err(HwError::EmptyInput),
        "empty aabb must return EmptyInput",
    )?;
    let bad_len = dot_soa(
        SoaVec3Ref::new(&[1.0], &[2.0], &[3.0]),
        SoaVec3Ref::new(&[1.0, 2.0], &[3.0, 4.0], &[5.0, 6.0]),
        &mut [0.0],
    );
    check(
        bad_len
            == Err(HwError::LengthMismatch {
                expected: 1,
                found: 2,
            }),
        "mismatched dot_soa length must return LengthMismatch",
    )
}
