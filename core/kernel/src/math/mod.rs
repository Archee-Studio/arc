mod affine;
mod blt;
mod dual;
mod error;
mod interval;
mod newton;
mod rational;
pub mod scc;
mod tape;

pub use affine::{Affine, NoiseGen};
pub use blt::{BlockKind, BltBlock, BltResult, BltStatus, IncidenceGraph, blt_decompose};
pub use dual::Dual;
pub use error::MathError;
pub use interval::Interval;
pub use newton::{NewtonResult, newton_solve_1d};
pub use rational::{Rational, f64_pow_rational, interval_pow_rational};
pub use scc::{condense_source_sccs, tarjan_scc};
pub use tape::{Tape, shrink_interval_counterexample};

#[cfg(test)]
mod tests;

#[cfg(kani)]
mod proofs;
