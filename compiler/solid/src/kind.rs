use serde::{Deserialize, Serialize};

use crate::curve::Curve;
use crate::vector::Pose;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FeatureKind {
    #[default]
    Plain,
    Chamfer,
    Fillet,
    Round,
    Thread,
    Knurl,
    Draft,
    Blend,
}

impl FeatureKind {
    #[must_use]
    pub const fn is_plain(&self) -> bool {
        matches!(self, Self::Plain)
    }
}

#[must_use]
pub fn compact_kinds(kinds: Vec<FeatureKind>) -> Vec<FeatureKind> {
    if kinds.iter().all(FeatureKind::is_plain) {
        Vec::new()
    } else {
        kinds
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TaggedCurve {
    pub curve: Curve,
    pub kind: FeatureKind,
}

impl TaggedCurve {
    #[must_use]
    pub fn moved(&self, pose: &Pose) -> Self {
        Self {
            curve: self.curve.moved(pose),
            kind: self.kind,
        }
    }
}

#[cfg(test)]
#[path = "kind.test.rs"]
mod tests;
