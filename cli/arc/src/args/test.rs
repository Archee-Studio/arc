use crate::args::{Command, next_val};
use crate::error::DriveError;

#[derive(Clone, Debug)]
pub struct TestArgs {
    pub paths: Vec<String>,
    pub filter: Option<String>,
    pub seed: u64,
    pub replay: Option<String>,
    pub fail_fast: bool,
    pub export_lean: Option<String>,
    pub strict_assumptions: bool,
    pub fea: bool,
    pub steps: Option<usize>,
    pub clearance_mm: Option<f64>,
    pub max_bodies: Option<usize>,
}

pub(crate) fn parse_test(args: &[String]) -> Result<Command, DriveError> {
    let mut t = TestArgs {
        paths: Vec::new(),
        filter: None,
        seed: 0,
        replay: None,
        fail_fast: false,
        export_lean: None,
        strict_assumptions: false,
        fea: false,
        steps: None,
        clearance_mm: None,
        max_bodies: None,
    };
    let mut after_dd = false;
    let mut i = 0_usize;
    while let Some(arg) = args.get(i) {
        let (flag, inline) = match arg.split_once('=') {
            Some((f, v)) if f.starts_with("--") => (f, Some(v.to_owned())),
            _ => (arg.as_str(), None),
        };
        let value = |i: &mut usize| match &inline {
            Some(v) => Ok(v.clone()),
            None => next_val(args, i, flag),
        };
        if after_dd {
            t.paths.push(arg.clone());
        } else if arg == "--" {
            after_dd = true;
        } else if flag == "--seed" {
            let v = value(&mut i)?;
            t.seed = v
                .parse::<u64>()
                .map_err(|err| DriveError::Usage(format!("invalid --seed `{v}`: {err}")))?;
        } else if flag == "--replay" {
            t.replay = Some(value(&mut i)?);
        } else if flag == "--filter" {
            t.filter = Some(value(&mut i)?);
        } else if flag == "--export-lean" {
            t.export_lean = Some(value(&mut i)?);
        } else if flag == "--steps" {
            t.steps = Some(parse_usize_flag("--steps", &value(&mut i)?)?);
        } else if flag == "--clearance-mm" {
            t.clearance_mm = Some(parse_nonneg_f64("--clearance-mm", &value(&mut i)?)?);
        } else if flag == "--max-bodies" {
            t.max_bodies = Some(parse_usize_flag("--max-bodies", &value(&mut i)?)?);
        } else if arg == "--strict-assumptions" {
            t.strict_assumptions = true;
        } else if arg == "--fea" {
            t.fea = true;
        } else if arg == "-x" {
            t.fail_fast = true;
        } else if arg.starts_with('-') {
            return Err(DriveError::Usage(format!("unknown flag `{arg}` for `test`")));
        } else {
            t.paths.push(arg.clone());
        }
        i = i.saturating_add(1);
    }
    Ok(Command::Test(t))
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
