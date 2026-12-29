mod calculix;
mod error;
pub mod fea;
pub mod modal_frf;
pub mod shape_opt_fea;
pub mod solver_backends;
pub mod solver_ir;
mod solver_subprocess;
mod solver_wire;

pub const SIM_VERSION: &str = "0.1.0";
pub const AIR_FORMAT_SEMVER: (u16, u16, u16) = arc_compiler::air::FORMAT_SEMVER;

pub use calculix::c3d10;
pub use calculix::frd::parse_calculix_frd;
pub use calculix::solver::{run_calculix, solve_tet4_static, solve_tet4_static_elements};
pub use calculix::{
    ElasticMaterial, FixedConstraint, NodalLoad, StaticFeaCase, StaticFeaReport, TetMesh3D,
    emit_calculix_inp, linear_static_not_checked, von_mises_stress,
};
pub use error::SimError;
pub use fea::{
    ConformingTetResult, SolidFeaField, SurfaceMeshReport, analyze_surface_mesh,
    build_conforming_tet_mesh, engineering_elastic_material, solve_solid_conforming_fea,
};
pub use solver_backends::{
    BUILTIN_EIGEN_KIND, BUILTIN_FLOW_KIND, BuiltInEigenSolver, BuiltInFlowSolver, EigenSystem,
    FlowNetworkSystem, SUBPROCESS_STDOUT_LIMIT, SubprocessSolverBackend,
};
pub use solver_ir::{
    BUILTIN_PCG_KIND, BuiltInEllipticSolver, CandidateSolution, EllipticSystem, PROBLEM_IR_DOMAIN,
    ProblemForm, ProblemIr, ProblemPayload, SOLVER_WIRE_FORMAT, SolverBackend, SolverRegistry,
    VerifiedSolveReport, decode_candidate_wire, decode_candidate_wire_bound, decode_problem_wire,
    encode_candidate_wire, encode_candidate_wire_with_digest, encode_problem_wire,
    verify_candidate,
};

#[cfg(kani)]
mod proofs;
