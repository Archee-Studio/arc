#![forbid(unsafe_code)]

mod analysis;
pub mod atmosphere;
mod engine;
pub mod error;
pub mod heat;
pub mod idealized;
pub mod network;
pub mod pneumatic;
pub mod solve;
mod words;

pub use analysis::judge;
pub use engine::ENGINE;
pub use error::CfdError;
pub use heat::{
    AirSource, Boundary, Correlation, HeatDirection, HeatSolution, Medium, astm_d341_viscosity_cst,
    convection, data as heat_data, fluid, heat, plate_fin_nusselt, properties,
};
pub use idealized::{DuctRun, FlowFrom, Mark, idealize_runs, network_of};
pub use network::{
    Branch, FlowCase, Fluid, HeatSink, Network, NetworkSolution, Node, NodeFlow, NodePressure,
    Regime, WallHeat, fittings, friction, swamee_jain,
};
pub use solve::{SolveOptions, solve, solve_with_options};
