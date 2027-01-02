use std::fmt::Write as _;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use arc_compiler::syntax::parse;
use arc_playground::{PlaygroundOptions, serve_blocking};
use arc_sys::fs::Fs;

use crate::args::{GlobalOpts, RunArgs, TestArgs};
use crate::cmd::check::{CheckOpts, cmd_check};
use crate::cmd::prove::{prove_prop, props};
use crate::cmd::tools::{cmd_lsp, cmd_mcp};
use crate::error::{DriveError, EXIT_FAIL};
use crate::files::{collect_arcl_files, read_utf8};
use crate::render::{CliOutput, OutputFormat, envelope_json, json_escape, toon_kv, toon_table};

pub const DEFAULT_PLAYGROUND_PORT: u16 = 4173;
const LOOPBACK_HOST: &str = "127.0.0.1";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlaygroundLayout {
    pub root_dir: PathBuf,
    pub target_file: Option<PathBuf>,
    pub knobs_dir: Option<PathBuf>,
}

pub fn resolve_playground_layout(
    cwd: &Path,
    file: Option<&str>,
    knobs: Option<&str>,
) -> Result<PlaygroundLayout, DriveError> {
    let knobs_override = match knobs {
        Some(raw) => Some(resolve_existing_dir(cwd, raw, "--knobs")?),
        None => None,
    };

    let Some(raw_file) = file else {
        return Ok(PlaygroundLayout {
            root_dir: canonical_or_self(cwd),
            target_file: None,
            knobs_dir: knobs_override,
        });
    };

    let abs_file = resolve_existing_path(cwd, raw_file)?;
    if abs_file.is_dir() {
        let knobs_dir = knobs_override.or_else(|| Some(abs_file.clone()));
        Ok(PlaygroundLayout {
            root_dir: abs_file,
            target_file: None,
            knobs_dir,
        })
    } else {
        let root_dir = abs_file
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| canonical_or_self(cwd));
        Ok(PlaygroundLayout {
            root_dir,
            target_file: Some(abs_file),
            knobs_dir: knobs_override,
        })
    }
}

pub fn cmd_run(
    fs: &mut dyn Fs,
    args: &RunArgs,
    global: &GlobalOpts,
) -> Result<CliOutput, DriveError> {
    if args.with.iter().any(|w| w == "lsp") {
        return cmd_lsp();
    }
    if args.with.iter().any(|w| w == "mcp") {
        return cmd_mcp();
    }
    if args.with.iter().any(|w| w == "prove") {
        return cmd_run_prove(fs, args, global);
    }
    if args.with.iter().any(|w| w == "fea") {
        let paths = args.file.clone().into_iter().collect::<Vec<_>>();
        return cmd_check(
            fs,
            CheckOpts {
                paths: &paths,
                strict_release: false,
                package_check: false,
                fea: true,
                with: &args.with,
                explain: None,
                ratchet: None,
                fix: None,
                limit: None,
                offset: 0,
                count_only: false,
            },
            global,
        );
    }
    if let Some(script_path) = args.script.as_deref() {
        let source = read_utf8(fs, script_path)?;
        return cmd_run_expr(fs, &source, script_path, args, global);
    }
    if let Some(expr) = args.expr.as_deref() {
        return cmd_run_expr(fs, expr, "-e", args, global);
    }
    cmd_playground(args.file.as_deref(), args.port, args.knobs.as_deref())
}

fn cmd_run_prove(
    fs: &mut dyn Fs,
    args: &RunArgs,
    global: &GlobalOpts,
) -> Result<CliOutput, DriveError> {
    let inputs = args.file.clone().into_iter().collect::<Vec<_>>();
    let files = collect_arcl_files(fs, &inputs)?;
    if files.is_empty() {
        return Err(DriveError::MissingFile("no .arcl files to prove".to_owned()));
    }
    let mut rows = Vec::new();
    let mut lean_files = Vec::new();
    let mut failed = false;
    for file in &files {
        let source = read_utf8(fs, file)?;
        let parsed = parse(&source);
        if let Some(first) = parsed.errors.first() {
            return Err(DriveError::Syntax(format!("{file}: {}", first.message)));
        }
        for prop in props(&parsed.file) {
            if args.filter.as_deref().is_some_and(|f| !prop.name.contains(f)) {
                continue;
            }
            let row = prove_prop(fs, file, prop, args.out.as_deref(), &mut lean_files)?;
            if row.outcome == "counterexample" {
                failed = true;
            }
            rows.push(row);
        }
    }
    let code = if failed { EXIT_FAIL } else { 0 };
    match global.format {
        OutputFormat::Json => {
            let items: Vec<String> = rows
                .iter()
                .map(|r| {
                    format!(
                        "{{\"file\":{},\"prop\":{},\"outcome\":{},\"boxes_checked\":{},\"reason\":{}}}",
                        json_escape(&r.file),
                        json_escape(&r.prop),
                        json_escape(r.outcome),
                        r.boxes,
                        json_escape(&r.reason),
                    )
                })
                .collect();
            let lean_j: Vec<String> = lean_files.iter().map(|p| json_escape(p)).collect();
            let data = format!(
                "{{\"mode\":\"prove\",\"count\":{},\"proofs\":[{}],\"lean_files\":[{}]}}",
                rows.len(),
                items.join(","),
                lean_j.join(","),
            );
            let extra = format!("\"proofs\":[{}],\"lean_files\":[{}]", items.join(","), lean_j.join(","));
            Ok(CliOutput::fail(
                code,
                envelope_json(!failed, "run", None, &data, &[], &[], &extra),
                String::new(),
            ))
        }
        OutputFormat::Toon => {
            let mut out = toon_kv(&[
                ("verb", "run".to_owned()),
                ("mode", "prove".to_owned()),
                ("count", rows.len().to_string()),
            ]);
            let table: Vec<Vec<String>> = rows
                .iter()
                .map(|r| vec![r.file.clone(), r.prop.clone(), r.outcome.to_owned(), r.boxes.to_string()])
                .collect();
            out.push_str(&toon_table(&["file", "prop", "outcome", "boxes"], &table));
            Ok(CliOutput::fail(code, out, String::new()))
        }
        OutputFormat::Text | OutputFormat::Compact => {
            let mut out = format!("prove: {} property(ies)\n", rows.len());
            for r in &rows {
                let _w = writeln!(&mut out, "  [{}] {}::{}", r.outcome, r.file, r.prop);
            }
            Ok(CliOutput::fail(code, out, String::new()))
        }
    }
}

