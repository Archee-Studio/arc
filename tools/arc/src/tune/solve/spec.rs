use crate::tune::params::{RawTerm, parse_term};

pub(super) const MAX_SOLVE: usize = 256;
const AUTO_SAMPLES: usize = 17;

pub(super) enum SolveSpec {
    Range {
        param: String,
        start: RawTerm,
        end: RawTerm,
        step: Option<RawTerm>,
    },
    List {
        param: String,
        items: Vec<String>,
    },
}

impl SolveSpec {
    pub(super) fn param(&self) -> &str {
        match self {
            Self::Range { param, .. } | Self::List { param, .. } => param.as_str(),
        }
    }
}

pub(super) fn parse_spec(spec: &str) -> Result<SolveSpec, String> {
    let usage = "use one parameter per call: `--solve \"param=lo..hi[:step]\"` or `--solve \"param=v1,v2,...\"`\n";
    let (param, rhs) = spec
        .split_once('=')
        .ok_or_else(|| format!("invalid solve `{spec}`: {usage}"))?;
    let param = param.trim();
    let rhs = rhs.trim();
    if param.is_empty() || rhs.is_empty() {
        return Err(format!("invalid solve `{spec}`: {usage}"));
    }
    if rhs.contains("..") {
        if rhs.contains(',') || has_unquoted_eq(rhs) {
            return Err(format!(
                "invalid solve `{spec}`: pass one parameter range per call; {usage}"
            ));
        }
        let (bounds, step_opt) = match rhs.split_once(':') {
            Some((bounds, step_text)) => (bounds, Some(parse_term(step_text)?)),
            None => (rhs, None),
        };
        let (start_text, end_text) = bounds
            .split_once("..")
            .ok_or_else(|| format!("invalid solve `{spec}`: missing `..`; {usage}"))?;
        return Ok(SolveSpec::Range {
            param: param.to_owned(),
            start: parse_term(start_text)?,
            end: parse_term(end_text)?,
            step: step_opt,
        });
    }
    if has_unquoted_eq(rhs) {
        return Err(format!(
            "invalid solve `{spec}`: pass one parameter per call; {usage}"
        ));
    }
    let items: Vec<String> = rhs
        .split(',')
        .map(|item| unquote(item.trim()).to_owned())
        .collect();
    if items.is_empty() || items.iter().any(String::is_empty) {
        return Err(format!(
            "invalid solve `{spec}`: empty candidate in list; {usage}"
        ));
    }
    if items.len() > MAX_SOLVE {
        return Err(format!(
            "solve exceeds {MAX_SOLVE} candidates; narrow the list\n"
        ));
    }
    Ok(SolveSpec::List {
        param: param.to_owned(),
        items,
    })
}

fn has_unquoted_eq(text: &str) -> bool {
    let mut quote: Option<char> = None;
    for ch in text.chars() {
        match quote {
            Some(q) if ch == q => quote = None,
            Some(_) => {}
            None if ch == '"' || ch == '\'' => quote = Some(ch),
            None if ch == '=' => return true,
            None => {}
        }
    }
    false
}

fn unquote(text: &str) -> &str {
    if text.len() >= 2
        && ((text.starts_with('"') && text.ends_with('"'))
            || (text.starts_with('\'') && text.ends_with('\'')))
    {
        text.get(1..text.len() - 1).unwrap_or(text)
    } else {
        text
    }
}

pub(super) fn sample_range(start: f64, end: f64, step: Option<f64>) -> Result<Vec<f64>, String> {
    if !start.is_finite() || !end.is_finite() {
        return Err("solve bounds must be finite numbers\n".to_owned());
    }
    if end < start {
        return Err("solve end must be greater than or equal to start\n".to_owned());
    }
    let Some(step) = step else {
        if (end - start).abs() <= f64::EPSILON {
            return Ok(vec![start]);
        }
        let span = end - start;
        let last = AUTO_SAMPLES - 1;
        let mut out = Vec::with_capacity(AUTO_SAMPLES);
        for index in 0..=last {
            let ratio = f64::from(u32::try_from(index).unwrap_or(0))
                / f64::from(u32::try_from(last).unwrap_or(1));
            let val = if index == last {
                end
            } else {
                ratio.mul_add(span, start)
            };
            out.push(val);
        }
        return Ok(out);
    };
    if !step.is_finite() || step <= 0.0 {
        return Err("solve step must be a positive finite number\n".to_owned());
    }
    let raw = ((end - start) / step + 1e-9).floor();
    let max_steps = MAX_SOLVE.saturating_sub(1);
    if !raw.is_finite() || raw < 0.0 || raw > f64::from(u32::try_from(max_steps).unwrap_or(0)) {
        return Err(format!(
            "solve exceeds {MAX_SOLVE} candidates; use a larger step\n"
        ));
    }
    let mut count = 0_u32;
    while f64::from(count) < raw {
        count += 1;
    }
    let mut out = Vec::with_capacity(usize::try_from(count).unwrap_or(0).saturating_add(1));
    for index in 0..=count {
        out.push(f64::from(index).mul_add(step, start).min(end));
    }
    Ok(out)
}
