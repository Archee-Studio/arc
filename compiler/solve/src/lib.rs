mod air_emit;
pub mod cluster_gcs;
pub mod egraph_cad;
mod error;
mod expr;
mod gcs;
mod linear;
pub mod opt;
mod sketch2d;
mod solver;
pub mod stackup_mc;
mod system;

pub use sketch2d::gcs as sketch2d_gcs;

pub use air_emit::{DecodedSolvedVals, decode_solved_vals, emit_solved_air};
pub use error::SolveError;
pub use expr::SolveExpr;
pub use gcs::{Gcs2D, GcsConstraint, GcsSolution, Point2D};
pub use solver::{solve_system, solve_system_with_config};
pub use system::{Equation, EquationSystem, SolvedBlock, SolvedSystem, SolvedVar, SolverConfig, Variable};

#[cfg(test)]
mod tests;
