use core::cmp::Ordering;
use core::ops::Deref;

use arc_kernel::math::Interval;
use arc_kernel::units::{Dims, Quantity, UnitError};

use crate::eval::error::EvalError;
use crate::eval::fit::limits_um;
use crate::eval::value::Value;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Band {
    range: Interval,
    nominal: Quantity,
}

impl Deref for Band {
    type Target = Interval;

    fn deref(&self) -> &Interval {
        &self.range
    }
}

fn trimmed(base: f64, dims: Dims) -> f64 {
    if dims == Dims::LENGTH {
        (base * 1e12).round() / 1e9 * 0.001
    } else {
        base
    }
}

impl Band {
    pub(crate) fn new(range: Interval, nominal: Quantity) -> Result<Self, EvalError> {
        if range.lo().is_finite() && range.hi().is_finite() {
            Ok(Self { range, nominal })
        } else {
            Err(EvalError::Unit(UnitError::NonFiniteValue))
        }
    }

    pub(crate) fn point(nominal: Quantity) -> Result<Self, EvalError> {
        Self::new(Interval::point(nominal.base)?, nominal)
    }

    #[must_use]
    pub const fn nominal(&self) -> Quantity {
        self.nominal
    }

    pub fn min(&self) -> Result<Quantity, EvalError> {
        self.sized(self.range.lo())
    }

    pub fn max(&self) -> Result<Quantity, EvalError> {
        self.sized(self.range.hi())
    }

    fn sized(&self, base: f64) -> Result<Quantity, EvalError> {
        let Quantity { dims, is_affine, .. } = self.nominal;
        Ok(Quantity::new(trimmed(base, dims), dims, is_affine)?)
    }

    pub(crate) fn order(&self, other: &Self) -> Result<Option<Ordering>, EvalError> {
        if self.nominal.dims != other.nominal.dims {
            return Err(EvalError::Unit(UnitError::DimensionMismatch {
                expected: self.nominal.dims,
                actual: other.nominal.dims,
            }));
        }
        let (low, high) = (self.min()?.base, self.max()?.base);
        let (from, upto) = (other.min()?.base, other.max()?.base);
        Ok(if high < from {
            Some(Ordering::Less)
        } else if low > upto {
            Some(Ordering::Greater)
        } else {
            None
        })
    }

    pub(crate) fn never_above(&self, other: &Self) -> Result<bool, EvalError> {
        let _ = self.order(other)?;
        Ok(self.max()?.base <= other.min()?.base)
    }
}

fn no_limits(message: String) -> EvalError {
    EvalError::NoLimits { message }
}

fn written(size: Quantity) -> String {
    let mm = (size.base * 1e9).round() / 1e6;
    format!("{mm} mm")
}

pub(crate) fn fitted_band(size: Quantity, hole: &str, shaft: &str) -> Option<Band> {
    if !shaft.is_empty() || size.dims != Dims::LENGTH {
        return None;
    }
    let (upper, lower) = limits_um(size.base * 1e3, hole)?;
    let end = |off: f64| trimmed(size.base + off * 1e-6, Dims::LENGTH);
    Band::new(Interval::new(end(lower), end(upper)).ok()?, size).ok()
}

fn fitted(size: Quantity, hole: &str, shaft: &str) -> Result<Band, EvalError> {
    let shown = written(size);
    if !shaft.is_empty() {
        return Err(no_limits(format!(
            "`{shown} @ {hole}/{shaft}` is a hole and a shaft, each with its own limits; give the hole `{shown} @ {hole}` and the shaft `{shown} @ {shaft}`"
        )));
    }
    if size.dims != Dims::LENGTH {
        return Err(no_limits(format!("a fit such as `{hole}` belongs to a length")));
    }
    fitted_band(size, hole, shaft).ok_or_else(|| {
        no_limits(format!("ISO 286 gives no limits for `{shown} @ {hole}`; the table here ends at 500 mm"))
    })
}

pub(crate) fn limit(value: &Value, name: &str) -> Result<Option<Value>, EvalError> {
    if !matches!(name, "min" | "max" | "nominal") {
        return Ok(None);
    }
    let band = match value {
        Value::Interval(band) => *band,
        Value::Fitted { size, .. } if name == "nominal" => return Ok(Some(Value::Qty(*size))),
        Value::Fitted { size, hole, shaft } => fitted(*size, hole, shaft)?,
        Value::Qty(_) | Value::Int(_) | Value::Rational { .. } if name == "nominal" => {
            return Ok(Some(value.clone()));
        }
        Value::Qty(_) | Value::Int(_) | Value::Rational { .. } => {
            return Err(no_limits(format!(
                "`.{name}` needs a size with a tolerance or a fit, such as `40 mm +- 0.1 mm` or `40 mm @ H7`; this one has neither"
            )));
        }
        _ => return Ok(None),
    };
    Ok(Some(Value::Qty(match name {
        "min" => band.min()?,
        "max" => band.max()?,
        _ => band.nominal(),
    })))
}
