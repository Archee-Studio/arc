use arc_syntax::{Op, Span, Unit, unit};

use crate::value::{Quantity, Value, Wrong, alike, combine};

pub(super) const MAX_COMP_ITEMS: usize = 10_000;

#[derive(Clone, Debug)]
pub(crate) enum Outcome {
    Val(Value),
    Absent,
    Range {
        start: Option<Quantity>,
        end: Option<Quantity>,
        inclusive: bool,
    },
}

impl Outcome {
    pub(super) fn into_value(self, span: Span) -> Result<Value, (Span, Wrong)> {
        match self {
            Self::Val(value) => Ok(value),
            Self::Absent => Err((
                span,
                Wrong::new(
                    "value is none (missing)",
                    "provide a default with `??`, e.g. `corner ?? 0.06 * a`",
                ),
            )),
            Self::Range { .. } => Err((
                span,
                Wrong::new(
                    "a range cannot stand alone as a value",
                    "use it with `in` or inside a list comprehension `[x for x in 0..6]`",
                ),
            )),
        }
    }
}

pub fn parse_tol_fit(fit: &str) -> Option<(f64, f64)> {
    if let Some(rest) = fit.strip_prefix("+-") {
        let mag = parse_mag(rest)?;
        return Some((-mag, mag));
    }
    let (up_raw, lo_raw) = fit.split_once('/')?;
    let unit_tail = lo_raw
        .trim()
        .split_once(' ')
        .map(|(_, u)| u.trim())
        .filter(|u| !u.is_empty());
    let up = parse_signed(up_raw, unit_tail)?;
    let lo = parse_signed(lo_raw, None)?;
    if lo <= up {
        Some((lo, up))
    } else {
        Some((up, lo))
    }
}

fn parse_signed(raw: &str, fallback_unit: Option<&str>) -> Option<f64> {
    let trimmed = raw.trim();
    let (sign, rest) = if let Some(r) = trimmed.strip_prefix('+') {
        (1.0, r)
    } else {
        let r = trimmed.strip_prefix('-')?;
        (-1.0, r)
    };
    let rest = rest.trim();
    if rest.is_empty() {
        return None;
    }
    let mag = if rest.contains(' ') {
        parse_mag(rest)?
    } else if let Some(unit_str) = fallback_unit {
        let num = rest.parse::<f64>().ok()?;
        let u = unit(unit_str)?;
        let val = num * u.factor;
        val.is_finite().then_some(val)?
    } else {
        parse_mag(rest)?
    };
    let signed = sign * mag;
    signed.is_finite().then_some(signed)
}

fn parse_mag(raw: &str) -> Option<f64> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Ok(num) = trimmed.parse::<f64>() {
        return num.is_finite().then_some(num);
    }
    let (num_str, unit_str) = trimmed.split_once(' ')?;
    let num = num_str.trim().parse::<f64>().ok()?;
    let u = unit(unit_str.trim())?;
    let val = num * u.factor;
    val.is_finite().then_some(val)
}

fn format_num(value: f64) -> String {
    if value.abs() < 1e-12 {
        return "0".to_owned();
    }
    let text = format!("{value:.6}");
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    }
}

pub(crate) fn format_tol_fit(lo_base: f64, hi_base: f64, unit_name: Option<&str>) -> String {
    let (factor, unit_suffix) = match unit_name.and_then(unit) {
        Some(u) => (u.factor, format!(" {}", u.name)),
        None => (1.0, String::new()),
    };
    let lo = lo_base / factor;
    let hi = hi_base / factor;
    if (lo + hi).abs() <= 1e-12 * lo.abs().max(hi.abs()).max(1e-12) {
        format!("+-{}{}", format_num(hi.abs()), unit_suffix)
    } else {
        let up = format_num(hi);
        let up_part = if hi >= 0.0 { format!("+{up}") } else { up };
        let dn = format_num(-lo);
        let dn_part = if lo <= 0.0 {
            format!("-{dn}")
        } else {
            format!("+{}", format_num(lo))
        };
        format!("{up_part}/{dn_part}{unit_suffix}")
    }
}

#[derive(Clone, Copy)]
pub(super) enum AbsentMode {
    Fail,
    Quiet,
}

