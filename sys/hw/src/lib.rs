pub mod dispatch;
pub mod error;
pub mod gpu;
pub mod kernels;
pub mod pool;
pub mod profile;

pub use dispatch::{
    DimTier, DispatchHint, DispatchPlan, ExecutionBackend, WorkClass, cache_tile_elems,
    plan_dispatch, plan_dispatch_for_dim, tile_ranges,
};
pub use error::HwError;
pub use gpu::{CpuFallbackDevice, GpuCapability, GpuDevice};
pub use kernels::{Aabb3, SoaVec3Mut, SoaVec3Ref, aabb_min_max_soa, add_scaled_soa, dot_soa};
pub use pool::DeterministicPool;
pub use profile::{CACHE_LINE_BYTES, HwProfile, SimdTier};
