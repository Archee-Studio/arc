use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use arc_playground::{PlaygroundOptions, serve_blocking};

use crate::args::{Command, next_val};
use crate::error::DriveError;
use crate::render::CliOutput;

pub const DEFAULT_PLAYGROUND_PORT: u16 = 4173;
const LOOPBACK_HOST: &str = "127.0.0.1";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlaygroundLayout {
    pub root_dir: PathBuf,
    pub target_file: Option<PathBuf>,
    pub knobs_dir: Option<PathBuf>,
}

pub(crate) fn parse_playground(args: &[String]) -> Result<Command, DriveError> {
    let mut file = None;
    let mut port = DEFAULT_PLAYGROUND_PORT;
    let mut knobs = None;
    let mut after_dd = false;
    let mut i = 0_usize;
    while let Some(arg) = args.get(i) {
        if !after_dd && arg == "--" {
            after_dd = true;
        } else if !after_dd && arg == "--port" {
            let v = next_val(args, &mut i, arg)?;
            port = parse_port(&v)?;
        } else if !after_dd
            && let Some(v) = arg.strip_prefix("--port=")
        {
            port = parse_port(v)?;
        } else if !after_dd && arg == "--knobs" {
            knobs = Some(next_val(args, &mut i, arg)?);
        } else if !after_dd
            && let Some(v) = arg.strip_prefix("--knobs=")
        {
            knobs = Some(v.to_owned());
        } else if !after_dd && arg.starts_with('-') {
            return Err(DriveError::Usage(format!(
                "unknown flag `{arg}` for `playground`"
            )));
        } else if file.is_none() {
            file = Some(arg.clone());
        } else {
            return Err(DriveError::Usage(format!(
                "unexpected positional `{arg}` for `playground`"
            )));
        }
        i = i.saturating_add(1);
    }
    Ok(Command::Playground { file, port, knobs })
}

fn parse_port(raw: &str) -> Result<u16, DriveError> {
    let port = raw
        .parse::<u16>()
        .map_err(|err| DriveError::Usage(format!("invalid --port `{raw}`: {err}")))?;
    if port == 0 {
        return Err(DriveError::Usage("--port must be in 1..=65535".to_owned()));
    }
    Ok(port)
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
