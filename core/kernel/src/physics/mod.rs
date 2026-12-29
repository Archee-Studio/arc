mod error;
mod modal;
mod sparse;
mod thermal;

pub use error::PhysicsError;
pub use modal::{ModalResult, ModeShape, solve_modes};
pub use sparse::{CsrMatrix, LinearSolveReport, dot, pcg_solve, solve_dense, vec_norm};
pub use thermal::{
    ConvectiveBc, FixedTempBc, ThermalConductance, ThermalModel, ThermalSteadySolution,
    ThermalTransientSolution, bar_conductance, biot_number, mesh_face_area,
    solve_thermal_steady, solve_thermal_transient,
};
