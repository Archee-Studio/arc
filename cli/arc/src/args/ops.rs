use crate::args::{Command, next_val, parse_usize_opt, push_csv};
use crate::cmd::playground::DEFAULT_PLAYGROUND_PORT;
use crate::error::DriveError;

#[derive(Clone, Debug, Default)]
pub struct FixArgs {
    pub body: Option<String>,
    pub code: Option<String>,
    pub edition: Option<String>,
    pub dry_run: bool,
}

#[derive(Clone, Debug, Default)]
pub struct FindArgs {
    pub paths: Vec<String>,
    pub kind: Option<String>,
    pub layer: Option<String>,
    pub r#where: Option<String>,
    pub filter: Option<String>,
    pub fields: Option<String>,
    pub limit: Option<usize>,
    pub offset: usize,
    pub count_only: bool,
}

#[derive(Clone, Debug, Default)]
pub struct EditArgs {
    pub target: String,
    pub out: Option<String>,
    pub revision: Option<String>,
    pub dry_run: bool,
    pub apply: bool,
    pub exprs: Vec<String>,
    pub script: Option<String>,
    pub filter: Option<String>,
    pub kind: Option<String>,
    pub r#where: Option<String>,
    pub with: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct RunArgs {
    pub file: Option<String>,
    pub port: u16,
    pub knobs: Option<String>,
    pub with: Vec<String>,
    pub script: Option<String>,
    pub expr: Option<String>,
    pub out: Option<String>,
    pub filter: Option<String>,
    pub dry_run: bool,
    pub apply: bool,
}

impl Default for RunArgs {
    fn default() -> Self {
        Self {
            file: None,
            port: DEFAULT_PLAYGROUND_PORT,
            knobs: None,
            with: Vec::new(),
            script: None,
            expr: None,
            out: None,
            filter: None,
            dry_run: false,
            apply: false,
        }
    }
}

fn split_flag(arg: &str) -> (&str, Option<String>) {
    match arg.split_once('=') {
        Some((f, v)) if f.starts_with("--") => (f, Some(v.to_owned())),
        _ => (arg, None),
    }
}

pub(crate) fn parse_check(args: &[String]) -> Result<Command, DriveError> {
    let mut paths = Vec::new();
    let mut strict_release = false;
    let mut package_check = false;
    let mut fea = false;
    let mut with = Vec::new();
    let mut explain = None;
    let mut ratchet = None;
    let mut fix = false;
    let mut opts = FixArgs::default();
    let mut limit = None;
    let mut offset = 0_usize;
    let mut count_only = false;
    let mut after_dd = false;
    let mut i = 0_usize;
    while let Some(arg) = args.get(i) {
        let (flag, inline) = split_flag(arg);
        if after_dd {
            paths.push(arg.clone());
        } else if arg == "--" {
            after_dd = true;
        } else if arg == "--strict-release" {
            strict_release = true;
        } else if arg == "--package-check" {
            package_check = true;
        } else if arg == "--fea" {
            fea = true;
        } else if arg == "--fix" {
            fix = true;
        } else if arg == "--dry-run" {
            opts.dry_run = true;
        } else if arg == "--count-only" {
            count_only = true;
        } else if flag == "--with" {
            let val = match inline {
                Some(v) => v,
                None => next_val(args, &mut i, flag)?,
            };
            push_csv(&mut with, &val);
        } else if flag == "--limit" {
            let val = match inline {
                Some(v) => v,
                None => next_val(args, &mut i, flag)?,
            };
            limit = Some(parse_usize_opt("--limit", &val)?);
        } else if flag == "--offset" {
            let val = match inline {
                Some(v) => v,
                None => next_val(args, &mut i, flag)?,
            };
            offset = parse_usize_opt("--offset", &val)?;
        } else if let Some(slot) = match flag {
            "--explain" => Some(&mut explain),
            "--ratchet" => Some(&mut ratchet),
            "--body" => Some(&mut opts.body),
            "--code" => Some(&mut opts.code),
            "--edition" => Some(&mut opts.edition),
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
    for spec in &with {
        match spec.as_str() {
            "fea" => fea = true,
            "package" => package_check = true,
            "sheet" | "rules" | "watertight" => {}
            other => {
                return Err(DriveError::Usage(format!(
                    "unknown --with `{other}` for `check` (fea|sheet|rules|watertight|package)"
                )));
            }
        }
    }
    let has_fix_opts = [&opts.body, &opts.code, &opts.edition]
        .iter()
        .any(|v| v.is_some());
    if !fix && (opts.dry_run || has_fix_opts) {
        return Err(DriveError::Usage("rewrite options need `arc check --fix`".to_owned()));
    }
    Ok(Command::Check {
        paths,
        strict_release,
        package_check,
        fea,
        with,
        explain,
        ratchet,
        fix: fix.then_some(opts),
        limit,
        offset,
        count_only,
    })
}

pub(crate) fn parse_find(args: &[String]) -> Result<Command, DriveError> {
    let mut f = FindArgs::default();
    let mut after_dd = false;
    let mut i = 0_usize;
    while let Some(arg) = args.get(i) {
        let (flag, inline) = split_flag(arg);
        let value = |idx: &mut usize| match &inline {
            Some(v) => Ok(v.clone()),
            None => next_val(args, idx, flag),
        };
        if after_dd {
            f.paths.push(arg.clone());
        } else if arg == "--" {
            after_dd = true;
        } else if arg == "--count-only" {
            f.count_only = true;
        } else if flag == "--limit" {
            f.limit = Some(parse_usize_opt("--limit", &value(&mut i)?)?);
        } else if flag == "--offset" {
            f.offset = parse_usize_opt("--offset", &value(&mut i)?)?;
        } else if let Some(slot) = match flag {
            "--kind" => Some(&mut f.kind),
            "--layer" => Some(&mut f.layer),
            "--where" => Some(&mut f.r#where),
            "--filter" => Some(&mut f.filter),
            "--fields" => Some(&mut f.fields),
            _ => None,
        } {
            *slot = Some(value(&mut i)?);
        } else if arg.starts_with('-') {
            return Err(DriveError::Usage(format!("unknown flag `{arg}` for `find`")));
        } else {
            f.paths.push(arg.clone());
        }
        i = i.saturating_add(1);
    }
    Ok(Command::Find(f))
}

pub(crate) fn parse_edit(args: &[String]) -> Result<Command, DriveError> {
    let mut target: Option<String> = None;
    let mut e = EditArgs::default();
    let mut after_dd = false;
    let mut i = 0_usize;
    while let Some(arg) = args.get(i) {
        let (flag, inline) = split_flag(arg);
        let value = |idx: &mut usize| match &inline {
            Some(v) => Ok(v.clone()),
            None => next_val(args, idx, flag),
        };
        if after_dd {
            if target.is_none() {
                target = Some(arg.clone());
            } else {
                return Err(DriveError::Usage(format!(
                    "unexpected positional `{arg}` for `edit`"
                )));
            }
        } else if arg == "--" {
            after_dd = true;
        } else if arg == "--dry-run" {
            e.dry_run = true;
        } else if arg == "--apply" {
            e.apply = true;
        } else if flag == "-e" {
            e.exprs.push(value(&mut i)?);
        } else if flag == "--with" {
            push_csv(&mut e.with, &value(&mut i)?);
        } else if let Some(slot) = match flag {
            "-o" | "--out" => Some(&mut e.out),
            "--revision" => Some(&mut e.revision),
            "--script" => Some(&mut e.script),
            "--filter" => Some(&mut e.filter),
            "--kind" => Some(&mut e.kind),
            "--where" => Some(&mut e.r#where),
            _ => None,
        } {
            *slot = Some(value(&mut i)?);
        } else if arg.starts_with('-') {
            return Err(DriveError::Usage(format!("unknown flag `{arg}` for `edit`")));
        } else if target.is_none() {
            target = Some(arg.clone());
        } else {
            return Err(DriveError::Usage(format!(
                "unexpected positional `{arg}` for `edit`"
            )));
        }
        i = i.saturating_add(1);
    }
    if e.dry_run && e.apply {
        return Err(DriveError::Usage(
            "`--dry-run` and `--apply` cannot be used together".to_owned(),
        ));
    }
    if !e.apply {
        e.dry_run = true;
    }
    let Some(file) = target else {
        return Err(DriveError::Usage("`arc edit` requires a target file".to_owned()));
    };
    e.target = file;
    Ok(Command::Edit(e))
}

pub(crate) fn parse_run(args: &[String]) -> Result<Command, DriveError> {
    let mut r = RunArgs::default();
    let mut after_dd = false;
    let mut i = 0_usize;
    while let Some(arg) = args.get(i) {
        let (flag, inline) = split_flag(arg);
        let value = |idx: &mut usize| match &inline {
            Some(v) => Ok(v.clone()),
            None => next_val(args, idx, flag),
        };
        if after_dd {
            if r.file.is_none() {
                r.file = Some(arg.clone());
            } else {
                return Err(DriveError::Usage(format!(
                    "unexpected positional `{arg}` for `run`"
                )));
            }
        } else if arg == "--" {
            after_dd = true;
        } else if arg == "--dry-run" {
            r.dry_run = true;
        } else if arg == "--apply" {
            r.apply = true;
        } else if flag == "--port" {
            let v = value(&mut i)?;
            let port = v
                .parse::<u16>()
                .map_err(|err| DriveError::Usage(format!("invalid --port `{v}`: {err}")))?;
            if port == 0 {
                return Err(DriveError::Usage("--port must be in 1..=65535".to_owned()));
            }
            r.port = port;
        } else if flag == "--with" {
            push_csv(&mut r.with, &value(&mut i)?);
        } else if let Some(slot) = match flag {
            "--knobs" => Some(&mut r.knobs),
            "--script" => Some(&mut r.script),
            "-e" => Some(&mut r.expr),
            "-o" | "--out" => Some(&mut r.out),
            "--filter" => Some(&mut r.filter),
            _ => None,
        } {
            *slot = Some(value(&mut i)?);
        } else if arg.starts_with('-') {
            return Err(DriveError::Usage(format!("unknown flag `{arg}` for `run`")));
        } else if r.file.is_none() {
            r.file = Some(arg.clone());
        } else {
            return Err(DriveError::Usage(format!(
                "unexpected positional `{arg}` for `run`"
            )));
        }
        i = i.saturating_add(1);
    }
    for spec in &r.with {
        if !matches!(spec.as_str(), "prove" | "fea" | "viewer" | "lsp" | "mcp") {
            return Err(DriveError::Usage(format!(
                "unknown --with `{spec}` for `run` (prove|fea|viewer|lsp|mcp)"
            )));
        }
    }
    Ok(Command::Run(r))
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
        let extra = if path.is_some() { pos.first() } else { pos.get(1) };
        if let Some(arg) = extra {
            return Err(DriveError::Usage(format!(
                "unexpected positional `{arg}` for `pkg {action}`"
            )));
        }
        (None, path.or_else(|| pos.first().cloned()))
    } else if action == "why" {
        let extra = if path.is_some() { pos.get(1) } else { pos.get(2) };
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