fn cmd_run_expr(
    fs: &mut dyn Fs,
    source: &str,
    label: &str,
    args: &RunArgs,
    global: &GlobalOpts,
) -> Result<CliOutput, DriveError> {
    let parsed = parse(source);
    if let Some(first) = parsed.errors.first() {
        return Err(DriveError::Syntax(format!("{label}: {}", first.message)));
    }
    let test_args = TestArgs {
        paths: if label == "-e" { Vec::new() } else { vec![label.to_owned()] },
        filter: args.filter.clone(),
        seed: 0,
        replay: None,
        fail_fast: false,
        export_lean: args.out.clone(),
        fea: args.with.iter().any(|w| w == "fea"),
        clearance_mm: None,
        max_bodies: None,
    };
    if label != "-e" && fs.exists(label).unwrap_or(false) {
        return crate::cmd::test::cmd_test(fs, &test_args, global);
    }
    let items = parsed.file.items.len();
    match global.format {
        OutputFormat::Json => {
            let data = format!(
                "{{\"mode\":\"eval\",\"source\":{},\"items\":{items},\"dry_run\":{}}}",
                json_escape(label),
                args.dry_run
            );
            Ok(CliOutput::ok(envelope_json(true, "run", None, &data, &[], &[], "")))
        }
        OutputFormat::Toon => Ok(CliOutput::ok(toon_kv(&[
            ("verb", "run".to_owned()),
            ("mode", "eval".to_owned()),
            ("items", items.to_string()),
        ]))),
        OutputFormat::Text | OutputFormat::Compact => {
            Ok(CliOutput::ok(format!("run ok ({label}: {items} item(s))\n")))
        }
    }
}

pub fn cmd_playground(
    file: Option<&str>,
    port: u16,
    knobs: Option<&str>,
) -> Result<CliOutput, DriveError> {
    let cwd = std::env::current_dir()
        .map_err(|err| DriveError::Io(format!("failed to read current directory: {err}")))?;
    let layout = resolve_playground_layout(&cwd, file, knobs)?;
    let opts = PlaygroundOptions {
        host: LOOPBACK_HOST.to_owned(),
        port,
        root_dir: layout.root_dir,
        target_file: layout.target_file,
        knobs_dir: layout.knobs_dir,
    };
    let mut stdout = io::stdout();
    drop(writeln!(stdout, "Arc Playground listening at http://localhost:{port}"));
    drop(stdout.flush());
    serve_blocking(opts).map_err(|err| DriveError::Io(err.to_string()))?;
    Ok(CliOutput::ok(String::new()))
}

fn resolve_existing_path(cwd: &Path, raw: &str) -> Result<PathBuf, DriveError> {
    let candidate = {
        let p = Path::new(raw);
        if p.is_absolute() {
            p.to_path_buf()
        } else {
            cwd.join(p)
        }
    };
    if !candidate.exists() {
        return Err(DriveError::MissingFile(raw.to_owned()));
    }
    fs::canonicalize(&candidate)
        .map_err(|err| DriveError::Io(format!("failed to resolve `{raw}`: {err}")))
}

fn resolve_existing_dir(cwd: &Path, raw: &str, flag: &str) -> Result<PathBuf, DriveError> {
    let resolved = resolve_existing_path(cwd, raw)?;
    if !resolved.is_dir() {
        return Err(DriveError::Usage(format!("{flag} `{raw}` is not a directory")));
    }
    Ok(resolved)
}

fn canonical_or_self(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}
