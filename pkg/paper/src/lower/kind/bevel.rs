use std::f64::consts::FRAC_PI_2;

use super::build::Sizes;
use crate::lower::value::{Value, Wrong};

pub(crate) const KIND: &str = "length or list";
const FORM: &str = "write 2 mm for 45 degrees, [3 mm, 15 deg] for a length and its angle, or [3 mm, 1 mm] for two lengths";

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Bevel {
    pub(crate) along: f64,
    pub(crate) deep: f64,
    pub(crate) angle: Option<f64>,
}

impl Bevel {
    pub(super) const NONE: Self = Self::even(0.0);

    pub(super) const fn even(size: f64) -> Self {
        Self {
            along: size,
            deep: size,
            angle: None,
        }
    }

    #[must_use]
    pub(crate) fn turned(&self) -> Self {
        Self {
            along: self.deep,
            deep: self.along,
            angle: self.angle.map(|angle| FRAC_PI_2 - angle),
        }
    }

    pub(crate) fn reach(&self, turn: f64) -> f64 {
        self.angle.map_or(self.deep, |angle| {
            self.along * angle.sin() / (turn.abs() + angle).sin()
        })
    }
}

#[must_use]
pub(crate) fn bevel(value: &Value) -> Option<Bevel> {
    let length = |value: &Value| {
        let size = value.number()?;
        (size.dims == [6, 0, 0, 0, 0]).then_some(size.base)
    };
    let found = match value {
        Value::Number(size) if size.base.abs() < 1e-12 => Bevel::NONE,
        Value::Number(_) => Bevel::even(length(value)?),
        Value::List(items) => {
            let [first, second] = items.as_slice() else {
                return None;
            };
            let along = length(first)?;
            if let Some(angle) = second.number()?.angle() {
                if !(0.01..FRAC_PI_2 - 0.01).contains(&angle) {
                    return None;
                }
                Bevel {
                    along,
                    deep: along * angle.tan(),
                    angle: Some(angle),
                }
            } else {
                Bevel {
                    along,
                    deep: length(second)?,
                    angle: None,
                }
            }
        }
        _ => return None,
    };
    let known = matches!(value, Value::Number(_));
    let sound = if known {
        found.along >= 0.0
    } else {
        found.along > 1e-9 && found.deep > 1e-9
    };
    sound.then_some(found)
}

pub(super) fn read(name: &str, value: &Value) -> Result<Bevel, Wrong> {
    bevel(value).ok_or_else(|| Wrong::new(format!("`{name}` is not a chamfer: {value}"), FORM))
}

impl Sizes<'_> {
    pub(super) fn bevel(&self, name: &str) -> Result<Bevel, Wrong> {
        let found = self.fields.iter().find(|(known, _)| known == name);
        found.map_or(Ok(Bevel::NONE), |(_, value)| read(name, value))
    }
}
