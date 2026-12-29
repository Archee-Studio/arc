use std::env;
use std::path::PathBuf;
use std::process::ExitCode;

use arc_dev::audit::{BYTES_PER_TOKEN, DEFAULT_MAX_TOKENS, audit_size, audit_staged};
use arc_dev::docs::check_docs;
use arc_dev::examples::check_examples;
use arc_dev::sig::{SigTarget, generate_sig};
use arc_dev::write_text;

const USAGE: &str = "usage:
  arc-dev gen-sig <std|pkg|kits> [--root DIR] [--out PATH]
  arc-dev check-docs [--root DIR]
  arc-dev check-examples --dir DIR [--root DIR] [--arc BIN]
  arc-dev audit-size [--root DIR] [--max-tokens N] [--staged] [PATH...]";

enum Command {
    Help,
    Version,
    GenSig {
        target: SigTarget,
        root: PathBuf,
        out: Option<PathBuf>,
    },
    CheckDocs {
        root: PathBuf,
    },
    CheckExamples {
        root: PathBuf,
        arc_bin: PathBuf,
        dir: PathBuf,
    },
    AuditSize {
        root: PathBuf,
        max_tokens: usize,
        staged: bool,
        paths: Vec<String>,
    },
}

fn next_value(iter: &mut impl Iterator<Item = String>, flag: &str) -> Result<String, String> {
    iter.next()
        .ok_or_else(|| format!("missing value for {flag}"))
}

