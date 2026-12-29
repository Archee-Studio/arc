mod cert;
mod error;
mod modal;
mod network;
mod sparse;
mod thermal;

pub use cert::{
    CERT_DOMAIN, CERT_SOLUTION_DOMAIN, VerificationCertificate, seal_certificate,
    seal_certificate_with_solution,
};
pub use error::PhysicsError;
pub use modal::{ModalResult, ModeShape, solve_modes};
pub use network::{
    ConservationNetwork, DirichletNode, FlowSource, NetworkBranch, NetworkSolution, PortPair,
    solve_network,
};
pub use sparse::{CsrMatrix, LinearSolveReport, dot, pcg_solve, solve_dense, vec_norm};
pub use thermal::{
    ConvectiveBc, FixedTempBc, ThermalConductance, ThermalModel, ThermalSteadySolution,
    ThermalTransientSolution, bar_conductance, biot_number, mesh_face_area,
    solve_thermal_steady, solve_thermal_transient,
};
