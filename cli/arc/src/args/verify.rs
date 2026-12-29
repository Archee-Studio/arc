use crate::args::{Command, next_val};
use crate::error::DriveError;

pub(crate) fn parse_verify(args: &[String]) -> Result<Command, DriveError> {
    let mut path = None;
    let mut fea = false;
    let mut steps = 37_usize;
    let mut clearance_mm = 0.0_f64;
    let mut max_bodies = None;
    let mut after_dd = false;
    let mut i = 0_usize;
    while let Some(arg) = args.get(i) {
        if !after_dd && arg == "--" {
            after_dd = true;
            i = i.saturating_add(1);
            continue;
        }
        if !after_dd && arg == "--fea" {
            fea = true;
        } else if !after_dd && arg == "--steps" {
            let v = next_val(args, &mut i, arg)?;
            steps = parse_usize_flag("--steps", &v)?;
        } else if !after_dd
            && let Some(v) = arg.strip_prefix("--steps=")
        {
            steps = parse_usize_flag("--steps", v)?;
        } else if !after_dd && arg == "--clearance-mm" {
            let v = next_val(args, &mut i, arg)?;
            clearance_mm = parse_nonneg_f64("--clearance-mm", &v)?;
        } else if !after_dd
            && let Some(v) = arg.strip_prefix("--clearance-mm=")
        {
            clearance_mm = parse_nonneg_f64("--clearance-mm", v)?;
        } else if !after_dd && arg == "--max-bodies" {
            let v = next_val(args, &mut i, arg)?;
            max_bodies = Some(parse_usize_flag("--max-bodies", &v)?);
        } else if !after_dd
            && let Some(v) = arg.strip_prefix("--max-bodies=")
        {
            max_bodies = Some(parse_usize_flag("--max-bodies", v)?);
        } else if !after_dd && arg.starts_with('-') {
            return Err(DriveError::Usage(format!(
                "unknown flag `{arg}` for `verify`"
            )));
        } else if path.is_none() {
            path = Some(arg.clone());
        } else {
            return Err(DriveError::Usage(format!(
                "unexpected positional `{arg}` for `verify`"
            )));
        }
        i = i.saturating_add(1);
    }
    Ok(Command::Verify {
        path,
        fea,
        steps,
        clearance_mm,
        max_bodies,
    })
}

fn parse_usize_flag(flag: &str, raw: &str) -> Result<usize, DriveError> {
    let val = raw
        .parse::<usize>()
        .map_err(|err| DriveError::Usage(format!("invalid {flag} `{raw}`: {err}")))?;
    if val == 0 {
        return Err(DriveError::Usage(format!("{flag} must be >= 1")));
    }
    Ok(val)
}

pub(crate) fn parse_nonneg_f64(flag: &str, raw: &str) -> Result<f64, DriveError> {
    let val = raw
        .parse::<f64>()
        .map_err(|err| DriveError::Usage(format!("invalid {flag} `{raw}`: {err}")))?;
    if !val.is_finite() || val < 0.0 {
        return Err(DriveError::Usage(format!("{flag} must be finite and >= 0")));
    }
    Ok(val)
}
