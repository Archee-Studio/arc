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
    Fs(#[from] arc_sys_fs::FsError),
    #[error("check error: {0}")]
    Check(#[from] arc_check::CheckError),
    #[error("air error: {0}")]
    Air(#[from] arc_air::AirError),
    #[error("api error: {0}")]
    Api(#[from] arc_api::ApiError),
    #[error("link error: {0}")]
    Link(#[from] arc_link::LinkError),
    #[error("lint error: {0}")]
    Lint(#[from] arc_lint::LintError),
    #[error("eval error: {0}")]
    Eval(#[from] arc_eval::EvalError),
    #[error("solve error: {0}")]
    Solve(#[from] arc_solve::SolveError),
    #[error("emit error: {0}")]
    Emit(#[from] arc_emit::EmitError),
    #[error("prove error: {0}")]
    Prove(#[from] arc_prove::ProveError),
    #[error("rewrite error: {0}")]
    Rewrite(#[from] arc_lint::RewriteError),
    #[error("package error: {0}")]
    Pkg(#[from] arc_resolve::PkgError),
    #[error("store error: {0}")]
    Store(#[from] arc_session::StoreError),
    #[error("step error: {0}")]
    Step(#[from] arc_mcad::StepError),
    #[error("geom error: {0}")]
    Geom(#[from] arc_geom::GeomError),
    #[error("mesh error: {0}")]
    Mesh(#[from] arc_mesh::MeshError),
    #[error("gltf error: {0}")]
    Gltf(#[from] arc_mcad::GltfError),
    #[error("zoom error: {0}")]
    Zoom(#[from] arc_paper::zoom::ZoomError),
    #[error("sheet error: {0}")]
    Paper(#[from] arc_paper::PaperError),
    #[error("cam error: {0}")]
    Cam(#[from] arc_cam::CamError),
    #[error("pcb error: {0}")]
    Pcb(#[from] arc_ecad::pcb::PcbError),
    #[error("robot error: {0}")]
    Robot(#[from] arc_robotics::RoboticsError),
    #[error("sim error: {0}")]
    Sim(#[from] arc_sim::SimError),
    #[error("provenance error: {0}")]
    Provenance(#[from] arc_provenance::ProvenanceError),
    #[error("unit error: {0}")]
    Unit(#[from] arc_units::UnitError),
    #[error("core error: {0}")]
    Core(#[from] arc_session::SessionError),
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
