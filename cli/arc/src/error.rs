use thiserror::Error;

pub const EXIT_OK: i32 = 0;
pub const EXIT_FAIL: i32 = 1;
pub const EXIT_USAGE: i32 = 2;

#[derive(Debug, Error)]
pub enum DriveError {
    #[error("usage error: {0}")]
    Usage(String),
    #[error("missing file: {0}")]
    MissingFile(String),
    #[error("syntax error: {0}")]
    Syntax(String),
    #[error("filesystem error: {0}")]
    Fs(#[from] arc_sys::fs::FsError),
    #[error("check error: {0}")]
    Check(#[from] arc_compiler::check::CheckError),
    #[error("air error: {0}")]
    Air(#[from] arc_compiler::air::AirError),
    #[error("api error: {0}")]
    Api(#[from] arc_sdk::ApiError),
    #[error("link error: {0}")]
    Link(#[from] arc_compiler::link::LinkError),
    #[error("lint error: {0}")]
    Lint(#[from] arc_compiler::lint::LintError),
    #[error("eval error: {0}")]
    Eval(#[from] arc_compiler::eval::EvalError),
    #[error("solve error: {0}")]
    Solve(#[from] arc_compiler::solve::SolveError),
    #[error("emit error: {0}")]
    Emit(#[from] arc_compiler::emit::EmitError),
    #[error("prove error: {0}")]
    Prove(#[from] arc_compiler::prove::ProveError),
    #[error("rewrite error: {0}")]
    Rewrite(#[from] arc_compiler::lint::RewriteError),
    #[error("package error: {0}")]
    Pkg(#[from] arc_compiler::resolve::PkgError),
    #[error("store error: {0}")]
    Store(#[from] arc_compiler::session::StoreError),
    #[error("step error: {0}")]
    Step(#[from] arc_cad::mcad::StepError),
    #[error("geom error: {0}")]
    Geom(#[from] arc_kernel::geom::GeomError),
    #[error("mesh error: {0}")]
    Mesh(#[from] arc_kernel::mesh::MeshError),
    #[error("gltf error: {0}")]
    Gltf(#[from] arc_cad::mcad::GltfError),
    #[error("zoom error: {0}")]
    Zoom(#[from] arc_paper::zoom::ZoomError),
    #[error("sheet error: {0}")]
    Paper(#[from] arc_paper::PaperError),
    #[error("cam error: {0}")]
    Cam(#[from] arc_cad::cam::CamError),
    #[error("pcb error: {0}")]
    Pcb(#[from] arc_cad::ecad::pcb::PcbError),
    #[error("robot error: {0}")]
    Robot(#[from] arc_cad::robotics::RoboticsError),
    #[error("sim error: {0}")]
    Sim(#[from] arc_sim::SimError),
    #[error("provenance error: {0}")]
    Provenance(#[from] arc_compiler::provenance::ProvenanceError),
    #[error("unit error: {0}")]
    Unit(#[from] arc_kernel::units::UnitError),
    #[error("core error: {0}")]
    Core(#[from] arc_compiler::session::SessionError),
    #[error("io error: {0}")]
    Io(String),
}

impl DriveError {
    #[must_use]
    pub const fn exit_code(&self) -> i32 {
        match self {
            Self::Usage(_)
            | Self::MissingFile(_)
            | Self::Fs(_)
            | Self::Pkg(_)
            | Self::Store(_)
            | Self::Core(_)
            | Self::Io(_) => EXIT_USAGE,
            Self::Check(_)
            | Self::Syntax(_)
            | Self::Air(_)
            | Self::Api(_)
            | Self::Link(_)
            | Self::Lint(_)
            | Self::Eval(_)
            | Self::Solve(_)
            | Self::Emit(_)
            | Self::Prove(_)
            | Self::Rewrite(_)
            | Self::Step(_)
            | Self::Geom(_)
            | Self::Mesh(_)
            | Self::Gltf(_)
            | Self::Zoom(_)
            | Self::Paper(_)
            | Self::Cam(_)
            | Self::Pcb(_)
            | Self::Robot(_)
            | Self::Sim(_)
            | Self::Provenance(_)
            | Self::Unit(_) => EXIT_FAIL,
        }
    }
}