fn parse_args(args: Vec<String>) -> Result<Command, String> {
    let mut iter = args.into_iter();
    let Some(sub) = iter.next() else {
        return Err("missing subcommand".to_owned());
    };

    match sub.as_str() {
        "-h" | "--help" => Ok(Command::Help),
        "-V" | "--version" => Ok(Command::Version),
        "gen-sig" => {
            let mut target: Option<SigTarget> = None;
            let mut root = PathBuf::from(".");
            let mut out: Option<PathBuf> = None;
            while let Some(arg) = iter.next() {
                match arg.as_str() {
                    "--root" => {
                        root = PathBuf::from(next_value(&mut iter, "--root")?);
                    }
                    "--out" => {
                        out = Some(PathBuf::from(next_value(&mut iter, "--out")?));
                    }
                    flag if flag.starts_with('-') => {
                        return Err(format!("unknown flag '{flag}' for gen-sig"));
                    }
                    raw => {
                        if target.is_some() {
                            return Err(format!("unexpected extra argument '{raw}'"));
                        }
                        target = Some(SigTarget::parse(raw).ok_or_else(|| {
                            format!("expected 'std', 'pkg', or 'kits', got '{raw}'")
                        })?);
                    }
                }
            }
            let target =
                target.ok_or_else(|| "missing target ('std', 'pkg', or 'kits')".to_owned())?;
            Ok(Command::GenSig { target, root, out })
        }
        "check-docs" => {
            let mut root = PathBuf::from(".");
            while let Some(arg) = iter.next() {
                match arg.as_str() {
                    "--root" => {
                        root = PathBuf::from(next_value(&mut iter, "--root")?);
                    }
                    other => {
                        return Err(format!("unknown argument '{other}' for check-docs"));
                    }
                }
            }
            Ok(Command::CheckDocs { root })
        }
        "check-examples" => {
            let mut root = PathBuf::from(".");
            let mut arc_bin = PathBuf::from("arc");
            let mut dir: Option<PathBuf> = None;
            while let Some(arg) = iter.next() {
                match arg.as_str() {
                    "--root" => {
                        root = PathBuf::from(next_value(&mut iter, "--root")?);
                    }
                    "--arc" => {
                        arc_bin = PathBuf::from(next_value(&mut iter, "--arc")?);
                    }
                    "--dir" => {
                        dir = Some(PathBuf::from(next_value(&mut iter, "--dir")?));
                    }
                    other => {
                        return Err(format!("unknown argument '{other}' for check-examples"));
                    }
                }
            }
            let dir = dir.ok_or_else(|| "missing required '--dir' for check-examples".to_owned())?;
            Ok(Command::CheckExamples { root, arc_bin, dir })
        }
        "audit-size" => {
            let mut root = PathBuf::from(".");
            let mut max_tokens = DEFAULT_MAX_TOKENS;
            let mut staged = false;
            let mut paths: Vec<String> = Vec::new();
            let mut after_dd = false;
            while let Some(arg) = iter.next() {
                if !after_dd && arg == "--" {
                    after_dd = true;
                    continue;
                }
                if after_dd {
                    paths.push(arg);
                    continue;
                }
                match arg.as_str() {
                    "--root" => {
                        root = PathBuf::from(next_value(&mut iter, "--root")?);
                    }
                    "--max-tokens" => {
                        let raw = next_value(&mut iter, "--max-tokens")?;
                        max_tokens = raw
                            .parse::<usize>()
                            .map_err(|err| format!("invalid --max-tokens '{raw}': {err}"))?;
                    }
                    "--staged" => {
                        staged = true;
                    }
                    flag if flag.starts_with('-') => {
                        return Err(format!("unknown argument '{flag}' for audit-size"));
                    }
                    path if staged => {
                        paths.push(path.to_owned());
                    }
                    other => {
                        return Err(format!("unknown argument '{other}' for audit-size"));
                    }
                }
            }
            Ok(Command::AuditSize {
                root,
                max_tokens,
                staged,
                paths,
            })
        }
        other => Err(format!("unknown subcommand '{other}'")),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let command = match parse_args(args) {
        Ok(cmd) => cmd,
        Err(err) => {
            eprintln!("error: {err}\n{USAGE}");
            return ExitCode::from(2);
        }
    };

    match command {
        Command::Help => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        Command::Version => {
            println!("arc-dev 0.1.0");
            ExitCode::SUCCESS
        }
        Command::GenSig { target, root, out } => match generate_sig(target, &root) {
            Ok(rendered) => {
                if let Some(out_path) = out {
                    if let Err(err) = write_text(&out_path, &rendered) {
                        eprintln!("error: {err}");
                        return ExitCode::FAILURE;
                    }
                } else {
                    print!("{rendered}");
                }
                ExitCode::SUCCESS
            }
            Err(err) => {
                eprintln!("error: {err}");
                ExitCode::FAILURE
            }
        },
        Command::CheckDocs { root } => match check_docs(&root) {
            Ok(report) => {
                if report.violations.is_empty() {
                    println!("check-docs: ok ({} files checked)", report.checked_files);
                    ExitCode::SUCCESS
                } else {
                    for v in &report.violations {
                        eprintln!("{}: [{}] {}", v.path, v.rule, v.detail);
                    }
                    eprintln!(
                        "check-docs: failed ({} violations in {} files)",
                        report.violations.len(),
                        report.checked_files
                    );
                    ExitCode::FAILURE
                }
            }
            Err(err) => {
                eprintln!("error: {err}");
                ExitCode::FAILURE
            }
        },
        Command::CheckExamples { root, arc_bin, dir } => {
            match check_examples(&root, &arc_bin, &dir) {
                Ok(report) => {
                    for failure in &report.failures {
                        eprintln!("FAIL {}: {}", failure.path, failure.detail);
                    }
                    println!("passed={} failed={}", report.passed, report.failed);
                    if report.failed == 0 && report.passed > 0 {
                        ExitCode::SUCCESS
                    } else {
                        ExitCode::FAILURE
                    }
                }
                Err(err) => {
                    eprintln!("error: {err}");
                    ExitCode::FAILURE
                }
            }
        }
        Command::AuditSize {
            root,
            max_tokens,
            staged,
            paths,
        } => {
            let result = if staged {
                audit_staged(&root, max_tokens, &paths)
            } else {
                audit_size(&root, max_tokens)
            };
            match result {
                Ok(report) => {
                    if staged {
                        if report.violations.is_empty() {
                            return ExitCode::SUCCESS;
                        }
                        let max_bytes = max_tokens.saturating_mul(BYTES_PER_TOKEN);
                        eprintln!(
                            "blocked: {} staged file(s) exceed {} tokens ({max_bytes} bytes, tokens = ceil(bytes / {BYTES_PER_TOKEN})):",
                            report.violations.len(),
                            report.max_tokens
                        );
                        for entry in &report.violations {
                            let over = entry.tokens.saturating_sub(report.max_tokens);
                            eprintln!(
                                "  {}: {} tokens ({} bytes, +{over} over)",
                                entry.path, entry.tokens, entry.bytes
                            );
                        }
                        eprintln!(
                            "split each file along responsibility boundaries into smaller cohesive modules (<{} tokens); mark machine-generated files with `@generated` or place under generated/.",
                            report.max_tokens
                        );
                        return ExitCode::FAILURE;
                    }
                    println!(
                        "audit-size: {} files scanned (budget: {} tokens)",
                        report.scanned_files, report.max_tokens
                    );
                    for entry in &report.top_files {
                        println!(
                            "  {:>6} tok  ({:>6} B)  {}",
                            entry.tokens, entry.bytes, entry.path
                        );
                    }
                    if report.violations.is_empty() {
                        ExitCode::SUCCESS
                    } else {
                        for entry in &report.violations {
                            eprintln!(
                                "OVER {}: {} tokens ({} bytes, budget {})",
                                entry.path, entry.tokens, entry.bytes, report.max_tokens
                            );
                        }
                        ExitCode::FAILURE
                    }
                }
                Err(err) => {
                    eprintln!("error: {err}");
                    ExitCode::FAILURE
                }
            }
        }
    }
}
