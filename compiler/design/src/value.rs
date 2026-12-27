mod name;
#[path = "value/tol.rs"]
mod tol;

use std::hash::{Hash, Hasher};

use arc_syntax::{DIM_STEP, Dims, Op, describe, unit};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Quantity {
    pub base: f64,
    pub dims: Dims,
    pub unit: Option<String>,
    pub fit: Option<String>,
    pub worked: bool,
}

#[derive(Clone, Debug, PartialEq, Hash, Deserialize)]
pub enum Value {
    Number(Quantity),
    Text(String),
    Flag(bool),
    List(Vec<Self>),
    Record(Vec<(String, Self)>),
    Thing { id: usize, path: String },
}

const SHOWN_UNITS: [(&str, Dims, f64); 16] = [
    ("mm", [6, 0, 0, 0, 0], 1.0),
    ("deg", [0, 0, 0, 0, 6], std::f64::consts::PI / 180.0),
    ("kg", [0, 6, 0, 0, 0], 1.0),
    ("s", [0, 0, 6, 0, 0], 1.0),
    ("K", [0, 0, 0, 6, 0], 1.0),
    ("N", [6, 6, -12, 0, 0], 1e3),
    ("Nm", TORQUE_DIMS, 1e6),
    ("J", ENERGY_DIMS, 1e6),
    ("MPa", [-6, 6, -12, 0, 0], 1e3),
    ("kW", POWER_DIMS, 1e9),
    ("rpm", [0, 0, -6, 0, 6], std::f64::consts::TAU / 60.0),
    ("Hz", [0, 0, -6, 0, 0], 1.0),
    ("mps", [6, 0, -6, 0, 0], 1e3),
    ("mm^3", [18, 0, 0, 0, 0], 1.0),
    ("N/mm", [0, 6, -12, 0, 0], 1e3),
    ("kg/m", [-6, 6, 0, 0, 0], 1e-3),
];

const HOUR_DIMS: Dims = [0, 0, 6, 0, 0];
const HOUR_FACTOR: f64 = 3600.0;
const TORQUE_DIMS: Dims = [12, 6, -12, 0, 0];
const ENERGY_DIMS: Dims = [12, 6, -12, 0, 6];
const POWER_DIMS: Dims = [12, 6, -18, 0, 0];
const TIME_DIMS: Dims = [0, 0, 6, 0, 0];
const HEAT_DIMS: Dims = [0, 0, 0, 6, 0];

const LONG: f64 = 7200.0;

const TEMP_FIX: &str = "convert to K or use dC or dF";

use tol::{abs_temp, affine_unit, norm_temp, temp_kelvin};

pub(crate) fn alike(a: Dims, b: Dims) -> bool {
    let ([a0, a1, a2, a3, a4], [b0, b1, b2, b3, b4]) = (a, b);
    if (a == TORQUE_DIMS && b == ENERGY_DIMS) || (a == ENERGY_DIMS && b == TORQUE_DIMS) {
        return false;
    }
    (a0, a1, a2, a3) == (b0, b1, b2, b3) && (a4 == b4 || (a0, a1, a2, a3) != (0, 0, 0, 0))
}

pub(crate) fn is_poly_zero(q: &Quantity) -> bool {
    q.base == 0.0 && q.dims == [0; 5] && q.unit.is_none() && !q.worked
}

fn trim(value: f64) -> String {
    if value.abs() < 1e-12 {
        return "0".to_owned();
    }
    let mut digits = 5_usize;
    let mut size = value.abs();
    while size >= 10.0 && digits > 0 {
        size /= 10.0;
        digits -= 1;
    }
    while size < 1.0 && digits < 12 {
        size *= 10.0;
        digits += 1;
    }
    let text = format!("{value:.digits$}");
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    }
}

impl Hash for Quantity {
    fn hash<H: Hasher>(&self, state: &mut H) {
        let bits = if self.base == 0.0 {
            0
        } else {
            self.base.to_bits()
        };
        (bits, self.dims, &self.unit, &self.fit).hash(state);
    }
}

impl PartialEq for Quantity {
    fn eq(&self, other: &Self) -> bool {
        self.base == other.base
            && self.dims == other.dims
            && self.unit == other.unit
            && self.fit == other.fit
    }
}

