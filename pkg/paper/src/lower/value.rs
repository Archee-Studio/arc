mod fmt;

use std::hash::{Hash, Hasher};

use serde::{Deserialize, Serialize};

use super::unit::{DIM_STEP, Dims, describe};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Quantity {
    pub(crate) base: f64,
    pub(crate) dims: Dims,
    pub(crate) unit: Option<String>,
    pub(crate) fit: Option<String>,
    pub(crate) worked: bool,
}

#[derive(Clone, Debug, PartialEq, Hash, Deserialize)]
pub(crate) enum Value {
    Number(Quantity),
    Text(String),
    Flag(bool),
    List(Vec<Self>),
    Record(Vec<(String, Self)>),
}

const TORQUE_DIMS: Dims = [12, 6, -12, 0, 0];
const ENERGY_DIMS: Dims = [12, 6, -12, 0, 6];

pub(crate) fn alike(a: Dims, b: Dims) -> bool {
    let ([a0, a1, a2, a3, a4], [b0, b1, b2, b3, b4]) = (a, b);
    if (a == TORQUE_DIMS && b == ENERGY_DIMS) || (a == ENERGY_DIMS && b == TORQUE_DIMS) {
        return false;
    }
    (a0, a1, a2, a3) == (b0, b1, b2, b3) && (a4 == b4 || (a0, a1, a2, a3) != (0, 0, 0, 0))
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
    pub(crate) const fn plain(base: f64) -> Self {
        Self {
            base,
            dims: [0; 5],
            unit: None,
            fit: None,
            worked: true,
        }
    }

    #[must_use]
    pub(crate) fn length(base: f64) -> Self {
        Self {
            base,
            dims: [DIM_STEP, 0, 0, 0, 0],
            unit: Some("mm".to_owned()),
            fit: None,
            worked: true,
        }
    }

    #[must_use]
    pub(crate) fn turn(base: f64) -> Self {
        Self {
            dims: [0, 0, 0, 0, DIM_STEP],
            unit: Some("deg".to_owned()),
            ..Self::plain(base)
        }
    }

    #[must_use]
    pub(crate) fn angle(&self) -> Option<f64> {
        (self.dims == [0, 0, 0, 0, DIM_STEP]).then_some(self.base)
    }
}

impl Value {
    #[must_use]
    pub(crate) fn what(&self) -> String {
        match self {
            Self::Number(quantity) => describe(quantity.dims),
            Self::Text(_) => "text".to_owned(),
            Self::Flag(_) => "flag".to_owned(),
            Self::List(_) => "list".to_owned(),
            Self::Record(_) => "record".to_owned(),
        }
    }

    #[must_use]
    pub(crate) const fn number(&self) -> Option<&Quantity> {
        match self {
            Self::Number(quantity) => Some(quantity),
            _ => None,
        }
    }

    #[must_use]
    pub(crate) fn field(&self, name: &str) -> Option<&Self> {
        match self {
            Self::Record(fields) => fields
                .iter()
                .find(|(known, _)| known == name)
                .map(|(_, value)| value),
            _ => None,
        }
    }

    #[must_use]
    pub(crate) fn text(&self) -> Option<&str> {
        match self {
            Self::Text(text) => Some(text),
            _ => None,
        }
    }

    #[must_use]
    pub(crate) const fn flag(&self) -> Option<bool> {
        match self {
            Self::Flag(flag) => Some(*flag),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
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
