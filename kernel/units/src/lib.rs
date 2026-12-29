mod dims;
mod error;
mod parser;
mod quantity;
pub mod realm;

pub use dims::{DIM_STEP, Dims};
pub use error::UnitError;
pub use parser::parse_unit;
pub use quantity::{Quantity, Unit};
pub use realm::{
    BridgeDirection, BridgeFidelity, BridgeWitness, DimBridge, WorkloadDim, WorkloadProfile,
};

#[cfg(test)]
mod tests;

#[cfg(kani)]
mod proofs;
