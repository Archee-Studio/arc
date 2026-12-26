use std::fmt;

use crate::part::FaceId;

pub(crate) const TOLERANCE: f64 = 1e-9;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RuleId {
    WallThickness,
    InternalFillet,
    HoleDepthRatio,
    DraftAngle,
    Undercut,
    SheetBendRadius,
}

impl RuleId {
    pub const ALL: [Self; 6] = [
        Self::WallThickness,
        Self::InternalFillet,
        Self::HoleDepthRatio,
        Self::DraftAngle,
        Self::Undercut,
        Self::SheetBendRadius,
    ];

    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::WallThickness => "min_wall",
            Self::InternalFillet => "min_inside_radius",
            Self::HoleDepthRatio => "depth_ratio",
            Self::DraftAngle => "draft",
            Self::Undercut => "undercut",
            Self::SheetBendRadius => "bend_radius",
        }
    }
}

impl fmt::Display for RuleId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.id())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Severity {
    Error,
    Warning,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Status {
    Pass,
    Fail,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Unit {
    Millimetre,
    Degree,
    SquareMillimetre,
    Ratio,
}

impl Unit {
    #[must_use]
    pub const fn symbol(self) -> &'static str {
        match self {
            Self::Millimetre => "mm",
            Self::Degree => "deg",
            Self::SquareMillimetre => "mm2",
            Self::Ratio => "1",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Limit {
    AtLeast(f64),
    AtMost(f64),
}

impl Limit {
    #[must_use]
    pub const fn value(self) -> f64 {
        match self {
            Self::AtLeast(value) | Self::AtMost(value) => value,
        }
    }

    #[must_use]
    pub fn passes(self, measured: f64) -> bool {
        match self {
            Self::AtLeast(minimum) => measured + TOLERANCE >= minimum,
            Self::AtMost(maximum) => measured <= maximum + TOLERANCE,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Location {
    pub faces: Vec<FaceId>,
    pub features: Vec<String>,
}

impl Location {
    #[must_use]
    pub fn face(face: FaceId) -> Self {
        Self::faces([face])
    }

    #[must_use]
    pub fn faces(faces: impl IntoIterator<Item = FaceId>) -> Self {
        let mut faces: Vec<FaceId> = faces.into_iter().collect();
        faces.sort_unstable();
        faces.dedup();
        Self {
            faces,
            features: Vec::new(),
        }
    }

    #[must_use]
    pub fn features(features: impl IntoIterator<Item = String>) -> Self {
        let mut features: Vec<String> = features.into_iter().collect();
        features.sort_unstable();
        features.dedup();
        Self {
            faces: Vec::new(),
            features,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Finding {
    pub rule: RuleId,
    pub severity: Severity,
    pub status: Status,
    pub location: Location,
    pub measured: f64,
    pub limit: Limit,
    pub unit: Unit,
    pub detail: String,
}

impl Finding {
    pub(crate) fn new(
        rule: RuleId,
        severity: Severity,
        location: Location,
        measured: f64,
        limit: Limit,
        unit: Unit,
        detail: String,
    ) -> Self {
        let status = if limit.passes(measured) {
            Status::Pass
        } else {
            Status::Fail
        };
        Self {
            rule,
            severity,
            status,
            location,
            measured,
            limit,
            unit,
            detail,
        }
    }

    #[must_use]
    pub fn passed(&self) -> bool {
        self.status == Status::Pass
    }
}
