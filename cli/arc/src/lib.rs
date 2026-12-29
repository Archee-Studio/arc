pub mod lsp;
pub mod mcp;
pub mod args;
pub mod cmd;
mod diff_ast;
pub mod error;
pub mod files;
pub mod guide;
pub mod render;
mod scene;
mod sheet;
mod verify;
pub mod workload;

use arc_sys::fs::Fs;

use crate::args::{ARC_VERSION, Command, help_all, help_short, help_verb, parse_cli, wants_json_error};
use crate::cmd::build::{BuildOpts, cmd_build};
use crate::cmd::check::cmd_check;
use crate::cmd::core::{cmd_fmt, cmd_link, cmd_lint, cmd_new, format_error_output};
use crate::cmd::diff::cmd_diff;
use crate::cmd::gate::cmd_gate;
use crate::cmd::inspect::{ExportOpts, MapOpts, RewriteOpts, cmd_export, cmd_import, cmd_map, cmd_rewrite};
use crate::cmd::playground::cmd_playground;
use crate::cmd::show::{ShowOpts, cmd_show};
use crate::cmd::skill::cmd_skill;
use crate::cmd::tools::{cmd_cache, cmd_guide, cmd_lsp, cmd_mcp, cmd_pkg};
use crate::cmd::verify::{VerifyOpts, cmd_prove, cmd_test, cmd_verify};
use crate::error::DriveError;
use crate::scene::focus_2d::FocusOpts;

pub use crate::args::{GlobalOpts, ParsedCli};
pub use crate::error::{EXIT_FAIL, EXIT_OK, EXIT_USAGE};
pub use crate::render::{CliOutput, OutputFormat};

pub fn run_cli(args: &[String], fs: &mut dyn Fs) -> CliOutput {
    let parsed = match parse_cli(args) {
        Ok(p) => p,
        Err(err) => {
            let mut fallback = GlobalOpts::default();
            if wants_json_error(args) {
                fallback.format = OutputFormat::Json;
            }
            return format_error_output(&err, &fallback);
        }
    };
    let global = parsed.global.clone();
    match dispatch(parsed, fs) {
        Ok(out) => out,
        Err(err) => format_error_output(&err, &global),
    }
}

fn dispatch(parsed: ParsedCli, fs: &mut dyn Fs) -> Result<CliOutput, DriveError> {
    let g = &parsed.global;
    match parsed.command {
        Command::Help { all, verb } => {
            let text = match (all, verb.as_deref()) {
                (true, _) => help_all(),
                (false, Some(v)) => help_verb(v).to_owned(),
                (false, None) => help_short().to_owned(),
            };
            Ok(CliOutput::ok(text))
        }
        Command::Version => Ok(CliOutput::ok(format!("{ARC_VERSION}\n"))),
        Command::New { path, lib, workspace, name } => {
            cmd_new(fs, &path, lib, workspace || g.workspace, name.as_deref(), g)
        }
        Command::Check { paths, strict_release, package_check, explain } => {
            cmd_check(fs, &paths, strict_release, package_check, explain.as_deref(), g)
        }
        Command::Build { path, emit, out_dir, profile, focus, focus_width, drawing_backend } => cmd_build(
            fs,
            BuildOpts {
                path: path.as_deref(),
                emit_list: &emit,
                out_dir: &out_dir,
                profile: &profile,
                focus: FocusOpts { query: focus.as_deref(), width_px: focus_width },
                drawing_backend: drawing_backend.as_deref(),
            },
            g,
        ),
        Command::Diff { before, after, strict } => cmd_diff(fs, &before, &after, strict, g),
        Command::Link { units, out, eco } => {
            cmd_link(fs, &units, out.as_deref(), eco.as_deref(), g)
        }
        Command::Test { paths, filter, seed, replay, fail_fast } => {
            cmd_test(fs, &paths, filter.as_deref(), seed, replay.as_deref(), fail_fast, g)
        }
        Command::Prove { path, export_lean, strict_assumptions } => {
            cmd_prove(fs, path.as_deref(), export_lean.as_deref(), strict_assumptions, g)
        }
        Command::Verify { path, fea, steps, clearance_mm, max_bodies } => {
            cmd_verify(
                fs,
                path.as_deref(),
                VerifyOpts { fea, steps, clearance_mm, max_bodies },
                g,
            )
        }
        Command::Lint { paths, strict_release, ratchet } => {
            cmd_lint(fs, &paths, strict_release, ratchet.as_deref(), g)
        }
        Command::Fmt { paths, check } => cmd_fmt(fs, &paths, check, g),
        Command::Map { paths, deps, ports, assumptions, outline, docs } => {
            cmd_map(fs, &paths, MapOpts { deps, ports, assumptions, outline, docs }, g)
        }
        Command::Show { symbol, path, sig, ports, provenance, callers, docs } => {
            cmd_show(
                fs,
                &symbol,
                path.as_deref(),
                ShowOpts { sig, ports, provenance, callers, docs },
                g,
            )
        }
        Command::Import { file, out, dry_run, report } => {
            cmd_import(fs, &file, out.as_deref(), dry_run, report, g)
        }
        Command::Export { file, in_place, format, out, focus, focus_width, drawing_backend } => cmd_export(
            fs,
            ExportOpts {
                file: &file,
                in_place,
                format_ext: format.as_deref(),
                out_path: out.as_deref(),
                focus: FocusOpts { query: focus.as_deref(), width_px: focus_width },
                drawing_backend: drawing_backend.as_deref(),
            },
            g,
        ),
        Command::Rewrite {
            file,
            pass,
            body,
            code,
            edition,
            binding,
            origin,
            from,
            to,
            apply,
            dry_run,
        } => cmd_rewrite(
            fs,
            &file,
            RewriteOpts {
                pass: &pass,
                body: body.as_deref(),
                code: code.as_deref(),
                edition: edition.as_deref(),
                binding: binding.as_deref(),
                origin: origin.as_deref(),
                from: from.as_deref(),
                to: to.as_deref(),
                apply,
                dry_run,
            },
            g,
        ),
        Command::Pkg { action, target, path } => {
            cmd_pkg(fs, &action, target.as_deref(), path.as_deref(), g)
        }
        Command::Playground { file, port, knobs } => {
            cmd_playground(file.as_deref(), port, knobs.as_deref())
        }
        Command::Cache { action, max_gb, dry_run } => cmd_cache(&action, max_gb, dry_run, g),
        Command::Lsp => cmd_lsp(),
        Command::Mcp => cmd_mcp(),
        Command::Guide { topic } => cmd_guide(topic.as_deref(), g),
        Command::Skill { page } => cmd_skill(page.as_deref(), g),
        Command::Gate { file, stage } => cmd_gate(fs, &file, &stage, g),
    }
}