impl Quantity {
    #[must_use]
    pub const fn plain(base: f64) -> Self {
        Self {
            base,
            dims: [0; 5],
            unit: None,
            fit: None,
            worked: true,
        }
    }

    #[must_use]
    pub fn angle(&self) -> Option<f64> {
        (self.dims == [0, 0, 0, 0, DIM_STEP]).then_some(self.base)
    }

    #[must_use]
    pub fn fit_limits(&self) -> Option<crate::fit::FitLimits> {
        let fit = self.fit.as_deref()?;
        if self.dims != [DIM_STEP, 0, 0, 0, 0] {
            return None;
        }
        crate::fit::fit_limits(self.base, fit).or_else(|| {
            let (lower_mm, upper_mm) = crate::eval::parse_tol_fit(fit)?;
            Some(crate::fit::FitLimits { lower_mm, upper_mm })
        })
    }

    #[must_use]
    pub fn tol_limits(&self) -> Option<(f64, f64)> {
        let fit = self.fit.as_deref()?;
        if let Some((lo, up)) = crate::eval::parse_tol_fit(fit) {
            return Some((lo, up));
        }
        if self.dims == [DIM_STEP, 0, 0, 0, 0] {
            return crate::fit::fit_limits(self.base, fit).map(|l| (l.lower_mm, l.upper_mm));
        }
        None
    }

    #[must_use]
    pub fn length(base: f64) -> Self {
        Self {
            base,
            dims: [DIM_STEP, 0, 0, 0, 0],
            unit: Some("mm".to_owned()),
            fit: None,
            worked: true,
        }
    }

    #[must_use]
    pub fn turn(base: f64) -> Self {
        Self {
            dims: [0, 0, 0, 0, DIM_STEP],
            unit: Some("deg".to_owned()),
            ..Self::plain(base)
        }
    }

    #[must_use]
    pub fn shown(&self) -> (String, String) {
        if let Some(named) = self
            .unit
            .as_deref()
            .and_then(unit)
            .filter(|found| found.dims == self.dims)
        {
            return (trim(named.from_base(self.base)), named.name);
        }
        if self.dims == HOUR_DIMS && self.base.abs() >= LONG {
            return (trim(self.base / HOUR_FACTOR), "h".to_owned());
        }
        if let Some((name, _, factor)) = SHOWN_UNITS
            .iter()
            .find(|(_, dims, _)| *dims == self.dims)
            .or_else(|| {
                SHOWN_UNITS
                    .iter()
                    .find(|(_, dims, _)| dims[4] == 0 && alike(*dims, self.dims))
            })
        {
            return (trim(self.base / *factor), (*name).to_owned());
        }
        if self.dims == [0; 5] {
            return (trim(self.base), String::new());
        }
        (trim(self.base), describe(self.dims))
    }
}

impl std::fmt::Display for Quantity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (number, unit) = self.shown();
        f.write_str(&number)?;
        for tail in [unit.as_str(), self.fit.as_deref().unwrap_or("")] {
            if !tail.is_empty() {
                write!(f, " {tail}")?;
            }
        }
        Ok(())
    }
}

impl std::fmt::Display for Value {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Number(quantity) => quantity.fmt(f),
            Self::Text(text) => write!(f, "\"{text}\""),
            Self::Flag(flag) => flag.fmt(f),
            Self::List(items) => {
                f.write_str("[")?;
                for (index, item) in items.iter().enumerate() {
                    if index > 0 {
                        f.write_str(", ")?;
                    }
                    item.fmt(f)?;
                }
                f.write_str("]")
            }
            Self::Record(fields) => {
                f.write_str("{ ")?;
                for (index, (name, value)) in fields.iter().enumerate() {
                    if index > 0 {
                        f.write_str(", ")?;
                    }
                    write!(f, "{name} = {value}")?;
                }
                f.write_str(" }")
            }
            Self::Thing { path, .. } => f.write_str(path),
        }
    }
}

impl Value {
    pub(crate) fn taken(self, dims: Option<Dims>) -> Self {
        match (self, dims) {
            (Self::Number(quantity), Some(dims))
                if alike(quantity.dims, dims) || is_poly_zero(&quantity) =>
            {
                Self::Number(Quantity { dims, ..quantity })
            }
            (value, _) => value,
        }
    }

