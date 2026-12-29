use crate::gpu::{GpuCapability, GpuDevice};
use crate::profile::{CACHE_LINE_BYTES, HwProfile, SimdTier};

const CACHE_LINES_PER_TILE: usize = 64;
const SIMD_MIN_ELEMENTS: usize = 32;

#[derive(Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DimTier {
    Dim0,
    Dim1,
    Dim2,
    Dim3,
    Dim4,
}

impl DimTier {
    #[must_use]
    pub const fn as_u8(self) -> u8 {
        match self {
            Self::Dim0 => 0,
            Self::Dim1 => 1,
            Self::Dim2 => 2,
            Self::Dim3 => 3,
            Self::Dim4 => 4,
        }
    }

    #[must_use]
    pub const fn allows_gpu_offload(self) -> bool {
        matches!(self, Self::Dim3 | Self::Dim4)
    }
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub enum WorkClass {
    DenseLinear,
    SparseIterative,
    SpatialQuery,
    ParticleStep,
    MeshTessellate,
    Planar2d,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub enum ExecutionBackend {
    CpuScalar,
    CpuSimd,
    CpuParallel,
    GpuCompute,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct DispatchHint {
    pub elements: usize,
    pub requires_f64: bool,
    pub deterministic: bool,
    pub required_gpu: GpuCapability,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct DispatchPlan {
    pub backend: ExecutionBackend,
    pub work_class: WorkClass,
    pub threads: usize,
    pub tile_elems: usize,
    pub use_gpu: bool,
    pub reason: &'static str,
}

const fn elem_bytes_for_class(work_class: WorkClass) -> usize {
    match work_class {
        WorkClass::DenseLinear => 8,
        WorkClass::SparseIterative => 16,
        WorkClass::SpatialQuery => 24,
        WorkClass::ParticleStep => 48,
        WorkClass::MeshTessellate => 32,
        WorkClass::Planar2d => 16,
    }
}

const fn parallel_threshold_for_class(work_class: WorkClass) -> usize {
    match work_class {
        WorkClass::DenseLinear => 4_096,
        WorkClass::SparseIterative => 2_048,
        WorkClass::SpatialQuery => 1_024,
        WorkClass::ParticleStep => 1_024,
        WorkClass::MeshTessellate => 512,
        WorkClass::Planar2d => 4_096,
    }
}

const fn gpu_threshold_for_class(work_class: WorkClass) -> usize {
    match work_class {
        WorkClass::DenseLinear => 65_536,
        WorkClass::SparseIterative => 32_768,
        WorkClass::SpatialQuery => 16_384,
        WorkClass::ParticleStep => 16_384,
        WorkClass::MeshTessellate => 8_192,
        WorkClass::Planar2d => 65_536,
    }
}

const fn gcd(mut a: usize, mut b: usize) -> usize {
    while b != 0 {
        let rem = a % b;
        a = b;
        b = rem;
    }
    a
}

#[must_use]
pub fn cache_tile_elems(profile: &HwProfile, elem_bytes: usize) -> usize {
    if elem_bytes == 0 {
        return 1;
    }
    let line_bytes = if profile.cache_line_bytes == 0 {
        CACHE_LINE_BYTES
    } else {
        profile.cache_line_bytes
    };
    let divisor = gcd(line_bytes, elem_bytes).max(1);
    let aligned_step = (line_bytes / divisor).max(1);
    let target_bytes = line_bytes.saturating_mul(CACHE_LINES_PER_TILE);
    let raw_elems = target_bytes / elem_bytes;
    let groups = (raw_elems / aligned_step).max(1);
    aligned_step.saturating_mul(groups).max(1)
}

#[must_use]
pub fn tile_ranges(total: usize, tile_elems: usize) -> Vec<(usize, usize)> {
    if total == 0 {
        return Vec::new();
    }
    let step = tile_elems.max(1);
    let count = total.div_ceil(step);
    let mut ranges = Vec::with_capacity(count);
    let mut start = 0usize;
    while start < total {
        let end = start.saturating_add(step).min(total);
        ranges.push((start, end));
        start = end;
    }
    ranges
}

fn plan_single_thread(
    profile: &HwProfile,
    work_class: WorkClass,
    hint: DispatchHint,
    tile_elems: usize,
) -> DispatchPlan {
    if profile.simd_tier != SimdTier::Scalar && hint.elements >= SIMD_MIN_ELEMENTS {
        return DispatchPlan {
            backend: ExecutionBackend::CpuSimd,
            work_class,
            threads: 1,
            tile_elems,
            use_gpu: false,
            reason: "simd tier available for medium workload",
        };
    }

    DispatchPlan {
        backend: ExecutionBackend::CpuScalar,
        work_class,
        threads: 1,
        tile_elems,
        use_gpu: false,
        reason: "small workload or scalar-only profile",
    }
}

fn plan_cpu_dispatch(
    profile: &HwProfile,
    work_class: WorkClass,
    hint: DispatchHint,
    tile_elems: usize,
) -> DispatchPlan {
    let parallel_threshold = parallel_threshold_for_class(work_class);
    if hint.elements > parallel_threshold && profile.logical_cores > 1 {
        let threads = profile.logical_cores.min(hint.elements).max(1);
        return DispatchPlan {
            backend: ExecutionBackend::CpuParallel,
            work_class,
            threads,
            tile_elems,
            use_gpu: false,
            reason: "parallel threshold met on multi-core cpu",
        };
    }

    plan_single_thread(profile, work_class, hint, tile_elems)
}

#[must_use]
pub fn plan_dispatch(
    profile: &HwProfile,
    device: &dyn GpuDevice,
    work_class: WorkClass,
    hint: DispatchHint,
) -> DispatchPlan {
    let tile_elems = cache_tile_elems(profile, elem_bytes_for_class(work_class));
    let gpu_threshold = gpu_threshold_for_class(work_class);

    let precision_cap = if hint.requires_f64 {
        GpuCapability::COMPUTE_F64
    } else {
        GpuCapability::COMPUTE_F32
    };
    let effective_cap = hint.required_gpu.union(precision_cap);
    let deterministic_ok = !hint.deterministic || device.supports(GpuCapability::COMPUTE_F64);

    if hint.elements > gpu_threshold && device.supports(effective_cap) && deterministic_ok {
        return DispatchPlan {
            backend: ExecutionBackend::GpuCompute,
            work_class,
            threads: 1,
            tile_elems,
            use_gpu: true,
            reason: "gpu threshold met and device supports required capabilities",
        };
    }

    plan_cpu_dispatch(profile, work_class, hint, tile_elems)
}

#[must_use]
pub fn plan_dispatch_for_dim(
    profile: &HwProfile,
    device: &dyn GpuDevice,
    dim: DimTier,
    work_class: WorkClass,
    hint: DispatchHint,
) -> DispatchPlan {
    match dim {
        DimTier::Dim0 | DimTier::Dim1 => {
            let tile_elems = cache_tile_elems(profile, elem_bytes_for_class(work_class));
            plan_single_thread(profile, work_class, hint, tile_elems)
        }
        DimTier::Dim2 => {
            let tile_elems = cache_tile_elems(profile, elem_bytes_for_class(work_class));
            plan_cpu_dispatch(profile, work_class, hint, tile_elems)
        }
        DimTier::Dim3 | DimTier::Dim4 => plan_dispatch(profile, device, work_class, hint),
    }
}

#[cfg(test)]
mod tests {
    use super::{
        DimTier, DispatchHint, ExecutionBackend, WorkClass, cache_tile_elems,
        elem_bytes_for_class, plan_dispatch, plan_dispatch_for_dim, tile_ranges,
    };
    use crate::gpu::{CpuFallbackDevice, GpuCapability};
    use crate::profile::{CACHE_LINE_BYTES, HwProfile, SimdTier};

    fn prof(logical_cores: usize, simd_tier: SimdTier) -> HwProfile {
        HwProfile {
            logical_cores,
            simd_tier,
            cache_line_bytes: CACHE_LINE_BYTES,
        }
    }

    fn hint(elements: usize, f64: bool, det: bool, req: GpuCapability) -> DispatchHint {
        DispatchHint {
            elements,
            requires_f64: f64,
            deterministic: det,
            required_gpu: req,
        }
    }

    fn full_gpu() -> CpuFallbackDevice {
        CpuFallbackDevice::with_capabilities(
            GpuCapability::COMPUTE_F32
                .union(GpuCapability::COMPUTE_F64)
                .union(GpuCapability::SUBGROUPS),
        )
    }

    fn check_cover(ranges: &[(usize, usize)], total: usize) {
        let mut cursor = 0usize;
        for &(start, end) in ranges {
            assert_eq!(start, cursor);
            assert!(end > start && end <= total);
            cursor = end;
        }
        assert_eq!(cursor, total);
    }

    #[test]
    fn backend_selection_thresholds() {
        let (p8, p1s, p1) = (
            prof(8, SimdTier::Avx2),
            prof(1, SimdTier::WasmSimd128),
            prof(1, SimdTier::Scalar),
        );
        let (none, gpu, n) = (CpuFallbackDevice::new(), full_gpu(), GpuCapability::NONE);
        let (sc, si, pa, gp) = (
            ExecutionBackend::CpuScalar,
            ExecutionBackend::CpuSimd,
            ExecutionBackend::CpuParallel,
            ExecutionBackend::GpuCompute,
        );
        let cases = [
            (&p8, &gpu, WorkClass::DenseLinear, hint(16, true, true, n), sc, 1, false),
            (&p8, &none, WorkClass::DenseLinear, hint(32, true, true, n), si, 1, false),
            (&p1, &none, WorkClass::ParticleStep, hint(2_048, true, true, n), sc, 1, false),
            (&p8, &none, WorkClass::DenseLinear, hint(10_000, true, true, n), pa, 8, false),
            (&p1s, &none, WorkClass::MeshTessellate, hint(50_000, false, false, n), si, 1, false),
            (
                &p8,
                &gpu,
                WorkClass::DenseLinear,
                hint(100_000, true, true, GpuCapability::SUBGROUPS),
                gp,
                1,
                true,
            ),
        ];
        for (p, dev, class, h, backend, threads, use_gpu) in cases {
            let plan = plan_dispatch(p, dev, class, h);
            assert_eq!((plan.backend, plan.threads, plan.use_gpu, plan.work_class), (backend, threads, use_gpu, class));
        }
    }

    #[test]
    fn gpu_capability_gating() {
        let p8 = prof(8, SimdTier::Neon);
        let f32_only = CpuFallbackDevice::with_capabilities(GpuCapability::COMPUTE_F32);
        let no_sub = CpuFallbackDevice::with_capabilities(
            GpuCapability::COMPUTE_F32.union(GpuCapability::COMPUTE_F64),
        );
        let n = GpuCapability::NONE;
        let (pa, gp) = (ExecutionBackend::CpuParallel, ExecutionBackend::GpuCompute);
        for (dev, class, h, backend, use_gpu) in [
            (&f32_only, WorkClass::DenseLinear, hint(100_000, true, false, n), pa, false),
            (&f32_only, WorkClass::DenseLinear, hint(100_000, false, true, n), pa, false),
            (&f32_only, WorkClass::DenseLinear, hint(100_000, false, false, n), gp, true),
            (
                &no_sub,
                WorkClass::SparseIterative,
                hint(50_000, true, true, GpuCapability::SUBGROUPS),
                pa,
                false,
            ),
        ] {
            let plan = plan_dispatch(&p8, dev, class, h);
            assert_eq!((plan.backend, plan.use_gpu), (backend, use_gpu));
        }
    }

    #[test]
    fn cache_tile_elems_safe_and_aligned() {
        let p = prof(4, SimdTier::Neon);
        assert_eq!(cache_tile_elems(&p, 0), 1);
        let zero_line = HwProfile { cache_line_bytes: 0, ..prof(4, SimdTier::Neon) };
        assert_eq!(cache_tile_elems(&zero_line, 8), 512);
        for bytes in [4usize, 8, 16, 24, 32, 48, 64, 128, 8_192] {
            let tile = cache_tile_elems(&p, bytes);
            assert!(tile >= 1 && tile.saturating_mul(bytes).is_multiple_of(CACHE_LINE_BYTES));
        }
        for class in [
            WorkClass::DenseLinear,
            WorkClass::SparseIterative,
            WorkClass::SpatialQuery,
            WorkClass::ParticleStep,
            WorkClass::MeshTessellate,
            WorkClass::Planar2d,
        ] {
            let bytes = elem_bytes_for_class(class);
            let tile = cache_tile_elems(&p, bytes);
            assert!(tile >= 1 && tile.saturating_mul(bytes).is_multiple_of(CACHE_LINE_BYTES));
        }
    }

    #[test]
    fn tile_ranges_partitions_correctly() {
        assert!(tile_ranges(0, 8).is_empty());
        assert!(tile_ranges(0, 0).is_empty());
        for (total, step, expected) in [
            (16, 4, vec![(0, 4), (4, 8), (8, 12), (12, 16)]),
            (10, 4, vec![(0, 4), (4, 8), (8, 10)]),
            (5, 32, vec![(0, 5)]),
            (3, 0, vec![(0, 1), (1, 2), (2, 3)]),
        ] {
            let got = tile_ranges(total, step);
            assert_eq!(got, expected);
            check_cover(&got, total);
        }
    }

    #[test]
    fn compute_dim_gating_prevents_low_dim_gpu_wake() {
        for (idx, dim) in [
            DimTier::Dim0,
            DimTier::Dim1,
            DimTier::Dim2,
            DimTier::Dim3,
            DimTier::Dim4,
        ]
        .into_iter()
        .enumerate()
        {
            assert_eq!(usize::from(dim.as_u8()), idx);
            assert_eq!(dim.allows_gpu_offload(), idx >= 3);
        }
        let (p8, ps, gpu) = (prof(8, SimdTier::Avx2), prof(8, SimdTier::Scalar), full_gpu());
        let big = hint(1_000_000, true, true, GpuCapability::NONE);
        let edge = hint(4_096, false, true, GpuCapability::NONE);
        let (sc, si, pa, gp) = (
            ExecutionBackend::CpuScalar,
            ExecutionBackend::CpuSimd,
            ExecutionBackend::CpuParallel,
            ExecutionBackend::GpuCompute,
        );
        for (p, dim, class, h, backend, threads, use_gpu) in [
            (&ps, DimTier::Dim0, WorkClass::DenseLinear, big, sc, 1, false),
            (&p8, DimTier::Dim0, WorkClass::DenseLinear, big, si, 1, false),
            (&p8, DimTier::Dim1, WorkClass::DenseLinear, big, si, 1, false),
            (&p8, DimTier::Dim2, WorkClass::Planar2d, big, pa, 8, false),
            (&p8, DimTier::Dim2, WorkClass::Planar2d, edge, si, 1, false),
            (&p8, DimTier::Dim3, WorkClass::MeshTessellate, big, gp, 1, true),
            (&p8, DimTier::Dim4, WorkClass::ParticleStep, big, gp, 1, true),
            (&p8, DimTier::Dim3, WorkClass::Planar2d, big, gp, 1, true),
        ] {
            let plan = plan_dispatch_for_dim(p, &gpu, dim, class, h);
            assert_eq!((plan.backend, plan.threads, plan.use_gpu), (backend, threads, use_gpu));
        }
    }
}
