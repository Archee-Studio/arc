pub mod args;
pub mod cmd;
mod diff_ast;
pub mod error;
pub mod files;
pub mod guide;
pub mod lsp;
pub mod mcp;
pub mod render;
mod saved;
mod scene;
mod sheet;

use arc_sys::format::{Format, names};
use arc_sys::fs::Fs;

use crate::args::{ARC_VERSION, Command, help_all, help_short, help_verb, parse_cli, verb_name, wants_json_error};
use crate::cmd::build::{cmd_build, formats};
use crate::cmd::check::{CheckOpts, cmd_check};
use crate::cmd::core::{cmd_fmt, cmd_new, format_error_for_verb};
use crate::cmd::diff::{DiffOpts, cmd_diff};
use crate::cmd::edit::cmd_edit;
use crate::cmd::find::cmd_find;
use crate::cmd::inspect::{MapOpts, cmd_map};
use crate::cmd::playground::cmd_run;
use crate::cmd::show::{ShowOpts, cmd_show};
use crate::cmd::test::cmd_test;
use crate::cmd::tools::{cmd_guide, cmd_lsp, cmd_mcp, cmd_pkg};
use crate::error::DriveError;

pub use crate::args::{GlobalOpts, ParsedCli};
pub use crate::error::{EXIT_CONFLICT, EXIT_FAIL, EXIT_IO, EXIT_OK, EXIT_SOLVER, EXIT_USAGE};
pub use crate::render::{CliOutput, OutputFormat};

pub fn run_cli(args: &[String], fs: &mut dyn Fs) -> CliOutput {
    run_with(args, fs, &formats())
}

pub fn run_with(args: &[String], fs: &mut dyn Fs, rows: &[Format]) -> CliOutput {
    let verb = verb_name(args);
    let parsed = match parse_cli(args) {
        Ok(p) => p,
        Err(err) => {
            let mut fallback = GlobalOpts::default();
            if wants_json_error(args) {
                fallback.format = OutputFormat::Json;
            }
            return format_error_for_verb(&err, &fallback, &verb);
        }
    };
    let global = parsed.global.clone();
    match dispatch(parsed, fs, rows) {
        Ok(out) => out,
        Err(err) => format_error_for_verb(&err, &global, &verb),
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
        Command::Check {
            paths,
            strict_release,
            package_check,
            fea,
            with,
            explain,
            ratchet,
            fix,
            limit,
            offset,
            count_only,
        } => cmd_check(
            fs,
            CheckOpts {
                paths: &paths,
                strict_release,
                package_check,
                fea,
                with: &with,
                explain: explain.as_deref(),
                ratchet: ratchet.as_deref(),
                fix: fix.as_ref(),
                limit,
                offset,
                count_only,
            },
            g,
        ),
        Command::Find(args) => cmd_find(fs, &args, g),
        Command::Edit(args) => cmd_edit(fs, &args, g),
        Command::Build(args) => cmd_build(fs, rows, &args, g),
        Command::Diff { before, after, strict, with, fields, limit, offset, count_only } => cmd_diff(
            fs,
            &before,
            &after,
            DiffOpts {
                strict,
                with: &with,
                fields: fields.as_deref(),
                limit,
                offset,
                count_only,
            },
            g,
        ),
        Command::Test(args) => cmd_test(fs, &args, g),
        Command::Fmt { paths, check } => cmd_fmt(fs, &paths, check, g),
        Command::Map { paths, deps, ports, outline, docs, with, fields } => cmd_map(
            fs,
            &paths,
            MapOpts {
                deps,
                ports,
                outline,
                docs,
                with: &with,
                fields: fields.as_deref(),
            },
            g,
        ),
        Command::Show { symbol, path, sig, ports, provenance, callers, docs, with, fields } => {
            if !(sig || provenance || callers) && fs.is_dir(&symbol).unwrap_or(false) {
                let paths: Vec<String> = std::iter::once(symbol).chain(path).collect();
                let opts = MapOpts {
                    deps: false,
                    ports,
                    outline: false,
                    docs,
                    with: &with,
                    fields: fields.as_deref(),
                };
                return cmd_map(fs, &paths, opts, g);
            }
            cmd_show(
                fs,
                &symbol,
                path.as_deref(),
                ShowOpts {
                    sig,
                    ports,
                    provenance,
                    callers,
                    docs,
                    with: &with,
                    fields: fields.as_deref(),
                },
                g,
            )
        }
        Command::Unfold { file, out, since } => {
            crate::cmd::unfold::cmd_unfold(fs, &file, out.as_deref(), since.as_deref(), g)
        }
        Command::Pkg { action, target, path } => {
            cmd_pkg(fs, &action, target.as_deref(), path.as_deref(), g)
        }
        Command::Run(args) => cmd_run(fs, &args, g),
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
        "build" => {
            let mut out = "Formats:\n".to_owned();
            for row in some(|row| row.write.is_some()) {
                let all = names(&[row]).join(" ");
                out.push_str(&format!("  {all}: the {}", row.carries.as_str()));
                if !row.without.is_empty() {
                    out.push_str(&format!(", without {}", row.without));
                }
                out.push('\n');
            }
            out.push_str(&format!(
                "Reads (with --to arcl): {}\n",
                names_of(&some(|row| row.read.is_some()))
            ));
            out
        }
        _ => String::new(),
    }
}

fn names_of(rows: &[Format]) -> String {
    rows.iter().map(|row| row.name).collect::<Vec<_>>().join(" ")
}
