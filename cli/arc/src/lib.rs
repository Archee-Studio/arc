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
mod saved;
mod sheet;

use arc_sys::fs::Fs;

use crate::args::{ARC_VERSION, Command, help_all, help_short, help_verb, parse_cli, wants_json_error};
use arc_sys::format::{Format, names};

use crate::cmd::build::{cmd_build, formats};
use crate::cmd::check::{CheckOpts, cmd_check};
use crate::cmd::core::{cmd_fmt, cmd_new, format_error_output};
use crate::cmd::diff::cmd_diff;
use crate::cmd::inspect::{MapOpts, cmd_import, cmd_map};
use crate::cmd::playground::cmd_playground;
use crate::cmd::show::{ShowOpts, cmd_show};
use crate::cmd::test::cmd_test;
use crate::cmd::tools::{cmd_guide, cmd_lsp, cmd_mcp, cmd_pkg};
use crate::error::DriveError;

pub use crate::args::{GlobalOpts, ParsedCli};
pub use crate::error::{EXIT_FAIL, EXIT_OK, EXIT_USAGE};
pub use crate::render::{CliOutput, OutputFormat};

pub fn run_cli(args: &[String], fs: &mut dyn Fs) -> CliOutput {
    run_with(args, fs, &formats())
}

pub fn run_with(args: &[String], fs: &mut dyn Fs, rows: &[Format]) -> CliOutput {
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
    match dispatch(parsed, fs, rows) {
        Ok(out) => out,
        Err(err) => format_error_output(&err, &global),
    }
}

fn dispatch(parsed: ParsedCli, fs: &mut dyn Fs, rows: &[Format]) -> Result<CliOutput, DriveError> {
    let g = &parsed.global;
    match parsed.command {
        Command::Help { all, verb } => {
            let text = match (all, verb.as_deref()) {
                (true, _) => help_all(),
                (false, Some(v)) => format!("{}{}", help_verb(v), known(v, rows)),
                (false, None) => help_short().to_owned(),
            };
            Ok(CliOutput::ok(text))
        }
        Command::Version => Ok(CliOutput::ok(format!("{ARC_VERSION}\n"))),
        Command::New { path, lib, workspace, name } => {
            cmd_new(fs, &path, lib, workspace || g.workspace, name.as_deref(), g)
        }
        Command::Check { paths, strict_release, package_check, fea, explain, ratchet, fix } => cmd_check(
            fs,
            CheckOpts {
                paths: &paths,
                strict_release,
                package_check,
                fea,
                explain: explain.as_deref(),
                ratchet: ratchet.as_deref(),
                fix: fix.as_ref(),
            },
            g,
        ),
        Command::Build(args) => cmd_build(fs, rows, &args, g),
        Command::Diff { before, after, strict } => cmd_diff(fs, &before, &after, strict, g),
        Command::Test(args) => cmd_test(fs, &args, g),
        Command::Fmt { paths, check } => cmd_fmt(fs, &paths, check, g),
        Command::Map { paths, deps, ports, outline, docs } => {
            cmd_map(fs, &paths, MapOpts { deps, ports, outline, docs }, g)
        }
        Command::Show { symbol, path, sig, ports, provenance, callers, docs } => {
            if !(sig || provenance || callers) && fs.is_dir(&symbol).unwrap_or(false) {
                let paths: Vec<String> = std::iter::once(symbol).chain(path).collect();
                let opts = MapOpts { deps: false, ports, outline: false, docs };
                return cmd_map(fs, &paths, opts, g);
            }
            cmd_show(
                fs,
                &symbol,
                path.as_deref(),
                ShowOpts { sig, ports, provenance, callers, docs },
                g,
            )
        }
        Command::Unfold { file, out, since } => {
            crate::cmd::unfold::cmd_unfold(fs, &file, out.as_deref(), since.as_deref(), g)
        }
        Command::Import { file, out, dry_run, report } => {
            cmd_import(fs, rows, &file, out.as_deref(), dry_run, report, g)
        }
        Command::Pkg { action, target, path } => {
            cmd_pkg(fs, &action, target.as_deref(), path.as_deref(), g)
        }
        Command::Run { file, port, knobs } => {
            cmd_playground(file.as_deref(), port, knobs.as_deref())
        }
        Command::Lsp => cmd_lsp(),
        Command::Mcp => cmd_mcp(),
        Command::Guide { topic } => cmd_guide(topic.as_deref(), g),
    }
}

fn known(verb: &str, rows: &[Format]) -> String {
    let some = |own: fn(&Format) -> bool| -> Vec<Format> {
        rows.iter().filter(|row| own(row)).copied().collect()
    };
    match verb {
        "build" | "b" => {
            let mut out = "Formats:\n".to_owned();
            for row in some(|row| row.write.is_some()) {
                let all = names(&[row]).join(" ");
                out.push_str(&format!("  {all}: the {}", row.carries.as_str()));
                if !row.without.is_empty() {
                    out.push_str(&format!(", without {}", row.without));
                }
                out.push('\n');
            }
            out
        }
        "import" => format!("Reads: {}\n", names_of(&some(|row| row.read.is_some()))),
        _ => String::new(),
    }
}

fn names_of(rows: &[Format]) -> String {
    rows.iter().map(|row| row.name).collect::<Vec<_>>().join(" ")
}
