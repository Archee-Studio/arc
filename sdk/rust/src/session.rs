use arc_compiler::air::SemVer;
use arc_compiler::check::compile_unit;
use arc_sys::fs::{Fs, MemFs};

use crate::emit::{run_emit_views, run_link_units};
use crate::error::ApiError;
use crate::inspect::{
    run_eval_part, run_fmt, run_lint, run_map, run_norm_ref, run_rewrite_pin_norm,
};
use crate::types::{
    CheckOutput, EmitOutput, EmitView, EvalOutput, FmtOutput, LinkOutput, LintOutput, MapOutput,
    NormRefOutput, RewriteOutput,
};

#[derive(Debug)]
pub struct ArcSession<F: Fs> {
    fs: F,
}

impl ArcSession<MemFs> {
    #[must_use]
    pub fn in_memory() -> Self {
        Self::new(MemFs::new())
    }
}

impl<F: Fs> ArcSession<F> {
    #[must_use]
    pub const fn new(fs: F) -> Self {
        Self { fs }
    }

    #[must_use]
    pub const fn fs(&self) -> &F {
        &self.fs
    }

    #[must_use]
    pub const fn fs_mut(&mut self) -> &mut F {
        &mut self.fs
    }

    #[must_use]
    pub fn into_fs(self) -> F {
        self.fs
    }

    pub fn check(&self, name: &str, source: &str) -> Result<CheckOutput, ApiError> {
        let file_name = if name.ends_with(".arcl") {
            name.to_owned()
        } else {
            format!("{name}.arcl")
        };
        let compiled = compile_unit(name, SemVer::new(0, 1, 0), &[(file_name.as_str(), source)])?;
        let lint = run_lint(&file_name, source, false);
        let part_ports: usize = compiled
            .checked
            .parts
            .values()
            .map(|p| p.ports.len())
            .sum();
        Ok(CheckOutput {
            seal_id: compiled.seal_id.to_string(),
            body_id: compiled.body_id.to_string(),
            parts: compiled.checked.parts.len(),
            ports: compiled.checked.ports.len().saturating_add(part_ports),
            air_bytes: compiled.packet.bytes.len(),
            lint_warnings: lint.warning_count,
        })
    }

    pub fn eval_part(&self, source: &str, part_name: &str) -> Result<EvalOutput, ApiError> {
        run_eval_part(source, part_name)
    }

    pub fn fmt(&self, source: &str) -> Result<FmtOutput, ApiError> {
        run_fmt(source)
    }

    pub fn lint(
        &self,
        name: &str,
        source: &str,
        strict_release: bool,
    ) -> Result<LintOutput, ApiError> {
        if name.trim().is_empty() {
            return Err(ApiError::InvalidInput {
                context: "file name must not be empty",
            });
        }
        Ok(run_lint(name, source, strict_release))
    }

    pub fn map(&self, name: &str, source: &str) -> Result<MapOutput, ApiError> {
        run_map(name, source)
    }

    pub fn rewrite_pin_norm(
        &self,
        source: &str,
        body: &str,
        code: &str,
        edition: &str,
    ) -> Result<RewriteOutput, ApiError> {
        run_rewrite_pin_norm(source, body, code, edition)
    }

    pub fn norm_ref(&self, input: &str) -> Result<NormRefOutput, ApiError> {
        run_norm_ref(input)
    }

    pub fn emit_views(
        &mut self,
        name: &str,
        source: &str,
        out_dir: &str,
        views: &[EmitView],
    ) -> Result<EmitOutput, ApiError> {
        run_emit_views(&mut self.fs, name, source, out_dir, views)
    }

    pub fn link_units(&self, units: &[(&str, &str)]) -> Result<LinkOutput, ApiError> {
        run_link_units(units)
    }
}
