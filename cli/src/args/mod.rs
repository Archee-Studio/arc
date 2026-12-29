mod help;
mod ops;
pub mod verbs;
mod verify;

pub use help::{help_all, help_short, help_verb};

use crate::error::DriveError;
use crate::render::{ColorMode, OutputFormat};

pub const ARC_VERSION: &str = "arc 0.1.0";

#[derive(Clone, Debug, Default)]
pub struct GlobalOpts {
    pub package: Option<String>,
    pub workspace: bool,
    pub manifest_path: Option<String>,
    pub format: OutputFormat,
    pub color: ColorMode,
    pub offline: bool,
    pub locked: bool,
    pub frozen: bool,
    pub all_errors: bool,
    pub self_profile: bool,
    pub quiet: bool,
    pub verbose: bool,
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
    },
    Build {
        path: Option<String>,
        emit: Vec<String>,
        out_dir: String,
        profile: String,
        focus: Option<String>,
        focus_width: u32,
        drawing_backend: Option<String>,
    },
    Diff {
        before: String,
        after: String,
        strict: bool,
    },
    Link {
        units: Vec<String>,
        out: Option<String>,
        eco: Option<String>,
    },
    Test {
        paths: Vec<String>,
        filter: Option<String>,
        seed: u64,
        replay: Option<String>,
        fail_fast: bool,
    },
    Prove {
        path: Option<String>,
        export_lean: Option<String>,
        strict_assumptions: bool,
    },
    Verify {
        path: Option<String>,
        fea: bool,
        steps: usize,
        clearance_mm: f64,
        max_bodies: Option<usize>,
    },
    Lint {
        paths: Vec<String>,
        strict_release: bool,
        ratchet: Option<String>,
        dry_run: bool,
    },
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
    Export {
        file: String,
        in_place: bool,
        format: Option<String>,
        out: Option<String>,
        focus: Option<String>,
        focus_width: u32,
        drawing_backend: Option<String>,
    },
    Rewrite {
        file: String,
        pass: String,
        body: Option<String>,
        code: Option<String>,
        edition: Option<String>,
        binding: Option<String>,
        origin: Option<String>,
        from: Option<String>,
        to: Option<String>,
        apply: bool,
        dry_run: bool,
    },
    Pkg {
        action: String,
        target: Option<String>,
        path: Option<String>,
    },
    Playground {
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
    Skill { page: Option<String> },
    Gate { file: String, stage: String },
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

fn parse_color(val: &str) -> Result<ColorMode, DriveError> {
    match val {
        "auto" => Ok(ColorMode::Auto),
        "always" => Ok(ColorMode::Always),
        "never" => Ok(ColorMode::Never),
        other => Err(DriveError::Usage(format!("invalid --color `{other}` (auto|always|never)"))),
    }
}

fn try_global(
    arg: &str,
    args: &[String],
    idx: &mut usize,
    g: &mut GlobalOpts,
) -> Result<bool, DriveError> {
    if arg == "-p" || arg == "--package" {
        g.package = Some(next_val(args, idx, arg)?);
    } else if let Some(v) = arg.strip_prefix("--package=") {
        g.package = Some(v.to_owned());
    } else if arg == "--workspace" {
        g.workspace = true;
    } else if arg == "--manifest-path" {
        g.manifest_path = Some(next_val(args, idx, arg)?);
    } else if let Some(v) = arg.strip_prefix("--manifest-path=") {
        g.manifest_path = Some(v.to_owned());
    } else if arg == "--json" {
        g.format = OutputFormat::Json;
    } else if arg == "--format" {
        g.format = parse_format(&next_val(args, idx, arg)?)?;
    } else if let Some(v) = arg.strip_prefix("--format=") {
        g.format = parse_format(v)?;
    } else if arg == "--color" {
        g.color = parse_color(&next_val(args, idx, arg)?)?;
    } else if let Some(v) = arg.strip_prefix("--color=") {
        g.color = parse_color(v)?;
    } else if arg == "--no-color" {
        g.color = ColorMode::Never;
    } else if arg == "--offline" {
        g.offline = true;
    } else if arg == "--locked" {
        g.locked = true;
    } else if arg == "--frozen" {
        g.frozen = true;
    } else if arg == "--all-errors" {
        g.all_errors = true;
    } else if arg == "--self-profile" {
        g.self_profile = true;
    } else if arg == "-q" || arg == "--quiet" {
        g.quiet = true;
    } else if arg == "-v" || arg == "--verbose" {
        g.verbose = true;
    } else {
        return Ok(false);
    }
    Ok(true)
}

fn verb_flag_takes_value(verb: &str, arg: &str) -> bool {
    match verb {
        "new" => arg == "--name",
        "check" | "c" => arg == "--explain",
        "build" | "b" => matches!(
            arg,
            "--emit" | "-o" | "--out-dir" | "--profile" | "--focus" | "--focus-width"
                | "--drawing-backend" | "--cad-engine"
        ),
        "link" => matches!(arg, "-o" | "--out" | "--eco"),
        "test" | "t" => matches!(arg, "--seed" | "--replay" | "--filter"),
        "prove" => arg == "--export-lean",
        "verify" => matches!(arg, "--steps" | "--clearance-mm" | "--max-bodies"),
        "gate" => arg == "--stage",
        "lint" => arg == "--ratchet",
        "import" => matches!(arg, "-o" | "--out"),
        "export" => matches!(
            arg,
            "--format" | "--to" | "-o" | "--out" | "--focus" | "--focus-width"
                | "--drawing-backend" | "--cad-engine"
        ),
        "rewrite" => matches!(
            arg,
            "--pass" | "--body" | "--code" | "--edition" | "--binding" | "--origin" | "--from" | "--to"
        ),
        "pkg" => arg == "--path",
        "playground" => matches!(arg, "--port" | "--knobs"),
        "cache" => arg == "--max-gb",
        _ => false,
    }
}

fn is_global_value_flag(arg: &str) -> bool {
    matches!(arg, "-p" | "--package" | "--manifest-path" | "--format" | "--color")
}

pub(crate) fn wants_json_error(args: &[String]) -> bool {
    let mut json = false;
    let mut verb: Option<&str> = None;
    let mut i = 0_usize;
    while let Some(arg) = args.get(i) {
        if arg == "--" {
            break;
        }
        if let Some(v) = verb {
            if verb_flag_takes_value(v, arg) {
                i = i.saturating_add(2);
                continue;
            }
            if v == "export" && arg.starts_with("--format=") {
                i = i.saturating_add(1);
                continue;
            }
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
            if arg == "--skill" {
                verb = Some("skill".to_owned());
                i = i.saturating_add(1);
                continue;
            }
            if let Some(p) = arg.strip_prefix("--skill=") {
                verb = Some("skill".to_owned());
                if !p.is_empty() {
                    rest.push(p.to_owned());
                }
                i = i.saturating_add(1);
                continue;
            }
            if try_global(arg, args, &mut i, &mut g)? {
                i = i.saturating_add(1);
                continue;
            }
            if arg.starts_with('-') {
                return Err(DriveError::Usage(format!("unknown option `{arg}`")));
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
        } else if verb.as_deref() == Some("export") && arg.starts_with("--format=") {
            rest.push(arg.clone());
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
    let command = if v == "verify" {
        verify::parse_verify(&rest)?
    } else {
        verbs::parse_verb(&v, &rest)?
    };
    Ok(ParsedCli { global: g, command })
}
