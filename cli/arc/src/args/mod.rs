mod build;
mod help;
mod ops;
pub mod verbs;
mod verify;

pub use build::BuildArgs;
pub use help::{help_all, help_short, help_verb};
pub use ops::FixArgs;
pub use verify::TestArgs;

use crate::error::DriveError;
use crate::render::OutputFormat;

pub const ARC_VERSION: &str = "arc 0.1.0";

#[derive(Clone, Debug, Default)]
pub struct GlobalOpts {
    pub workspace: bool,
    pub format: OutputFormat,
    pub locked: bool,
    pub frozen: bool,
    pub quiet: bool,
}

#[derive(Clone, Debug)]
pub enum Command {
    Help { all: bool, verb: Option<String> },
    Version,
    New {
        path: String,
        lib: bool,
        workspace: bool,
        name: Option<String>,
    },
    Check {
        paths: Vec<String>,
        strict_release: bool,
        package_check: bool,
        explain: Option<String>,
        ratchet: Option<String>,
        fix: Option<FixArgs>,
    },
    Build(BuildArgs),
    Diff {
        before: String,
        after: String,
        strict: bool,
    },
    Test(TestArgs),
    Fmt {
        paths: Vec<String>,
        check: bool,
    },
    Map {
        paths: Vec<String>,
        deps: bool,
        ports: bool,
        assumptions: bool,
        outline: bool,
        docs: bool,
    },
    Show {
        symbol: String,
        path: Option<String>,
        sig: bool,
        ports: bool,
        provenance: bool,
        callers: bool,
        docs: bool,
    },
    Import {
        file: String,
        out: Option<String>,
        dry_run: bool,
        report: bool,
    },
    Pkg {
        action: String,
        target: Option<String>,
        path: Option<String>,
    },
    Run {
        file: Option<String>,
        port: u16,
        knobs: Option<String>,
    },
    Cache {
        action: String,
        max_gb: Option<f64>,
        dry_run: bool,
    },
    Lsp,
    Mcp,
    Guide { topic: Option<String> },
}

#[derive(Clone, Debug)]
pub struct ParsedCli {
    pub global: GlobalOpts,
    pub command: Command,
}

pub(crate) fn next_val(args: &[String], idx: &mut usize, flag: &str) -> Result<String, DriveError> {
    *idx = idx.saturating_add(1);
    args.get(*idx)
        .cloned()
        .ok_or_else(|| DriveError::Usage(format!("flag `{flag}` expects a value")))
}

fn parse_format(val: &str) -> Result<OutputFormat, DriveError> {
    match val {
        "tty" => Ok(OutputFormat::Tty),
        "compact" => Ok(OutputFormat::Compact),
        "json" => Ok(OutputFormat::Json),
        other => Err(DriveError::Usage(format!("invalid --format `{other}` (tty|compact|json)"))),
    }
}

fn try_global(
    arg: &str,
    args: &[String],
    idx: &mut usize,
    g: &mut GlobalOpts,
) -> Result<bool, DriveError> {
    if arg == "--workspace" {
        g.workspace = true;
    } else if arg == "--json" {
        g.format = OutputFormat::Json;
    } else if arg == "--format" {
        g.format = parse_format(&next_val(args, idx, arg)?)?;
    } else if let Some(v) = arg.strip_prefix("--format=") {
        g.format = parse_format(v)?;
    } else if arg == "--locked" {
        g.locked = true;
    } else if arg == "--frozen" {
        g.frozen = true;
    } else if arg == "-q" || arg == "--quiet" {
        g.quiet = true;
    } else {
        return Ok(false);
    }
    Ok(true)
}

fn verb_flag_takes_value(verb: &str, arg: &str) -> bool {
    match verb {
        "new" => arg == "--name",
        "check" | "c" => matches!(
            arg,
            "--explain" | "--ratchet" | "--body" | "--code" | "--edition" | "--binding" | "--origin"
        ),
        "build" | "b" => matches!(
            arg,
            "--emit" | "-o" | "--out-dir" | "--profile" | "--focus" | "--focus-width"
                | "--drawing-backend" | "--cad-engine" | "--into" | "--eco"
        ),
        "test" | "t" => matches!(
            arg,
            "--seed" | "--replay" | "--filter" | "--export-lean" | "--steps" | "--clearance-mm"
                | "--max-bodies"
        ),
        "import" => matches!(arg, "-o" | "--out"),
        "pkg" => arg == "--path",
        "run" => matches!(arg, "--port" | "--knobs"),
        "cache" => arg == "--max-gb",
        _ => false,
    }
}

