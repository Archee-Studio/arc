use thiserror::Error;

pub const EXIT_OK: i32 = 0;
pub const EXIT_FAIL: i32 = 1;
pub const EXIT_USAGE: i32 = 2;
pub const EXIT_CONFLICT: i32 = 3;
pub const EXIT_IO: i32 = 4;
pub const EXIT_SOLVER: i32 = 5;

#[derive(Debug, Error)]
pub enum DriveError {
    #[error("usage error: {0}")]
    Usage(String),
    #[error("missing file: {0}")]
    MissingFile(String),
    #[error("conflict: {0}")]
    Conflict(String),
    #[error("solver error: {0}")]
    Solver(String),
    #[error("syntax error: {0}")]
    Syntax(String),
    #[error("filesystem error: {0}")]
    Fs(#[from] arc_sys::fs::FsError),
    #[error("{0}")]
    Refused(String),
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
    #[error("{0}")]
    Machine(#[from] arc_machine::MachineError),
    #[error("solid error: {0}")]
    Solid(#[from] arc_cad::mcad::McadError),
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
    #[error("provenance error: {0}")]
    Provenance(#[from] arc_compiler::provenance::ProvenanceError),
    #[error("unit error: {0}")]
    Unit(#[from] arc_kernel::units::UnitError),
    #[error("io error: {0}")]
    Io(String),
}

impl DriveError {
    #[must_use]
    pub const fn exit_code(&self) -> i32 {
        match self {
            Self::Usage(_) | Self::Pkg(_) => EXIT_USAGE,
            Self::Conflict(_) => EXIT_CONFLICT,
            Self::MissingFile(_) | Self::Fs(_) | Self::Io(_) => EXIT_IO,
            Self::Solve(_) | Self::Solver(_) => EXIT_SOLVER,
            Self::Check(_)
            | Self::Refused(_)
            | Self::Syntax(_)
            | Self::Air(_)
            | Self::Api(_)
            | Self::Link(_)
            | Self::Lint(_)
            | Self::Eval(_)
            | Self::Emit(_)
            | Self::Prove(_)
            | Self::Rewrite(_)
            | Self::Machine(_)
            | Self::Solid(_)
            | Self::Step(_)
            | Self::Geom(_)
            | Self::Mesh(_)
            | Self::Gltf(_)
            | Self::Zoom(_)
            | Self::Paper(_)
            | Self::Provenance(_)
            | Self::Unit(_) => EXIT_FAIL,
        }
    }

    #[must_use]
    pub const fn code(&self) -> &'static str {
        match self {
            Self::Usage(_) => "usage_error",
            Self::MissingFile(_) => "missing_file",
            Self::Conflict(_) => "stale_revision",
            Self::Solver(_) | Self::Solve(_) => "solver_error",
            Self::Syntax(_) => "syntax_error",
            Self::Fs(_) => "filesystem_error",
            Self::Refused(_) => "refused",
            Self::Check(_) => "check_error",
            Self::Air(_) => "air_error",
            Self::Api(_) => "api_error",
            Self::Link(_) => "link_error",
            Self::Lint(_) => "lint_error",
            Self::Eval(_) => "eval_error",
            Self::Emit(_) => "emit_error",
            Self::Prove(_) => "prove_error",
            Self::Rewrite(_) => "rewrite_error",
            Self::Pkg(_) => "package_error",
            Self::Machine(_) => "machine_error",
            Self::Solid(_) => "solid_error",
            Self::Step(_) => "step_error",
            Self::Geom(_) => "geom_error",
            Self::Mesh(_) => "mesh_error",
            Self::Gltf(_) => "gltf_error",
            Self::Zoom(_) => "zoom_error",
            Self::Paper(_) => "paper_error",
            Self::Provenance(_) => "provenance_error",
            Self::Unit(_) => "unit_error",
            Self::Io(_) => "io_error",
        }
    }

    #[must_use]
    pub fn hint(&self, verb: &str) -> String {
        match self {
            Self::Conflict(_) => "arc show <FILE> --format json".to_owned(),
            Self::MissingFile(_) => "arc find . --kind part".to_owned(),
            Self::Usage(msg) if msg.contains("unknown command") => "arc --help".to_owned(),
            Self::Usage(msg) if msg.contains("--revision") => {
                "arc show <FILE> --format json".to_owned()
            }
            Self::Usage(_) if !verb.is_empty() => format!("arc {verb} -h"),
            Self::Usage(_) => "arc --help".to_owned(),
            Self::Solve(_) | Self::Solver(_) => "arc check <FILE> --with fea".to_owned(),
            _ if !verb.is_empty() => format!("arc {verb} -h"),
            _ => "arc --help".to_owned(),
        }
    }
}
