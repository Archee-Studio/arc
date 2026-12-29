mod air_emit;
mod error;
pub(crate) mod linear;
pub mod opt;
pub mod stackup_mc;

pub use air_emit::{DecodedSolvedVals, SolvedVar, decode_solved_vals};
pub use error::SolveError;
