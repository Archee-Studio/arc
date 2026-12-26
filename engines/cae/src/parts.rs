use std::fmt;

use serde::{Deserialize, Serialize};
use thiserror::Error;

mod case;
mod model;

pub use case::{LoadCase, NodalLoad, Prescribed, Support};
pub use model::{
    BeamTheory, ElementKind, Frame, Material, Member, Node, Profile, Section, SectionProperties,
};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Id(String);

#[derive(Debug, Error, PartialEq, Eq)]
pub enum IdError {
    #[error("an id is empty")]
    Empty,
    #[error("an id starts with {first:?}; it must start with a letter")]
    First { first: char },
    #[error("an id holds {0:?}; only letters, digits and `_` are allowed")]
    Character(char),
    #[error("an id is {len} bytes; the limit is 40")]
    TooLong { len: usize },
}

impl Id {
    pub const MAX: usize = 40;

    pub fn parse(text: &str) -> Result<Self, IdError> {
        let mut chars = text.chars();
        let first = chars.next().ok_or(IdError::Empty)?;
        if !first.is_ascii_alphabetic() {
            return Err(IdError::First { first });
        }
        if text.len() > Self::MAX {
            return Err(IdError::TooLong { len: text.len() });
        }
        if let Some(bad) = chars.find(|c| !(c.is_ascii_alphanumeric() || *c == '_')) {
            return Err(IdError::Character(bad));
        }
        Ok(Self(text.to_owned()))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Id {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl TryFrom<String> for Id {
    type Error = IdError;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        Self::parse(&text)
    }
}

impl From<Id> for String {
    fn from(id: Id) -> Self {
        id.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Dof {
    Ux,
    Uy,
    Uz,
    Rx,
    Ry,
    Rz,
}

impl Dof {
    pub const ALL: [Self; 6] = [Self::Ux, Self::Uy, Self::Uz, Self::Rx, Self::Ry, Self::Rz];

    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            Self::Ux => 0,
            Self::Uy => 1,
            Self::Uz => 2,
            Self::Rx => 3,
            Self::Ry => 4,
            Self::Rz => 5,
        }
    }

    #[must_use]
    pub fn from_index(index: usize) -> Option<Self> {
        Self::ALL.get(index).copied()
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ux => "ux",
            Self::Uy => "uy",
            Self::Uz => "uz",
            Self::Rx => "rx",
            Self::Ry => "ry",
            Self::Rz => "rz",
        }
    }

    #[must_use]
    pub const fn rotational(self) -> bool {
        matches!(self, Self::Rx | Self::Ry | Self::Rz)
    }
}

#[derive(Debug, Error)]
pub enum PartError {
    #[error("invalid id {id:?}: {source}")]
    Id {
        id: String,
        #[source]
        source: IdError,
    },
    #[error("{part} field {field}: {reason}")]
    Invalid {
        part: &'static str,
        field: &'static str,
        reason: String,
    },
}

pub(crate) fn finite(
    value: f64,
    part: &'static str,
    field: &'static str,
) -> Result<f64, PartError> {
    if value.is_finite() {
        Ok(value)
    } else {
        Err(PartError::Invalid {
            part,
            field,
            reason: format!("{value} is not a finite number"),
        })
    }
}

pub(crate) fn positive(
    value: f64,
    part: &'static str,
    field: &'static str,
) -> Result<f64, PartError> {
    let value = finite(value, part, field)?;
    if value > 0.0 {
        Ok(value)
    } else {
        Err(PartError::Invalid {
            part,
            field,
            reason: format!("{value} is not positive"),
        })
    }
}