#[derive(Clone, Copy)]
pub(super) enum TolKind {
    Symmetric,
    Asymmetric,
}

#[derive(Clone, Copy)]
pub(super) enum Bound {
    Exclusive,
    Inclusive,
}

impl Bound {
    pub(super) const fn is_inclusive(self) -> bool {
        matches!(self, Self::Inclusive)
    }
}

#[derive(Clone, Copy)]
pub(super) enum ApproxMode {
    Absolute,
    Relative,
}

pub(super) fn eval_tolerance(
    nom: &Value,
    up: &Value,
    lo: &Value,
    kind: TolKind,
) -> Result<Value, Wrong> {
    let (Value::Number(nom), Value::Number(up), Value::Number(lo)) = (nom, up, lo) else {
        return Err(Wrong::new(
            "a tolerance requires numbers",
            "write e.g. `196 mm +- 0.1 mm` or `120 mm +0.03/-0 mm`",
        ));
    };
    let resolve = |bound: &Quantity| -> Result<f64, Wrong> {
        if bound.dims == [0; 5] {
            if let Some(u) = nom.unit.as_deref().and_then(unit) {
                return Ok(bound.base * u.factor);
            }
            return Ok(bound.base);
        }
        if !alike(nom.dims, bound.dims) {
            return Err(Wrong::new(
                format!(
                    "tolerance unit mismatch: nominal is {}, tolerance is {}",
                    Value::Number(nom.clone()).what(),
                    Value::Number(bound.clone()).what()
                ),
                "give the tolerance the same kind of unit as the nominal value",
            ));
        }
        Ok(bound.base)
    };
    let up_base = resolve(up)?;
    let lo_base = resolve(lo)?;
    if up_base < 0.0 || lo_base < 0.0 {
        return Err(Wrong::new(
            "tolerance magnitudes must be non-negative",
            "write e.g. `196 mm +- 0.1 mm` or `120 mm +0.03/-0 mm`",
        ));
    }
    let (factor, unit_suffix) = match nom.unit.as_deref().and_then(unit) {
        Some(u) => (u.factor, format!(" {}", u.name)),
        None => (1.0, String::new()),
    };
    let fit = match kind {
        TolKind::Symmetric => format!("+-{}{}", format_num(up_base / factor), unit_suffix),
        TolKind::Asymmetric => format!(
            "+{}/-{}{}",
            format_num(up_base / factor),
            format_num(lo_base / factor),
            unit_suffix
        ),
    };
    Ok(Value::Number(Quantity {
        fit: Some(fit),
        ..nom.clone()
    }))
}

pub(super) fn eval_convert(value: &Value, target: &Unit) -> Result<Value, Wrong> {
    let Value::Number(q) = value else {
        return Err(Wrong::new(
            format!("cannot convert {} with `as`", value.what()),
            "use `as` on a number with a matching unit",
        ));
    };
    if !alike(q.dims, target.dims) {
        return Err(Wrong::new(
            format!(
                "cannot convert {} to {} (`{}`)",
                value.what(),
                arc_syntax::describe(target.dims),
                target.name
            ),
            "use a target unit with the same physical dimension",
        ));
    }
    let converted = target.from_base(q.base);
    if !converted.is_finite() {
        return Err(Wrong::new(
            "unit conversion produced a non-finite number",
            "check the value and target unit",
        ));
    }
    Ok(Value::Number(Quantity::plain(converted)))
}

pub(super) fn eval_range(
    start: Option<&Value>,
    end: Option<&Value>,
    bound: Bound,
) -> Result<Outcome, Wrong> {
    let to_q = |val: Option<&Value>| -> Result<Option<Quantity>, Wrong> {
        let Some(val) = val else { return Ok(None) };
        match val {
            Value::Number(q) => Ok(Some(q.clone())),
            other => Err(Wrong::new(
                format!("range bounds must be numbers, got {}", other.what()),
                "write numeric bounds such as `0..6` or `20..=100 mm`",
            )),
        }
    };
    let s = to_q(start)?;
    let e = to_q(end)?;
    if let (Some(sq), Some(eq)) = (&s, &e)
        && !alike(sq.dims, eq.dims)
    {
        return Err(Wrong::new(
            format!(
                "range bounds have different units: {} vs {}",
                arc_syntax::describe(sq.dims),
                arc_syntax::describe(eq.dims)
            ),
            "give both bounds the same kind of unit",
        ));
    }
    Ok(Outcome::Range {
        start: s,
        end: e,
        inclusive: bound.is_inclusive(),
    })
}