fn is_global_value_flag(arg: &str) -> bool {
    arg == "--format"
}

pub(crate) fn wants_json_error(args: &[String]) -> bool {
    let mut json = false;
    let mut verb: Option<&str> = None;
    let mut i = 0_usize;
    while let Some(arg) = args.get(i) {
        if arg == "--" {
            break;
        }
        if let Some(v) = verb
            && verb_flag_takes_value(v, arg)
        {
            i = i.saturating_add(2);
            continue;
        }
        if arg == "--json" || arg == "--format=json" {
            json = true;
        } else if arg == "--format" {
            if let Some(next) = args.get(i.saturating_add(1)) {
                if next == "json" {
                    json = true;
                } else if matches!(next.as_str(), "tty" | "compact") {
                    json = false;
                }
                i = i.saturating_add(2);
                continue;
            }
        } else if matches!(arg.as_str(), "--format=tty" | "--format=compact") {
            json = false;
        } else if is_global_value_flag(arg) {
            i = i.saturating_add(2);
            continue;
        } else if verb.is_none() && !arg.starts_with('-') {
            verb = Some(arg.as_str());
        }
        i = i.saturating_add(1);
    }
    json
}

pub fn parse_cli(args: &[String]) -> Result<ParsedCli, DriveError> {
    let mut g = GlobalOpts::default();
    let mut verb: Option<String> = None;
    let mut rest: Vec<String> = Vec::new();
    let mut after_dd = false;
    let mut i = 0_usize;

    while i < args.len() {
        let Some(arg) = args.get(i) else { break };
        if after_dd {
            if verb.is_none() {
                verb = Some(arg.clone());
            } else {
                rest.push(arg.clone());
            }
            i = i.saturating_add(1);
            continue;
        }
        if arg == "--" {
            after_dd = true;
            if verb.is_some() {
                rest.push(arg.clone());
            }
            i = i.saturating_add(1);
            continue;
        }
        if verb.is_none() {
            if arg == "-h" || arg == "--help" {
                return Ok(ParsedCli { global: g, command: Command::Help { all: false, verb: None } });
            }
            if arg == "--help-all" {
                return Ok(ParsedCli { global: g, command: Command::Help { all: true, verb: None } });
            }
            if arg == "-V" || arg == "--version" {
                return Ok(ParsedCli { global: g, command: Command::Version });
            }
            if arg == "--skill" || arg.starts_with("--skill=") {
                return Err(help::moved("--skill"));
            }
            if try_global(arg, args, &mut i, &mut g)? {
                i = i.saturating_add(1);
                continue;
            }
            if arg.starts_with('-') {
                return Err(DriveError::Usage(format!("unknown option `{arg}`")));
            }
            if help::is_moved(arg) {
                return Err(help::moved(arg));
            }
            verb = Some(arg.clone());
        } else if let Some(v) = verb.as_deref()
            && verb_flag_takes_value(v, arg)
        {
            rest.push(arg.clone());
            i = i.saturating_add(1);
            if let Some(val) = args.get(i) {
                rest.push(val.clone());
            }
        } else if arg == "-h" || arg == "--help" {
            return Ok(ParsedCli {
                global: g,
                command: Command::Help { all: false, verb },
            });
        } else if arg == "--help-all" {
            return Ok(ParsedCli { global: g, command: Command::Help { all: true, verb: None } });
        } else if arg == "-V" || arg == "--version" {
            return Ok(ParsedCli { global: g, command: Command::Version });
        } else if try_global(arg, args, &mut i, &mut g)? {
            i = i.saturating_add(1);
            continue;
        } else {
            rest.push(arg.clone());
        }
        i = i.saturating_add(1);
    }

    let Some(v) = verb else {
        return Ok(ParsedCli { global: g, command: Command::Help { all: false, verb: None } });
    };
    let command = verbs::parse_verb(&v, &rest)?;
    Ok(ParsedCli { global: g, command })
}
