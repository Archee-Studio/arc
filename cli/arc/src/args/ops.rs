use crate::args::verify::parse_nonneg_f64;
use crate::args::{Command, next_val};
use crate::error::DriveError;

pub(crate) fn parse_rewrite(args: &[String]) -> Result<Command, DriveError> {
    let mut file = None;
    let mut pass = None;
    let mut body = None;
    let mut code = None;
    let mut edition = None;
    let mut binding = None;
    let mut origin = None;
    let mut from = None;
    let mut to = None;
    let mut apply = false;
    let mut dry_run = false;
    let mut after_dd = false;
    let mut i = 0_usize;
    while let Some(arg) = args.get(i) {
        if !after_dd {
            if arg == "--" {
                after_dd = true;
                i = i.saturating_add(1);
                continue;
            } else if arg == "--pass" {
                pass = Some(next_val(args, &mut i, arg)?);
                i = i.saturating_add(1);
                continue;
            } else if let Some(v) = arg.strip_prefix("--pass=") {
                pass = Some(v.to_owned());
                i = i.saturating_add(1);
                continue;
            } else if arg == "--body" {
                body = Some(next_val(args, &mut i, arg)?);
                i = i.saturating_add(1);
                continue;
            } else if let Some(v) = arg.strip_prefix("--body=") {
                body = Some(v.to_owned());
                i = i.saturating_add(1);
                continue;
            } else if arg == "--code" {
                code = Some(next_val(args, &mut i, arg)?);
                i = i.saturating_add(1);
                continue;
            } else if let Some(v) = arg.strip_prefix("--code=") {
                code = Some(v.to_owned());
                i = i.saturating_add(1);
                continue;
            } else if arg == "--edition" {
                edition = Some(next_val(args, &mut i, arg)?);
                i = i.saturating_add(1);
                continue;
            } else if let Some(v) = arg.strip_prefix("--edition=") {
                edition = Some(v.to_owned());
                i = i.saturating_add(1);
                continue;
            } else if arg == "--binding" {
                binding = Some(next_val(args, &mut i, arg)?);
                i = i.saturating_add(1);
                continue;
            } else if let Some(v) = arg.strip_prefix("--binding=") {
                binding = Some(v.to_owned());
                i = i.saturating_add(1);
                continue;
            } else if arg == "--origin" {
                origin = Some(next_val(args, &mut i, arg)?);
                i = i.saturating_add(1);
                continue;
            } else if let Some(v) = arg.strip_prefix("--origin=") {
                origin = Some(v.to_owned());
                i = i.saturating_add(1);
                continue;
            } else if arg == "--from" {
                from = Some(next_val(args, &mut i, arg)?);
                i = i.saturating_add(1);
                continue;
            } else if let Some(v) = arg.strip_prefix("--from=") {
                from = Some(v.to_owned());
                i = i.saturating_add(1);
                continue;
            } else if arg == "--to" {
                to = Some(next_val(args, &mut i, arg)?);
                i = i.saturating_add(1);
                continue;
            } else if let Some(v) = arg.strip_prefix("--to=") {
                to = Some(v.to_owned());
                i = i.saturating_add(1);
                continue;
            } else if arg == "--apply" {
                apply = true;
                i = i.saturating_add(1);
                continue;
            } else if arg == "--dry-run" {
                dry_run = true;
                i = i.saturating_add(1);
                continue;
            } else if arg.starts_with('-') {
                return Err(DriveError::Usage(format!("unknown flag `{arg}` for `rewrite`")));
            }
        }
        if file.is_none() {
            file = Some(arg.clone());
        } else {
            return Err(DriveError::Usage(format!("unexpected positional `{arg}` for `rewrite`")));
        }
        i = i.saturating_add(1);
    }
    let Some(file) = file else {
        return Err(DriveError::Usage("`arc rewrite` requires a file path".to_owned()));
    };
    let Some(pass) = pass else {
        return Err(DriveError::Usage(
            "`arc rewrite` requires --pass pin-norm|settle-assumption|rename".to_owned(),
        ));
    };
    Ok(Command::Rewrite {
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