    #[must_use]
    pub fn what(&self) -> String {
        match self {
            Self::Number(quantity) => describe(quantity.dims),
            Self::Text(_) => "text".to_owned(),
            Self::Flag(_) => "flag".to_owned(),
            Self::List(_) => "list".to_owned(),
            Self::Record(_) => "record".to_owned(),
            Self::Thing { .. } => "part".to_owned(),
        }
    }

    #[must_use]
    pub const fn number(&self) -> Option<&Quantity> {
        match self {
            Self::Number(quantity) => Some(quantity),
            _ => None,
        }
    }

    #[must_use]
    pub fn field(&self, name: &str) -> Option<&Self> {
        match self {
            Self::Record(fields) => fields
                .iter()
                .find(|(known, _)| known == name)
                .map(|(_, value)| value),
            _ => None,
        }
    }

    #[must_use]
    pub fn text(&self) -> Option<&str> {
        match self {
            Self::Text(text) => Some(text),
            _ => None,
        }
    }

    #[must_use]
    pub const fn flag(&self) -> Option<bool> {
        match self {
            Self::Flag(flag) => Some(*flag),
            _ => None,
        }
    }
}

#[derive(Serialize)]
struct Shown<'a> {
    value: f64,
    unit: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    fit: Option<&'a str>,
}

