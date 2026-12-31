use std::path::PathBuf;

use arc_sys::fs::{Fs, MemFs, NativeFs};

mod codec;
pub mod drawing_2d;
mod drawing_2d_svg;
pub mod drawing_pack;
mod emit;
pub mod engineering;
mod error;
pub mod formats;
mod inspect;
mod session;
mod types;

pub const API_VERSION: &str = "0.1.0";

pub use codec::{
    encode_check_json, encode_emit_json, encode_map_json, encode_norm_ref_json, json_escape,
};
pub use engineering::{
    BEAM_EQUILIBRIUM_TOL, BEAM_PROFILE_SCHEMA, SealedBeamProfile, solve_sealed_beam_profile,
};
pub use error::ApiError;
pub use session::ArcSession;
pub use types::{
    CheckOutput, EmitOutput, EmittedArtifact, EvalOutput, FmtOutput, LinkOutput,
    LintFindingOutput, LintOutput, MapOutput, NormRefOutput, RewriteOutput,
};

#[derive(Debug)]
pub struct ArcClient<F: Fs> {
    session: ArcSession<F>,
}

impl ArcClient<MemFs> {
    #[must_use]
    pub fn in_memory() -> Self {
        Self::new(MemFs::new())
    }
}

impl ArcClient<NativeFs> {
    pub fn native(root: impl Into<PathBuf>) -> Result<Self, ApiError> {
        let fs = NativeFs::new(root)?;
        Ok(Self::new(fs))
    }
}

impl<F: Fs> ArcClient<F> {
    #[must_use]
    pub const fn new(fs: F) -> Self {
        Self {
            session: ArcSession::new(fs),
        }
    }

    #[must_use]
    pub const fn session(&self) -> &ArcSession<F> {
        &self.session
    }

    #[must_use]
    pub const fn session_mut(&mut self) -> &mut ArcSession<F> {
        &mut self.session
    }

    #[must_use]
    pub fn into_session(self) -> ArcSession<F> {
        self.session
    }

    pub fn check(&self, name: &str, source: &str) -> Result<CheckOutput, ApiError> {
        self.session.check(name, source)
    }

    pub fn eval_part(&self, source: &str, part_name: &str) -> Result<EvalOutput, ApiError> {
        self.session.eval_part(source, part_name)
    }

    pub fn fmt(&self, source: &str) -> Result<FmtOutput, ApiError> {
        self.session.fmt(source)
    }

    pub fn lint(
        &self,
        name: &str,
        source: &str,
        strict_release: bool,
    ) -> Result<LintOutput, ApiError> {
        self.session.lint(name, source, strict_release)
    }

    pub fn map(&self, name: &str, source: &str) -> Result<MapOutput, ApiError> {
        self.session.map(name, source)
    }

    pub fn rewrite_pin_norm(
        &self,
        source: &str,
        body: &str,
        code: &str,
        edition: &str,
    ) -> Result<RewriteOutput, ApiError> {
        self.session.rewrite_pin_norm(source, body, code, edition)
    }

    pub fn norm_ref(&self, input: &str) -> Result<NormRefOutput, ApiError> {
        self.session.norm_ref(input)
    }

    pub fn emit(
        &mut self,
        name: &str,
        source: &str,
        out_dir: &str,
        views: &[&str],
    ) -> Result<EmitOutput, ApiError> {
        self.session.emit_views(name, source, out_dir, views)
    }

    pub fn link(&self, units: &[(&str, &str)]) -> Result<LinkOutput, ApiError> {
        self.session.link_units(units)
    }

    pub fn read_artifact(&self, path: &str) -> Result<Vec<u8>, ApiError> {
        Ok(self.session.fs().read(path)?)
    }
}