pub(super) fn in_range(
    value: &Value,
    start: Option<&Quantity>,
    end: Option<&Quantity>,
    bound: Bound,
) -> Result<bool, Wrong> {
    let Value::Number(q) = value else {
        return Err(Wrong::new(
            format!("cannot test {} against a range", value.what()),
            "use a number on the left side of `in`",
        ));
    };
    if let Some(s) = start {
        if !alike(q.dims, s.dims) {
            return Err(Wrong::new(
                format!(
                    "cannot compare {} with range bound {}",
                    value.what(),
                    arc_syntax::describe(s.dims)
                ),
                "give both sides the same kind of unit",
            ));
        }
        let slack = 1e-9 * q.base.abs().max(s.base.abs()).max(1e-9);
        if q.base + slack < s.base {
            return Ok(false);
        }
    }
    if let Some(e) = end {
        if !alike(q.dims, e.dims) {
            return Err(Wrong::new(
                format!(
                    "cannot compare {} with range bound {}",
                    value.what(),
                    arc_syntax::describe(e.dims)
                ),
                "give both sides the same kind of unit",
            ));
        }
        let slack = 1e-9 * q.base.abs().max(e.base.abs()).max(1e-9);
        match bound {
            Bound::Inclusive => {
                if q.base - slack > e.base {
                    return Ok(false);
                }
            }
            Bound::Exclusive => {
                if q.base + slack >= e.base {
                    return Ok(false);
                }
            }
        }
    }
    Ok(true)
}

pub(super) fn eval_in(value: &Value, target: &Outcome) -> Result<Value, Wrong> {
    match target {
        Outcome::Range {
            start,
            end,
            inclusive,
        } => {
            let bound = if *inclusive {
                Bound::Inclusive
            } else {
                Bound::Exclusive
            };
            in_range(value, start.as_ref(), end.as_ref(), bound).map(Value::Flag)
        }
        Outcome::Val(Value::List(items)) => {
            for item in items {
                let matched = combine(Op::Equal, value, item)?;
                if matched.flag() == Some(true) {
                    return Ok(Value::Flag(true));
                }
            }
            Ok(Value::Flag(false))
        }
        Outcome::Absent => Err(Wrong::new(
            "cannot check membership in none",
            "use a range or list on the right side of `in`",
        )),
        Outcome::Val(other) => Err(Wrong::new(
            format!("cannot check membership in {}", other.what()),
            "use a range or list on the right side of `in`",
        )),
    }
}

pub(super) fn eval_approx(
    left: &Value,
    right: &Value,
    tol: &Value,
    mode: ApproxMode,
) -> Result<Value, Wrong> {
    let (Value::Number(a), Value::Number(b), Value::Number(t)) = (left, right, tol) else {
        return Err(Wrong::new(
            "`~=` compares numbers",
            "write e.g. `check a ~= b within 1%` or `check a ~= b within 0.5 mm`",
        ));
    };
    if !alike(a.dims, b.dims) {
        return Err(Wrong::new(
            format!(
                "a {} cannot be compared with a {}",
                left.what(),
                right.what()
            ),
            "give both sides the same kind of unit",
        ));
    }
    if t.base < 0.0 || !t.base.is_finite() {
        return Err(Wrong::new(
            "tolerance after `within` must be non-negative",
            "write a positive tolerance such as `within 1%` or `within 0.5 mm`",
        ));
    }
    let diff = (a.base - b.base).abs();
    let limit = match mode {
        ApproxMode::Relative => {
            if t.dims != [0; 5] {
                return Err(Wrong::new(
                    "percentage tolerance must be dimensionless",
                    "write e.g. `within 1%`",
                ));
            }
            b.base.abs() * t.base
        }
        ApproxMode::Absolute => {
            if !alike(a.dims, t.dims) {
                return Err(Wrong::new(
                    format!(
                        "tolerance unit {} does not match {}",
                        tol.what(),
                        left.what()
                    ),
                    "give the tolerance the same kind of unit, or use `%`",
                ));
            }
            t.base
        }
    };
    let slack = 1e-12 * a.base.abs().max(b.base.abs()).max(limit).max(1.0);
    Ok(Value::Flag(diff <= limit + slack))
}