#[derive(Serialize)]
#[serde(rename = "Value")]
enum Kept<'a> {
    Number(&'a Quantity),
    Text(&'a str),
    Flag(bool),
    List(&'a [Value]),
    Record(&'a [(String, Value)]),
    Thing { id: usize, path: &'a str },
}

impl<'a> From<&'a Value> for Kept<'a> {
    fn from(value: &'a Value) -> Self {
        match value {
            Value::Number(quantity) => Self::Number(quantity),
            Value::Text(text) => Self::Text(text),
            Value::Flag(flag) => Self::Flag(*flag),
            Value::List(items) => Self::List(items),
            Value::Record(fields) => Self::Record(fields),
            Value::Thing { id, path } => Self::Thing { id: *id, path },
        }
    }
}

impl Serialize for Value {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if arc_syntax::store::whole() {
            return Kept::from(self).serialize(serializer);
        }
        match self {
            Self::Number(quantity) => {
                let (number, unit) = quantity.shown();
                Shown {
                    value: number.parse().unwrap_or(quantity.base),
                    unit: &unit,
                    fit: quantity.fit.as_deref(),
                }
                .serialize(serializer)
            }
            Self::Text(text) => serializer.serialize_str(text),
            Self::Flag(flag) => serializer.serialize_bool(*flag),
            Self::List(items) => serializer.collect_seq(items),
            Self::Record(fields) => serializer.collect_map(fields.iter().map(|(k, v)| (k, v))),
            Self::Thing { path, .. } => serializer.collect_map([("part", path)]),
        }
    }
}

pub(crate) struct Wrong {
    pub(crate) message: String,
    pub(crate) fix: String,
}

impl Wrong {
    pub(crate) fn new(message: impl Into<String>, fix: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            fix: fix.into(),
        }
    }
}

fn rad_mismatch(a: Dims, b: Dims) -> bool {
    let rad2 = [0, 0, 0, 0, 2 * DIM_STEP];
    let rad_neg2 = [0, 0, 0, 0, -2 * DIM_STEP];
    let plain = [0; 5];
    (a == plain && (b == rad2 || b == rad_neg2)) || (b == plain && (a == rad2 || a == rad_neg2))
}

fn unit_fix(a: Dims, b: Dims, base: &str) -> String {
    if rad_mismatch(a, b) {
        format!("{base}; torque is power / speed * 1 rad (not / (speed * 1 rad))")
    } else {
        base.to_owned()
    }
}

fn compare(op: Op, left: &Value, right: &Value) -> Result<bool, Wrong> {
    if let (Value::List(a), Value::List(b), Op::Equal | Op::Differ) = (left, right, op) {
        let mut same = a.len() == b.len();
        for (a, b) in a.iter().zip(b) {
            same &= compare(Op::Equal, a, b)?;
        }
        return Ok(same == (op == Op::Equal));
    }
    let order = match (left, right) {
        (Value::Number(a), Value::Number(b)) => {
            if !alike(a.dims, b.dims) && !is_poly_zero(a) && !is_poly_zero(b) {
                return Err(Wrong::new(
                    format!(
                        "a {} cannot be compared with a {}",
                        left.what(),
                        right.what()
                    ),
                    unit_fix(a.dims, b.dims, "give both sides the same kind of unit"),
                ));
            }
            let (av, bv) = if a.dims == HEAT_DIMS && b.dims == HEAT_DIMS {
                (temp_kelvin(a), temp_kelvin(b))
            } else {
                (a.base, b.base)
            };
            let slack = 1e-9 * av.abs().max(bv.abs()).max(1e-9);
            if (av - bv).abs() <= slack {
                std::cmp::Ordering::Equal
            } else {
                av.total_cmp(&bv)
            }
        }
        (Value::Text(a), Value::Text(b)) => a.cmp(b),
        (Value::Flag(a), Value::Flag(b)) => a.cmp(b),
        _ => {
            return Err(Wrong::new(
                format!("{} cannot be compared with {}", left.what(), right.what()),
                "compare two values of the same kind",
            ));
        }
    };
    Ok(match op {
        Op::Equal => order.is_eq(),
        Op::Differ => order.is_ne(),
        Op::Less => order.is_lt(),
        Op::AtMost => order.is_le(),
        Op::More => order.is_gt(),
        _ => order.is_ge(),
    })
}

fn round_dim(wide: f64) -> Option<i16> {
    let rounded = wide.round();
    if !(-600.0..=600.0).contains(&rounded) || (rounded - wide).abs() >= 1e-9 {
        return None;
    }
    if rounded.abs() < 0.5 {
        return Some(0);
    }
    let bits = rounded.to_bits();
    let negative = (bits >> 63) != 0;
    let exp = i32::try_from((bits >> 52) & 0x7ff).ok()? - 1023;
    let mant = (bits & ((1_u64 << 52) - 1)) | (1_u64 << 52);
    let shift = u32::try_from(52 - exp).ok()?;
    let mag = i16::try_from(mant >> shift).ok()?;
    Some(if negative { -mag } else { mag })
}

fn power(a: &Quantity, b: &Quantity) -> Result<Quantity, Wrong> {
    if affine_unit(a).is_some() {
        return Err(Wrong::new("cannot raise an absolute temperature", TEMP_FIX));
    }
    if b.dims != [0; 5] {
        return Err(Wrong::new(
            "a power must be a plain number",
            "remove its unit",
        ));
    }
    let mut dims = a.dims;
    for dim in &mut dims {
        let wide = f64::from(*dim) * b.base;
        *dim = round_dim(wide).ok_or_else(|| {
            Wrong::new(
                format!("{} to the power {} has no unit", describe(a.dims), b.base),
                "use whole or half powers",
            )
        })?;
    }
    Ok(Quantity {
        base: a.base.powf(b.base),
        dims,
        unit: None,
        fit: None,
        worked: true,
    })
}

pub(crate) fn combine(op: Op, left: &Value, right: &Value) -> Result<Value, Wrong> {
    if matches!(
        op,
        Op::Equal | Op::Differ | Op::Less | Op::AtMost | Op::More | Op::AtLeast
    ) {
        return compare(op, left, right).map(Value::Flag);
    }
    if let (Value::Text(a), Op::Add) = (left, op) {
        let tail = match right {
            Value::Number(quantity) => quantity.in_name(),
            _ => right
                .text()
                .map_or_else(|| right.to_string(), str::to_owned),
        };
        return Ok(Value::Text(format!("{a}{tail}")));
    }
    let (Value::Number(a), Value::Number(b)) = (left, right) else {
        return Err(Wrong::new(
            format!(
                "`{}` cannot join {} and {}",
                op.text(),
                left.what(),
                right.what()
            ),
            "use numbers here",
        ));
    };
    let merged = |base: f64, dims: Dims, unit: Option<String>, fit: Option<String>| {
        Ok(Value::Number(Quantity {
            base,
            dims,
            unit,
            fit,
            worked: true,
        }))
    };
    match op {
        Op::Add | Op::Sub => {
            let (a_zero, b_zero) = (is_poly_zero(a), is_poly_zero(b));
            if a_zero && b_zero {
                return Ok(Value::Number(Quantity {
                    base: 0.0,
                    dims: [0; 5],
                    unit: None,
                    fit: None,
                    worked: false,
                }));
            }
            if a_zero && !b_zero {
                let (raw, unit) = norm_temp(b);
                let out_base = if op == Op::Add { raw } else { -raw };
                let fit = if op == Op::Add {
                    b.fit
                        .clone()
                        .filter(|f| crate::eval::parse_tol_fit(f).is_some())
                } else {
                    tol::scale_tol_neg(b)
                };
                return merged(out_base, b.dims, unit, fit);
            }
            if b_zero && !a_zero {
                let (raw, unit) = norm_temp(a);
                let fit = a
                    .fit
                    .clone()
                    .filter(|f| crate::eval::parse_tol_fit(f).is_some());
                return merged(raw, a.dims, unit, fit);
            }
            if !alike(a.dims, b.dims) {
                let verb = if op == Op::Add {
                    "added to"
                } else {
                    "taken from"
                };
                return Err(Wrong::new(
                    format!("a {} cannot be {verb} a {}", right.what(), left.what()),
                    unit_fix(a.dims, b.dims, "give both the same kind of unit"),
                ));
            }
            let (a_abs, b_abs) = (abs_temp(a), abs_temp(b));
            if a.dims == HEAT_DIMS && (a_abs || b_abs) {
                if op == Op::Add && a_abs && b_abs {
                    return Err(Wrong::new("cannot add two absolute temperatures", TEMP_FIX));
                }
                let (av, bv) = (temp_kelvin(a), temp_kelvin(b));
                let result = if op == Op::Add { av + bv } else { av - bv };
                let unit = (!(op == Op::Sub && a_abs && b_abs)).then(|| "K".to_owned());
                let fit = tol::combine_tol(op, a, b, result, HEAT_DIMS, unit.as_deref());
                return merged(result, HEAT_DIMS, unit, fit);
            }
            let other = if op == Op::Add { b.base } else { -b.base };
            let out_base = a.base + other;
            let fit = tol::combine_tol(op, a, b, out_base, a.dims, a.unit.as_deref());
            merged(out_base, a.dims, a.unit.clone(), fit)
        }
        Op::Mul | Op::Div => {
            if let Some(u) = affine_unit(a)
                && op == Op::Mul
                && !a.worked
                && b.dims == [0; 5]
                && b.base.to_bits() == (-1.0_f64).to_bits()
                && b.worked
            {
                let negated = u.to_base(-u.from_base(a.base));
                return merged(negated, a.dims, a.unit.clone(), tol::scale_tol_neg(a));
            }
            if affine_unit(a).is_some() || affine_unit(b).is_some() {
                return Err(Wrong::new("cannot scale an absolute temperature", TEMP_FIX));
            }
            let sign = if op == Op::Mul { 1 } else { -1 };
            let mut dims = a.dims;
            for (dim, other) in dims.iter_mut().zip(b.dims) {
                *dim += sign * other;
            }
            if op == Op::Mul
                && ((a.dims == POWER_DIMS && b.dims == TIME_DIMS)
                    || (a.dims == TIME_DIMS && b.dims == POWER_DIMS))
            {
                dims = ENERGY_DIMS;
            } else if op == Op::Div && a.dims == ENERGY_DIMS && b.dims == POWER_DIMS {
                dims = TIME_DIMS;
            } else if op == Op::Div && a.dims == ENERGY_DIMS && b.dims == TIME_DIMS {
                dims = POWER_DIMS;
            }
            let unit = [(a, b), (b, a)]
                .into_iter()
                .find(|(_, other)| other.dims == [0; 5])
                .and_then(|(kept, _)| kept.unit.clone());
            if op == Op::Div && b.base.abs() < 1e-300 {
                return Err(Wrong::new(
                    "this divides by zero",
                    "check the value below the line",
                ));
            }
            let base = if op == Op::Mul {
                a.base * b.base
            } else {
                a.base / b.base
            };
            let out_unit = unit.filter(|_| dims != [0; 5]);
            let fit = tol::combine_tol(op, a, b, base, dims, out_unit.as_deref());
            merged(base, dims, out_unit, fit)
        }
        _ => power(a, b).map(Value::Number),
    }
}

#[cfg(test)]
#[path = "value.test.rs"]
mod tests;
