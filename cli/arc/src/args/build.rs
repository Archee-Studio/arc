use crate::args::{Command, next_val, push_csv};
use crate::error::DriveError;
use crate::scene::focus_2d::{DEFAULT_FOCUS_WIDTH_PX, parse_focus_width};

#[derive(Clone, Debug)]
pub struct BuildArgs {
    pub units: Vec<String>,
    pub emit: Vec<String>,
    pub out_dir: Option<String>,
    pub profile: String,
    pub focus: Option<String>,
    pub focus_width: u32,
    pub drawing_backend: Option<String>,
    pub into: Option<String>,
    pub release: bool,
    pub with: Vec<String>,
    pub dry_run: bool,
    pub report: bool,
}

pub(crate) fn parse_build(args: &[String]) -> Result<Command, DriveError> {
    let mut emit = Vec::new();
    let mut out_dir = None;
    let mut profile = "dev".to_owned();
    let mut focus = None;
    let mut focus_width = DEFAULT_FOCUS_WIDTH_PX;
    let mut drawing_backend = None;
    let mut into = None;
    let mut release = false;
    let mut with = Vec::new();
    let mut dry_run = false;
    let mut report = false;
    let mut units = Vec::new();
    let mut after_dd = false;
    let mut i = 0_usize;
    while let Some(arg) = args.get(i) {
        if !after_dd && arg == "--" {
            after_dd = true;
        } else if !after_dd && (arg == "--emit" || arg == "--to") {
            let list = next_val(args, &mut i, arg)?;
            push_csv(&mut emit, &list);
        } else if !after_dd
            && let Some(v) = arg.strip_prefix("--emit=").or_else(|| arg.strip_prefix("--to="))
        {
            push_csv(&mut emit, v);
        } else if !after_dd && (arg == "-o" || arg == "--out" || arg == "--out-dir") {
            out_dir = Some(next_val(args, &mut i, arg)?);
        } else if !after_dd
            && let Some(v) = arg
                .strip_prefix("--out=")
                .or_else(|| arg.strip_prefix("--out-dir="))
        {
            out_dir = Some(v.to_owned());
        } else if !after_dd && arg == "--profile" {
            profile = next_val(args, &mut i, arg)?;
        } else if !after_dd
            && let Some(v) = arg.strip_prefix("--profile=")
        {
            profile = v.to_owned();
        } else if !after_dd && arg == "--focus" {
            focus = Some(next_val(args, &mut i, arg)?);
        } else if !after_dd
            && let Some(v) = arg.strip_prefix("--focus=")
        {
            focus = Some(v.to_owned());
        } else if !after_dd && arg == "--focus-width" {
            focus_width = parse_focus_width(&next_val(args, &mut i, arg)?)?;
        } else if !after_dd
            && let Some(v) = arg.strip_prefix("--focus-width=")
        {
            focus_width = parse_focus_width(v)?;
        } else if !after_dd && arg == "--drawing-backend" {
            drawing_backend = Some(next_val(args, &mut i, arg)?);
        } else if !after_dd
            && let Some(v) = arg.strip_prefix("--drawing-backend=")
        {
            drawing_backend = Some(v.to_owned());
        } else if !after_dd && arg == "--into" {
            into = Some(next_val(args, &mut i, arg)?);
        } else if !after_dd
            && let Some(v) = arg.strip_prefix("--into=")
        {
            into = Some(v.to_owned());
        } else if !after_dd && arg == "--with" {
            push_csv(&mut with, &next_val(args, &mut i, arg)?);
        } else if !after_dd
            && let Some(v) = arg.strip_prefix("--with=")
        {
            push_csv(&mut with, v);
        } else if !after_dd && arg == "--dry-run" {
            dry_run = true;
        } else if !after_dd && arg == "--report" {
            report = true;
        } else if !after_dd && arg == "--release" {
            release = true;
            profile = "release".to_owned();
        } else if !after_dd && arg.starts_with('-') {
            return Err(DriveError::Usage(format!("unknown flag `{arg}` for `build`")));
        } else {
            units.push(arg.clone());
        }
        i = i.saturating_add(1);
    }
    if profile != "dev" && profile != "release" {
        return Err(DriveError::Usage(format!(
            "invalid --profile `{profile}` (dev|release)"
        )));
    }
    let air = emit.iter().any(|t| t == "air");
    let to_arcl = emit.iter().any(|t| t.eq_ignore_ascii_case("arcl"));
    if air {
        if emit.len() > 1 || into.is_some() {
            return Err(DriveError::Usage("`--to air` is built on its own".to_owned()));
        }
        if units.is_empty() {
            return Err(DriveError::Usage(
                "`--to air` requires at least one unit path".to_owned(),
            ));
        }
    } else if to_arcl {
        if emit.len() > 1 || into.is_some() {
            return Err(DriveError::Usage("`--to arcl` is built on its own".to_owned()));
        }
        if units.is_empty() {
            return Err(DriveError::Usage(
                "`--to arcl` requires an input file".to_owned(),
            ));
        }
    } else if let Some(extra) = units.get(1) {
        return Err(DriveError::Usage(format!(
            "unexpected positional `{extra}` for `build`"
        )));
    }
    if into.is_some() && emit.len() > 1 {
        return Err(DriveError::Usage("`--into` takes one format".to_owned()));
    }
    Ok(Command::Build(BuildArgs {
        units,
        emit,
        out_dir,
        profile,
        focus,
        focus_width,
        drawing_backend,
        into,
        release,
        with,
        dry_run,
        report,
    }))
}
