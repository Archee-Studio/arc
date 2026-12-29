use crate::front::provenance::norm_ref::NormRef;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Origin {
    Given(String),
    Measured {
        reading: String,
        instrument: Option<String>,
    },
    Assumed(String),
    Normative(NormRef),
    Derived,
}

impl Origin {
    #[must_use]
    pub const fn is_root(&self) -> bool {
        !matches!(self, Self::Derived)
    }

    #[must_use]
    pub const fn is_assumed(&self) -> bool {
        matches!(self, Self::Assumed(_))
    }

    #[must_use]
    pub const fn norm_ref(&self) -> Option<&NormRef> {
        match self {
            Self::Normative(reference) => Some(reference),
            Self::Given(_) | Self::Measured { .. } | Self::Assumed(_) | Self::Derived => None,
        }
    }
}
