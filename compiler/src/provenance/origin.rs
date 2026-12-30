use crate::provenance::norm_ref::NormRef;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Origin {
    Source(String),
    Normative(NormRef),
    Derived,
}

impl Origin {
    #[must_use]
    pub const fn is_root(&self) -> bool {
        !matches!(self, Self::Derived)
    }

    #[must_use]
    pub const fn norm_ref(&self) -> Option<&NormRef> {
        match self {
            Self::Normative(reference) => Some(reference),
            Self::Source(_) | Self::Derived => None,
        }
    }
}
