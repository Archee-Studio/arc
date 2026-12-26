#![forbid(unsafe_code)]

mod analysis;
pub mod contact;
pub mod control;
mod engine;
mod error;
pub mod modal;
pub mod parts;
pub mod proof;
pub mod solver;
pub mod tet;
pub mod vtk;
mod words;

pub use analysis::{Options, judge, solve};
pub use engine::ENGINE;
pub use error::CaeError;
pub use proof::{
    BendingStressCheck, CenterDistanceCheck, ContactStressCheck, EquilibriumReport,
    FitTorqueReport, GearPairSpec, GearProofReport, Moment3, PointForce, ShaftProofReport,
    ShaftSection, ShaftSectionResult, ThermalPlayReport, UndercutCheck, prove_equilibrium,
    prove_interference_fit, prove_mesh_pair, prove_spindle_envelope, prove_thermal_play,
};
pub use tet::{
    BoundaryFace, CauchyStress, ConstraintKind, CsrMatrix, DirichletBc, DofAxis, FaceTraction,
    GciResult, HexSplitMode, LoadCase, MeshQuality, NodalLoad, SolidMaterial, SolverConfig,
    SpikeFlag, StressReport, TetAnalysis, TetError, TetMesh, TetSolution, analyze_tet,
    export_tet_vtu, to_vtk_mesh,
};
pub use vtk::{
    VtkCell, VtkCellKind, VtkError, VtkField, VtkMesh, VtkPoint, VtkTensor, VtkVector,
    export_legacy_vtk, export_vtu_xml,
};
