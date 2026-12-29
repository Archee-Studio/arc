use crate::syntax::{Origin, OriginKind, OriginTarget, UnitExp, UnitExpr, UnitOp};
use arc_kernel::units::{Quantity, parse_unit};

use crate::eval::error::EvalError;

pub(crate) fn parse_i64_literal(raw: &str) -> Result<i64, EvalError> {
    let cleaned = raw.replace('_', "");
    let (neg, digits) = match cleaned.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, cleaned.as_str()),
    };
    if let Some(hex) = digits
        .strip_prefix("0x")
        .or_else(|| digits.strip_prefix("0X"))
    {
        if hex.is_empty() || hex.starts_with(['+', '-']) {
            return Err(EvalError::InvalidLiteral {
                raw: raw.to_owned(),
            });
        }
        let mag = i128::from_str_radix(hex, 16).map_err(|parse_err| {
            let _ = parse_err;
            EvalError::InvalidLiteral {
                raw: raw.to_owned(),
            }
        })?;
        let signed = if neg { -mag } else { mag };
        return i64::try_from(signed).map_err(|conv_err| {
            let _ = conv_err;
            EvalError::InvalidLiteral {
                raw: raw.to_owned(),
            }
        });
    }
    cleaned.parse::<i64>().map_err(|parse_err| {
        let _ = parse_err;
        EvalError::InvalidLiteral {
            raw: raw.to_owned(),
        }
    })
}

pub(crate) fn parse_f64_literal(raw: &str) -> Result<f64, EvalError> {
    let cleaned = raw.replace('_', "");
    let val = cleaned.parse::<f64>().map_err(|parse_err| {
        let _ = parse_err;
        EvalError::InvalidLiteral {
            raw: raw.to_owned(),
        }
    })?;
    if !val.is_finite() {
        return Err(EvalError::InvalidLiteral {
            raw: raw.to_owned(),
        });
    }
    Ok(val)
}

pub(crate) fn i64_to_f64(value: i64) -> Result<f64, EvalError> {
    if let Ok(small) = i32::try_from(value) {
        return Ok(f64::from(small));
    }
    value.to_string().parse::<f64>().map_err(|parse_err| {
        let _ = parse_err;
        EvalError::InvalidLiteral {
            raw: value.to_string(),
        }
    })
}

pub(crate) fn f64_to_exact_i64(value: f64) -> Option<i64> {
    if !value.is_finite() || !(-9_007_199_254_740_992.0..=9_007_199_254_740_992.0).contains(&value) {
        return None;
    }
    let rounded = value.round();
    if (value - rounded).abs() > 0.0 {
        return None;
    }
    format!("{rounded:.0}").parse::<i64>().ok()
}

pub(crate) fn f64_to_small_rational(value: f64) -> Option<(i16, i16)> {
    if !value.is_finite() {
        return None;
    }
    let min_i16 = f64::from(i16::MIN);
    let max_i16 = f64::from(i16::MAX);
    for den in 1i16..=12 {
        let scaled = value * f64::from(den);
        if scaled.is_finite() && scaled >= min_i16 && scaled <= max_i16 {
            let rounded = scaled.round();
            if (scaled - rounded).abs() <= 1e-9
                && let Ok(num) = format!("{rounded:.0}").parse::<i16>()
            {
                return Some((num, den));
            }
        }
    }
    None
}

pub(crate) fn unit_expr_to_string(unit: &UnitExpr) -> String {
    let mut out = String::new();
    for (idx, factor) in unit.factors.iter().enumerate() {
        if idx > 0 {
            match factor.op {
                Some(UnitOp::Div) => out.push('/'),
                Some(UnitOp::Mul) | None => out.push('*'),
            }
        }
        out.push_str(&factor.symbol);
        if let Some(ref exp) = factor.exp {
            match exp {
                UnitExp::Int(n) => {
                    out.push('^');
                    out.push_str(&n.to_string());
                }
                UnitExp::Frac(num, den) => {
                    out.push_str("^(");
                    out.push_str(&num.to_string());
                    out.push('/');
                    out.push_str(&den.to_string());
                    out.push(')');
                }
            }
        }
    }
    out
}

pub(crate) fn eval_quantity_literal(raw: &str, unit: &UnitExpr) -> Result<Quantity, EvalError> {
    let value = parse_f64_literal(raw)?;
    let unit_str = unit_expr_to_string(unit);
    let parsed_unit = parse_unit(&unit_str)?;
    Ok(Quantity::from_unit(value, &parsed_unit)?)
}

pub(crate) fn format_origin(origin: &Origin) -> String {
    let kind = match origin.kind {
        OriginKind::Given => "given",
        OriginKind::Measured => "measured",
        OriginKind::Assumed => "assumed",
        OriginKind::Per => "per",
    };
    match &origin.target {
        OriginTarget::Text(text) => format!("{kind} \"{text}\""),
        OriginTarget::MultiText(texts) => {
            let joined = texts
                .iter()
                .map(|t| format!("\"{t}\""))
                .collect::<Vec<_>>()
                .join(", ");
            format!("{kind} [{joined}]")
        }
        OriginTarget::Expr(expr) => format!("{kind} {}", crate::syntax::format_expr(expr)),
    }
}
