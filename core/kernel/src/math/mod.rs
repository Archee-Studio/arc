mod affine;
mod blt;
mod dim_interval;
mod dual;
mod error;
mod interval;
mod newton;
mod noise;
mod rand;
mod rational;
mod tape;
mod tolerance;

pub use affine::{Affine, NoiseGen};
pub use blt::{BlockKind, BltBlock, BltResult, BltStatus, IncidenceGraph, blt_decompose};
pub use dim_interval::{DimInterval, DimMathError};
pub use dual::{Dual, SparseDual, sparse_jacobian};
pub use error::MathError;
pub use interval::Interval;
pub use newton::{NewtonResult, newton_solve_1d};
pub use noise::NoiseField;
pub use rand::{Pcg32, SplitMix64};
pub use rational::{Rational, f64_pow_rational, interval_pow_rational};
pub use tape::{Tape, shrink_interval_counterexample};
pub use tolerance::{
    MonteCarloReport, StackupTerm, ToleranceBand, bonus_tolerance, monte_carlo_stackup,
    rss_stackup, virtual_condition, worst_case_stackup,
};

#[cfg(test)]
mod tests;

#[cfg(kani)]
mod proofs;
