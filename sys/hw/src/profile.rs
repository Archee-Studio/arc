pub const CACHE_LINE_BYTES: usize = 64;

#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub enum SimdTier {
    Neon,
    Avx2,
    WasmSimd128,
    Scalar,
}

impl SimdTier {
    #[must_use]
    pub const fn lane_width_f64(self) -> usize {
        match self {
            Self::Avx2 => 4,
            Self::Neon | Self::WasmSimd128 => 2,
            Self::Scalar => 1,
        }
    }
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct HwProfile {
    pub logical_cores: usize,
    pub simd_tier: SimdTier,
    pub cache_line_bytes: usize,
}

impl HwProfile {
    #[must_use]
    pub fn detect() -> Self {
        let logical_cores = std::thread::available_parallelism()
            .map(std::num::NonZeroUsize::get)
            .unwrap_or(1);
        Self {
            logical_cores,
            simd_tier: detect_simd_tier(),
            cache_line_bytes: CACHE_LINE_BYTES,
        }
    }
}

fn detect_simd_tier() -> SimdTier {
    #[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
    {
        SimdTier::Neon
    }

    #[cfg(all(
        any(target_arch = "x86", target_arch = "x86_64"),
        target_feature = "avx2"
    ))]
    {
        SimdTier::Avx2
    }

    #[cfg(all(
        any(target_arch = "x86", target_arch = "x86_64"),
        not(target_feature = "avx2"),
        not(target_arch = "wasm32")
    ))]
    {
        if std::arch::is_x86_feature_detected!("avx2") {
            return SimdTier::Avx2;
        }
    }

    #[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
    {
        SimdTier::WasmSimd128
    }

    #[cfg(not(any(
        all(target_arch = "aarch64", target_feature = "neon"),
        all(
            any(target_arch = "x86", target_arch = "x86_64"),
            target_feature = "avx2"
        ),
        all(target_arch = "wasm32", target_feature = "simd128")
    )))]
    {
        SimdTier::Scalar
    }
}
