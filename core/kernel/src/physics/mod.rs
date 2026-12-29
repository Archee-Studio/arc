mod cert;
mod collision;
mod error;
mod fea;
mod fluid;
mod modal;
mod network;
mod sparse;
mod thermal;
mod xpbd;

pub use cert::{
    CERT_DOMAIN, CERT_SOLUTION_DOMAIN, VerificationCertificate, seal_certificate,
    seal_certificate_with_solution,
};
pub use collision::{Collider, ContactPoint, resolve_point_collider, resolve_self_collision};
pub use error::PhysicsError;
pub use fea::{
    BarElement, DirichletDof, ElementResult, NodalLoad, TrussModel, TrussSolution,
    assemble_truss_matrices, solve_truss_static,
};
pub use fluid::{
    CavitationReport, IsentropicState, cavitation_margin, choked_mass_flux,
    colebrook_friction_factor, darcy_weisbach_drop_pa, haaland_friction_factor,
    isentropic_relations, mach_from_area_ratio, reynolds_number,
};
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
pub use xpbd::{DeformableSheet, DistanceConstraint, FluidDragField, StepConfig, UniformAccelField};
