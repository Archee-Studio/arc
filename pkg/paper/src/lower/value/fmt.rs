use std::fmt;

use serde::Serialize;

use super::{ENERGY_DIMS, Quantity, TORQUE_DIMS, Value, alike};
use crate::lower::unit::{Dims, describe, unit};

const HOUR_DIMS: Dims = [0, 0, 6, 0, 0];
const HOUR_FACTOR: f64 = 3600.0;
const POWER_DIMS: Dims = [12, 6, -18, 0, 0];
const LONG: f64 = 7200.0;

const SHOWN_UNITS: [(&str, Dims, f64); 15] = [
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
    ("mps", [6, 0, -6, 0, 0], 1e3),
    ("mm^3", [18, 0, 0, 0, 0], 1.0),
    ("N/mm", [0, 6, -12, 0, 0], 1e3),
    ("kg/m", [-6, 6, 0, 0, 0], 1e-3),
];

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

impl Quantity {
    #[must_use]
    pub(crate) fn shown(&self) -> (String, String) {
        if let Some(named) = self
            .unit
            .as_deref()
            .and_then(unit)
            .filter(|found| found.dims == self.dims)
        {
            return (trim(named.unscale(self.base)), named.name);
        }
        if self.dims == HOUR_DIMS && self.base.abs() >= LONG {
            return (trim(self.base / HOUR_FACTOR), "h".to_owned());
        }
        if let Some((name, _, factor)) = SHOWN_UNITS
            .iter()
            .find(|(_, dims, _)| *dims == self.dims)
            .or_else(|| {
                SHOWN_UNITS.iter().find(|(_, dims, _)| {
                    let [_, _, _, _, angle] = *dims;
                    angle == 0 && alike(*dims, self.dims)
                })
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

impl fmt::Display for Quantity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (number, unit_name) = self.shown();
        f.write_str(&number)?;
        for tail in [unit_name.as_str(), self.fit.as_deref().unwrap_or("")] {
            if !tail.is_empty() {
                write!(f, " {tail}")?;
            }
        }
        Ok(())
    }
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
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

impl Serialize for Value {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Number(quantity) => {
                let (number, unit_name) = quantity.shown();
                Shown {
                    value: number.parse().unwrap_or(quantity.base),
                    unit: &unit_name,
                    fit: quantity.fit.as_deref(),
                }
                .serialize(serializer)
            }
            Self::Text(text) => serializer.serialize_str(text),
            Self::Flag(flag) => serializer.serialize_bool(*flag),
            Self::List(items) => serializer.collect_seq(items),
            Self::Record(fields) => serializer.collect_map(fields.iter().map(|(k, v)| (k, v))),
        }
    }
}
