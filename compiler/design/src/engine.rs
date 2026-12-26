use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value as Json;

use crate::model::{Design, Node};
use crate::value::{Quantity, Value};
use crate::word::Word;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Sign {
    #[serde(rename = "<=")]
    Most,
    #[serde(rename = ">=")]
    Least,
}

impl Sign {
    #[must_use]
    pub const fn shown(self) -> &'static str {
        match self {
            Self::Most => "<=",
            Self::Least => ">=",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Finding {
    pub path: String,
    pub check: String,
    pub say: String,
    pub value: f64,
    pub sign: Sign,
    pub limit: f64,
    pub unit: &'static str,
    pub pass: bool,
}

impl Finding {
    #[must_use]
    pub fn most(path: &str, check: &str, value: f64, limit: f64, unit: &'static str) -> Self {
        Self {
            path: path.to_owned(),
            check: check.to_owned(),
            say: String::new(),
            value,
            sign: Sign::Most,
            limit,
            unit,
            pass: value <= limit,
        }
    }

    #[must_use]
    pub fn say(self, say: impl Into<String>) -> Self {
        Self {
            say: say.into(),
            ..self
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Answer {
    pub findings: Vec<Finding>,
    pub skipped: Vec<String>,
}

impl Answer {
    #[must_use]
    pub fn pass(&self) -> bool {
        self.findings.iter().all(|finding| finding.pass)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Fault {
    pub path: String,
    pub message: String,
    pub fix: String,
}

#[derive(Clone, Copy, Debug)]
pub struct Engine {
    pub name: &'static str,
    pub hint: &'static str,
    pub words: &'static [Word],
    pub check: fn(&Design) -> Result<Answer, Fault>,
}

impl Engine {
    #[must_use]
    pub fn asked(&self, design: &Design) -> bool {
        design
            .root
            .walk()
            .any(|node| matches!(node.fact(self.hint), Some(Value::Record(_))))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scale {
    Metres,
    Millimetres,
}

impl Scale {
    fn size(self, quantity: &Quantity) -> f64 {
        let [length, mass, time, heat, angle] = quantity.dims;
        match self {
            Self::Metres if length != 0 => {
                let power = f64::from(length) / f64::from(arc_syntax::DIM_STEP);
                quantity.base / 1e3_f64.powf(power)
            }
            Self::Millimetres if angle != 0 && [length, mass, time, heat] == [0; 4] => {
                quantity.base.to_degrees()
            }
            Self::Metres | Self::Millimetres => quantity.base,
        }
    }
}

fn number(size: f64) -> Json {
    if size.fract() == 0.0
        && let Ok(whole) = format!("{size:.0}").parse::<i64>()
    {
        return Json::from(whole);
    }
    serde_json::Number::from_f64(size).map_or(Json::Null, Json::Number)
}

const ENDINGS: [(&str, &str); 19] = [
    ("_W_m2K", "W/m^2/K"),
    ("_J_kgK", "J/kg/K"),
    ("_W_mK", "W/m/K"),
    ("_kg_m3", "kg/m^3"),
    ("_kg_s", "kg/s"),
    ("_m3_s", "m^3/s"),
    ("_Pa_s", "Pa*s"),
    ("_K_W", "K/W"),
    ("_m_s", "m/s"),
    ("_m2", "m^2"),
    ("_Nm", "Nm"),
    ("_Pa", "Pa"),
    ("_mm", "mm"),
    ("_deg", "deg"),
    ("_N", "N"),
    ("_W", "W"),
    ("_C", "K"),
    ("_K", "K"),
    ("_m", "m"),
];

fn json(value: &Value, scale: Scale, name: &str) -> Result<Json, String> {
    Ok(match value {
        Value::Number(quantity) => {
            let wanted = ENDINGS.iter().find(|(ending, _)| name.ends_with(ending));
            let unit = wanted.and_then(|(_, text)| arc_syntax::unit(text));
            if let Some(unit) = unit.filter(|unit| unit.dims != quantity.dims)
                && quantity.dims != [0; 5]
            {
                return Err(format!(
                    "`{name}` takes {}, not {}",
                    arc_syntax::describe(unit.dims),
                    arc_syntax::describe(quantity.dims)
                ));
            }
            let mut raw = scale.size(quantity);
            if name.ends_with("_C") && quantity.dims[3] != 0 {
                raw -= 273.15;
            }
            number(raw)
        }
        Value::Text(text) => Json::String(text.clone()),
        Value::Flag(flag) => Json::Bool(*flag),
        Value::List(items) => items
            .iter()
            .map(|item| json(item, scale, name))
            .collect::<Result<_, _>>()?,
        Value::Record(fields) => fields
            .iter()
            .map(|(name, item)| Ok((name.clone(), json(item, scale, name)?)))
            .collect::<Result<_, String>>()?,
        Value::Thing { path, .. } => Json::String(path.clone()),
    })
}

pub fn read<T: DeserializeOwned>(value: &Value, scale: Scale) -> Result<T, String> {
    serde_json::from_value(json(value, scale, "")?).map_err(|error| error.to_string())
}

impl Node {
    pub fn record<T: DeserializeOwned>(&self, hint: &str, scale: Scale) -> Result<T, Fault> {
        let value = self.fact(hint).ok_or_else(|| format!("no {hint} record"));
        value
            .and_then(|value| read(value, scale))
            .map_err(|error| Fault {
                path: self.path.clone(),
                message: format!("the {hint} record does not read: {error}"),
                fix: format!(
                    "correct that field; `arc --skill` names an example of a {hint} record"
                ),
            })
    }
}

#[cfg(test)]
#[path = "engine.test.rs"]
mod tests;
