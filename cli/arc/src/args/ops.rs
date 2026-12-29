use crate::args::verify::parse_nonneg_f64;
use crate::args::{Command, next_val};
use crate::error::DriveError;

#[derive(Clone, Debug, Default)]
pub struct FixArgs {
    pub body: Option<String>,
    pub code: Option<String>,
    pub edition: Option<String>,
    pub binding: Option<String>,
    pub origin: Option<String>,
    pub dry_run: bool,
}

pub(crate) fn parse_check(args: &[String]) -> Result<Command, DriveError> {
    let mut paths = Vec::new();
    let mut strict_release = false;
    let mut package_check = false;
    let mut explain = None;
    let mut ratchet = None;
    let mut fix = false;
    let mut opts = FixArgs::default();
    let mut after_dd = false;
    let mut i = 0_usize;
    while let Some(arg) = args.get(i) {
        let (flag, inline) = match arg.split_once('=') {
            Some((f, v)) if f.starts_with("--") => (f, Some(v.to_owned())),
            _ => (arg.as_str(), None),
        };
        if after_dd {
            paths.push(arg.clone());
        } else if arg == "--" {
            after_dd = true;
        } else if arg == "--strict-release" {
            strict_release = true;
        } else if arg == "--package-check" {
            package_check = true;
        } else if arg == "--fix" {
            fix = true;
        } else if arg == "--dry-run" {
            opts.dry_run = true;
        } else if let Some(slot) = match flag {
            "--explain" => Some(&mut explain),
            "--ratchet" => Some(&mut ratchet),
            "--body" => Some(&mut opts.body),
            "--code" => Some(&mut opts.code),
            "--edition" => Some(&mut opts.edition),
            "--binding" => Some(&mut opts.binding),
            "--origin" => Some(&mut opts.origin),
            _ => None,
        } {
            *slot = Some(match inline {
                Some(v) => v,
                None => next_val(args, &mut i, flag)?,
            });
        } else if arg.starts_with('-') {
            return Err(DriveError::Usage(format!("unknown flag `{arg}` for `check`")));
        } else {
            paths.push(arg.clone());
        }
        i = i.saturating_add(1);
    }
    let has_fix_opts = [&opts.body, &opts.code, &opts.edition, &opts.binding, &opts.origin]
        .iter()
        .any(|v| v.is_some());
    if !fix && (opts.dry_run || has_fix_opts) {
        return Err(DriveError::Usage("rewrite options need `arc check --fix`".to_owned()));
    }
    Ok(Command::Check {
        paths,
        strict_release,
        package_check,
        explain,
        ratchet,
        fix: fix.then_some(opts),
    })
}

pub(crate) fn parse_pkg(args: &[String]) -> Result<Command, DriveError> {
    let mut action = None;
    let mut pos = Vec::new();
    let mut path = None;
    let mut after_dd = false;
    let mut i = 0_usize;
    while let Some(arg) = args.get(i) {
        if after_dd {
            if action.is_none() {
                action = Some(arg.clone());
            } else {
                pos.push(arg.clone());
            }
        } else if arg == "--" {
            after_dd = true;
        } else if arg == "--path" {
            path = Some(next_val(args, &mut i, arg)?);
        } else if let Some(v) = arg.strip_prefix("--path=") {
            path = Some(v.to_owned());
        } else if arg.starts_with('-') {
            return Err(DriveError::Usage(format!("unknown flag `{arg}` for `pkg`")));
        } else if action.is_none() {
            action = Some(arg.clone());
        } else {
            pos.push(arg.clone());
        }
        i = i.saturating_add(1);
    }
    let Some(action) = action else {
        return Err(DriveError::Usage("`arc pkg` requires subcommand lock|why|info".to_owned()));
    };
    let (target, path) = if matches!(action.as_str(), "info" | "lock") {
        let extra = if path.is_some() {
            pos.first()
        } else {
            pos.get(1)
        };
        if let Some(arg) = extra {
            return Err(DriveError::Usage(format!(
                "unexpected positional `{arg}` for `pkg {action}`"
            )));
        }
        (None, path.or_else(|| pos.first().cloned()))
    } else if action == "why" {
        let extra = if path.is_some() {
            pos.get(1)
        } else {
            pos.get(2)
        };
        if let Some(arg) = extra {
            return Err(DriveError::Usage(format!(
                "unexpected positional `{arg}` for `pkg why`"
            )));
        }
        (pos.first().cloned(), path.or_else(|| pos.get(1).cloned()))
    } else {
        (pos.first().cloned(), path.or_else(|| pos.get(1).cloned()))
    };
    Ok(Command::Pkg { action, target, path })
}

pub(crate) fn parse_cache(args: &[String]) -> Result<Command, DriveError> {
    let mut action = None;
    let mut max_gb = None;
    let mut dry_run = false;
    let mut after_dd = false;
    let mut i = 0_usize;
    while let Some(arg) = args.get(i) {
        if after_dd {
            if action.is_none() {
                action = Some(arg.clone());
            } else {
                return Err(DriveError::Usage(format!("unexpected positional `{arg}` for `cache`")));
            }
        } else if arg == "--" {
            after_dd = true;
        } else if arg == "--max-gb" {
            let v = next_val(args, &mut i, arg)?;
            max_gb = Some(parse_nonneg_f64("--max-gb", &v)?);
        } else if let Some(v) = arg.strip_prefix("--max-gb=") {
            max_gb = Some(parse_nonneg_f64("--max-gb", v)?);
        } else if arg == "--dry-run" {
            dry_run = true;
        } else if arg.starts_with('-') {
            return Err(DriveError::Usage(format!("unknown flag `{arg}` for `cache`")));
        } else if action.is_none() {
            action = Some(arg.clone());
        } else {
            return Err(DriveError::Usage(format!("unexpected positional `{arg}` for `cache`")));
        }
        i = i.saturating_add(1);
    }
    let Some(action) = action else {
        return Err(DriveError::Usage("`arc cache` requires subcommand stat|prune".to_owned()));
    };
    Ok(Command::Cache { action, max_gb, dry_run })
}
