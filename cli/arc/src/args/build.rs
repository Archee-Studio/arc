use crate::args::{Command, next_val};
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
    pub eco: Option<String>,
    pub release: bool,
}

pub(crate) fn parse_build(args: &[String]) -> Result<Command, DriveError> {
    let mut emit = Vec::new();
    let mut out_dir = None;
    let mut profile = "dev".to_owned();
    let mut focus = None;
    let mut focus_width = DEFAULT_FOCUS_WIDTH_PX;
    let mut drawing_backend = None;
    let mut into = None;
    let mut eco = None;
    let mut release = false;
    let mut units = Vec::new();
    let mut after_dd = false;
    let mut i = 0_usize;
    while let Some(arg) = args.get(i) {
        if !after_dd && arg == "--" {
            after_dd = true;
        } else if !after_dd && arg == "--emit" {
            let list = next_val(args, &mut i, arg)?;
            emit.extend(list.split(',').filter(|s| !s.is_empty()).map(str::to_owned));
        } else if !after_dd
            && let Some(v) = arg.strip_prefix("--emit=")
        {
            emit.extend(v.split(',').filter(|s| !s.is_empty()).map(str::to_owned));
        } else if !after_dd && (arg == "-o" || arg == "--out-dir") {
            out_dir = Some(next_val(args, &mut i, arg)?);
        } else if !after_dd
            && let Some(v) = arg.strip_prefix("--out-dir=")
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
        } else if !after_dd && (arg == "--drawing-backend" || arg == "--cad-engine") {
            drawing_backend = Some(next_val(args, &mut i, arg)?);
        } else if !after_dd
            && let Some(v) = arg
                .strip_prefix("--drawing-backend=")
                .or_else(|| arg.strip_prefix("--cad-engine="))
        {
            drawing_backend = Some(v.to_owned());
        } else if !after_dd && arg == "--into" {
            into = Some(next_val(args, &mut i, arg)?);
        } else if !after_dd
            && let Some(v) = arg.strip_prefix("--into=")
        {
            into = Some(v.to_owned());
        } else if !after_dd && arg == "--eco" {
            eco = Some(next_val(args, &mut i, arg)?);
        } else if !after_dd
            && let Some(v) = arg.strip_prefix("--eco=")
        {
            eco = Some(v.to_owned());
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
        return Err(DriveError::Usage(format!("invalid --profile `{profile}` (dev|release)")));
    }
    let air = emit.iter().any(|t| t == "air");
    if air {
        if emit.len() > 1 || into.is_some() {
            return Err(DriveError::Usage("`--emit air` is built on its own".to_owned()));
        }
        if units.is_empty() {
            return Err(DriveError::Usage("`--emit air` requires at least one unit path".to_owned()));
        }
    } else if eco.is_some() {
        return Err(DriveError::Usage("`--eco` needs `--emit air`".to_owned()));
    } else if let Some(extra) = units.get(1) {
        return Err(DriveError::Usage(format!("unexpected positional `{extra}` for `build`")));
    }
    if into.is_some() && emit.len() > 1 {
        return Err(DriveError::Usage("`--into` takes one format".to_owned()));
    }
    if emit.is_empty() && into.is_none() {
        emit.push("ir".to_owned());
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
        eco,
        release,
    }))
}