pub(super) fn materialize_range(
    start: Option<&Quantity>,
    end: Option<&Quantity>,
    bound: Bound,
) -> Result<Vec<Value>, Wrong> {
    let (Some(s), Some(e)) = (start, end) else {
        return Err(Wrong::new(
            "unbounded range cannot be iterated",
            "give both start and end bounds, e.g. `0..6`",
        ));
    };
    let factor = s.unit.as_deref().and_then(unit).map_or(1.0, |u| u.factor);
    let from = s.base / factor;
    let to = e.base / factor;
    if !from.is_finite() || !to.is_finite() {
        return Err(Wrong::new(
            "range bounds must be finite numbers",
            "check the bounds of the range",
        ));
    }
    let start_i = from.round();
    let end_i = to.round();
    if (from - start_i).abs() > 1e-9 || (to - end_i).abs() > 1e-9 {
        return Err(Wrong::new(
            "range iteration requires whole-number bounds",
            "use integer bounds such as `0..6` or `20..=30 mm`",
        ));
    }
    let stop = match bound {
        Bound::Inclusive => end_i,
        Bound::Exclusive => end_i - 1.0,
    };
    if stop < start_i {
        return Ok(Vec::new());
    }
    let max_items = u32::try_from(MAX_COMP_ITEMS).unwrap_or(u32::MAX);
    if stop - start_i + 1.0 > f64::from(max_items) {
        return Err(Wrong::new(
            format!("range exceeds safety cap of {MAX_COMP_ITEMS} items"),
            "use a smaller range",
        ));
    }
    let mut out = Vec::new();
    let mut val = start_i;
    while val <= stop + 1e-9 {
        if out.len() >= MAX_COMP_ITEMS {
            return Err(Wrong::new(
                format!("range exceeds safety cap of {MAX_COMP_ITEMS} items"),
                "use a smaller range",
            ));
        }
        out.push(Value::Number(Quantity {
            base: val * factor,
            dims: s.dims,
            unit: s.unit.clone(),
            fit: None,
            worked: false,
        }));
        val += 1.0;
    }
    Ok(out)
}

pub(super) fn eval_at(list: &Value, index: &Value) -> Result<Value, Wrong> {
    let Value::List(items) = list else {
        return Err(Wrong::new(
            format!("cannot index into {}", list.what()),
            "destructure or index a list value",
        ));
    };
    let Value::Number(q) = index else {
        return Err(Wrong::new(
            "list index must be a number",
            "use a whole-number index starting from 0",
        ));
    };
    if q.dims != [0; 5] || !q.base.is_finite() {
        return Err(Wrong::new(
            "list index must be a plain whole number",
            "use a whole-number index starting from 0",
        ));
    }
    let rounded = q.base.round();
    if (q.base - rounded).abs() > 1e-9 || rounded < 0.0 {
        return Err(Wrong::new(
            format!("list index {} is invalid", q.base),
            "use a non-negative whole-number index",
        ));
    }
    let Some((_, item)) = items.iter().enumerate().find(|(i, _)| {
        u32::try_from(*i)
            .ok()
            .is_some_and(|n| (f64::from(n) - rounded).abs() < 1e-9)
    }) else {
        return Err(Wrong::new(
            format!(
                "list index {rounded} is out of bounds for length {}",
                items.len()
            ),
            "check the list length",
        ));
    };
    Ok(item.clone())
}

pub(super) fn merge_record_item(fields: &mut Vec<(String, Value)>, name: String, value: Value) {
    if let Some((_, slot)) = fields.iter_mut().find(|(k, _)| *k == name) {
        *slot = value;
    } else {
        fields.push((name, value));
    }
}
