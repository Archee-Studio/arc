use std::fmt;

use crate::error::HwError;
use crate::kernels::{Aabb3, SoaVec3Mut, SoaVec3Ref, aabb_min_max_soa, add_scaled_soa, dot_soa};

#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash, Default)]
#[repr(transparent)]
pub struct GpuCapability(u32);

impl GpuCapability {
    pub const NONE: Self = Self(0);
    pub const COMPUTE_F32: Self = Self(1 << 0);
    pub const COMPUTE_F64: Self = Self(1 << 1);
    pub const SUBGROUPS: Self = Self(1 << 2);

    #[must_use]
    pub const fn from_bits(bits: u32) -> Self {
        Self(bits)
    }

    #[must_use]
    pub const fn bits(self) -> u32 {
        self.0
    }

    #[must_use]
    pub const fn contains(self, required: Self) -> bool {
        (self.0 & required.0) == required.0
    }

    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

pub trait GpuDevice: Send + Sync + fmt::Debug {
    fn name(&self) -> &str;
    fn capabilities(&self) -> GpuCapability;

    fn supports(&self, required: GpuCapability) -> bool {
        self.capabilities().contains(required)
    }

    fn check_capability(&self, required: GpuCapability) -> Result<(), HwError> {
        let available = self.capabilities();
        if available.contains(required) {
            Ok(())
        } else {
            Err(HwError::GpuUnavailable {
                required,
                available,
            })
        }
    }

    fn dispatch_dot_soa(
        &self,
        a: SoaVec3Ref<'_>,
        b: SoaVec3Ref<'_>,
        out: &mut [f64],
        required: GpuCapability,
    ) -> Result<(), HwError>;

    fn dispatch_add_scaled_soa(
        &self,
        dst: SoaVec3Mut<'_>,
        src: SoaVec3Ref<'_>,
        scale: f64,
        required: GpuCapability,
    ) -> Result<(), HwError>;

    fn dispatch_aabb_soa(
        &self,
        points: SoaVec3Ref<'_>,
        required: GpuCapability,
    ) -> Result<Aabb3, HwError>;
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct CpuFallbackDevice {
    capabilities: GpuCapability,
}

impl CpuFallbackDevice {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            capabilities: GpuCapability::NONE,
        }
    }

    #[must_use]
    pub const fn with_capabilities(capabilities: GpuCapability) -> Self {
        Self { capabilities }
    }
}

impl Default for CpuFallbackDevice {
    fn default() -> Self {
        Self::new()
    }
}

impl GpuDevice for CpuFallbackDevice {
    fn name(&self) -> &str {
        "cpu-fallback"
    }

    fn capabilities(&self) -> GpuCapability {
        self.capabilities
    }

    fn dispatch_dot_soa(
        &self,
        a: SoaVec3Ref<'_>,
        b: SoaVec3Ref<'_>,
        out: &mut [f64],
        required: GpuCapability,
    ) -> Result<(), HwError> {
        self.check_capability(required)?;
        dot_soa(a, b, out)
    }

    fn dispatch_add_scaled_soa(
        &self,
        dst: SoaVec3Mut<'_>,
        src: SoaVec3Ref<'_>,
        scale: f64,
        required: GpuCapability,
    ) -> Result<(), HwError> {
        self.check_capability(required)?;
        add_scaled_soa(dst, src, scale)
    }

    fn dispatch_aabb_soa(
        &self,
        points: SoaVec3Ref<'_>,
        required: GpuCapability,
    ) -> Result<Aabb3, HwError> {
        self.check_capability(required)?;
        aabb_min_max_soa(points)
    }
}
