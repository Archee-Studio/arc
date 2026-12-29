use crate::ecad::error::EcadError;

fn split_numeric_and_suffix(trimmed: &str) -> Result<(&str, &str), EcadError> {
    let bytes = trimmed.as_bytes();
    let mut idx = 0usize;
    if let Some(first) = bytes.get(idx)
        && (*first == b'+' || *first == b'-')
    {
        idx = idx.saturating_add(1);
    }
    let mut seen_digit = false;
    let mut seen_dot = false;
    while let Some(b) = bytes.get(idx) {
        if b.is_ascii_digit() {
            seen_digit = true;
            idx = idx.saturating_add(1);
        } else if *b == b'.' && !seen_dot {
            seen_dot = true;
            idx = idx.saturating_add(1);
        } else {
            break;
        }
    }
    if !seen_digit {
        return Err(EcadError::InvalidEngineeringValue {
            raw: trimmed.to_owned(),
            reason: "missing numeric mantissa".to_owned(),
        });
    }
    if let Some(b) = bytes.get(idx)
        && (*b == b'e' || *b == b'E')
    {
        let mut scan = idx.saturating_add(1);
        if let Some(sign) = bytes.get(scan)
            && (*sign == b'+' || *sign == b'-')
        {
            scan = scan.saturating_add(1);
        }
        let mut exp_digits = false;
        while let Some(d) = bytes.get(scan) {
            if d.is_ascii_digit() {
                exp_digits = true;
                scan = scan.saturating_add(1);
            } else {
                break;
            }
        }
        if exp_digits {
            idx = scan;
        } else {
            return Err(EcadError::InvalidEngineeringValue {
                raw: trimmed.to_owned(),
                reason: "invalid scientific exponent".to_owned(),
            });
        }
    }
    let num_part = trimmed.get(..idx).ok_or_else(|| EcadError::InvalidEngineeringValue {
        raw: trimmed.to_owned(),
        reason: "invalid numeric boundary".to_owned(),
    })?;
    let suffix_part = trimmed.get(idx..).ok_or_else(|| EcadError::InvalidEngineeringValue {
        raw: trimmed.to_owned(),
        reason: "invalid suffix boundary".to_owned(),
    })?;
    Ok((num_part, suffix_part))
}

fn is_allowed_bare_unit(tail: &str) -> bool {
    matches!(tail, "" | "ohm" | "ohms" | "v" | "a" | "h" | "s" | "hz" | "w")
}

fn is_allowed_unit_tail(tail: &str) -> bool {
    matches!(tail, "" | "ohm" | "ohms" | "v" | "a" | "f" | "h" | "s" | "hz" | "w")
}

fn parse_spice_suffix(suffix: &str, raw: &str) -> Result<f64, EcadError> {
    let lower = suffix.to_ascii_lowercase();
    if lower.is_empty() || is_allowed_bare_unit(&lower) {
        return Ok(1.0);
    }
    if let Some(rest) = lower.strip_prefix("meg")
        && is_allowed_unit_tail(rest)
    {
        return Ok(1e6);
    }
    let mut chars = lower.chars();
    let Some(first) = chars.next() else {
        return Ok(1.0);
    };
    let rest = chars.as_str();
    let mult = match first {
        'f' => 1e-15,
        'p' => 1e-12,
        'n' => 1e-9,
        'u' => 1e-6,
        'm' => 1e-3,
        'k' => 1e3,
        'g' => 1e9,
        't' => 1e12,
        _ => {
            return Err(EcadError::InvalidEngineeringValue {
                raw: raw.to_owned(),
                reason: format!("unknown SPICE suffix '{suffix}'"),
            });
        }
    };
    if !is_allowed_unit_tail(rest) {
        return Err(EcadError::InvalidEngineeringValue {
            raw: raw.to_owned(),
            reason: format!("unknown SPICE suffix '{suffix}'"),
        });
    }
    Ok(mult)
}

pub fn parse_eng_value(raw: &str) -> Result<f64, EcadError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(EcadError::InvalidEngineeringValue {
            raw: raw.to_owned(),
            reason: "empty value".to_owned(),
        });
    }
    let (num_part, suffix_part) = split_numeric_and_suffix(trimmed)?;
    let mantissa = num_part.parse::<f64>().map_err(|err| EcadError::InvalidEngineeringValue {
        raw: raw.to_owned(),
        reason: err.to_string(),
    })?;
    if !mantissa.is_finite() {
        return Err(EcadError::NonFiniteValue {
            context: "engineering mantissa",
        });
    }
    let scale = parse_spice_suffix(suffix_part, raw)?;
    let result = mantissa * scale;
    if !result.is_finite() {
        return Err(EcadError::NonFiniteValue {
            context: "scaled engineering value",
        });
    }
    Ok(result)
}

#[must_use]
pub fn format_eng_value(value: f64) -> String {
    if !value.is_finite() {
        return format!("{value}");
    }
    if value == 0.0 {
        return "0".to_owned();
    }
    let abs = value.abs();
    let (scale, suffix) = if abs >= 1e12 {
        (1e12, "t")
    } else if abs >= 1e9 {
        (1e9, "g")
    } else if abs >= 1e6 {
        (1e6, "meg")
    } else if abs >= 1e3 {
        (1e3, "k")
    } else if abs >= 1.0 {
        (1.0, "")
    } else if abs >= 1e-3 {
        (1e-3, "m")
    } else if abs >= 1e-6 {
        (1e-6, "u")
    } else if abs >= 1e-9 {
        (1e-9, "n")
    } else if abs >= 1e-12 {
        (1e-12, "p")
    } else if abs >= 1e-15 {
        (1e-15, "f")
    } else {
        return format!("{value:.12e}");
    };
    let scaled = value / scale;
    let formatted = format!("{scaled:.12}");
    let trimmed = formatted.trim_end_matches('0').trim_end_matches('.');
    format!("{trimmed}{suffix}")
}
