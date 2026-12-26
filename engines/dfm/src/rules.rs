use crate::error::AnalyzeError;
use crate::finding::{Finding, Limit, Location, RuleId, Severity, TOLERANCE, Unit};
use crate::part::Part;

pub trait Rule {
    fn id(&self) -> RuleId;

    fn severity(&self) -> Severity;

    fn evaluate(&self, part: &Part) -> Result<Option<Finding>, AnalyzeError>;
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WallThickness {
    pub minimum_mm: f64,
}

impl WallThickness {
    #[must_use]
    pub const fn new(minimum_mm: f64) -> Self {
        Self { minimum_mm }
    }
}

impl Rule for WallThickness {
    fn id(&self) -> RuleId {
        RuleId::WallThickness
    }

    fn severity(&self) -> Severity {
        Severity::Error
    }

    fn evaluate(&self, part: &Part) -> Result<Option<Finding>, AnalyzeError> {
        let Some(thinnest) = part
            .walls
            .iter()
            .map(|wall| wall.thickness_mm)
            .reduce(f64::min)
        else {
            return Ok(None);
        };
        let faces = part
            .walls
            .iter()
            .filter(|wall| (wall.thickness_mm - thinnest).abs() <= TOLERANCE)
            .flat_map(|wall| [wall.face_a, wall.face_b]);
        Ok(Some(Finding::new(
            self.id(),
            self.severity(),
            Location::faces(faces),
            thinnest,
            Limit::AtLeast(self.minimum_mm),
            Unit::Millimetre,
            format!("thinnest of {} measured walls", part.walls.len()),
        )))
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InternalFillet {
    pub minimum_mm: f64,
}

impl InternalFillet {
    #[must_use]
    pub const fn new(minimum_mm: f64) -> Self {
        Self { minimum_mm }
    }
}

impl Rule for InternalFillet {
    fn id(&self) -> RuleId {
        RuleId::InternalFillet
    }

    fn severity(&self) -> Severity {
        Severity::Warning
    }

    fn evaluate(&self, part: &Part) -> Result<Option<Finding>, AnalyzeError> {
        let Some(smallest) = part
            .internal_edges
            .iter()
            .map(|edge| edge.radius_mm)
            .reduce(f64::min)
        else {
            return Ok(None);
        };
        let faces = part
            .internal_edges
            .iter()
            .filter(|edge| (edge.radius_mm - smallest).abs() <= TOLERANCE)
            .map(|edge| edge.face);
        Ok(Some(Finding::new(
            self.id(),
            self.severity(),
            Location::faces(faces),
            smallest,
            Limit::AtLeast(self.minimum_mm),
            Unit::Millimetre,
            format!("smallest of {} inside corners", part.internal_edges.len()),
        )))
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HoleDepthRatio {
    pub maximum: f64,
}

impl HoleDepthRatio {
    #[must_use]
    pub const fn new(maximum: f64) -> Self {
        Self { maximum }
    }
}

impl Rule for HoleDepthRatio {
    fn id(&self) -> RuleId {
        RuleId::HoleDepthRatio
    }

    fn severity(&self) -> Severity {
        Severity::Error
    }

    fn evaluate(&self, part: &Part) -> Result<Option<Finding>, AnalyzeError> {
        let mut worst: Option<(&str, f64)> = None;
        for hole in &part.holes {
            if hole.diameter_mm <= 0.0 || !hole.diameter_mm.is_finite() {
                return Err(AnalyzeError::HoleDiameter {
                    feature: hole.feature.clone(),
                    diameter_mm: hole.diameter_mm,
                });
            }
            let ratio = hole.depth_mm / hole.diameter_mm;
            if worst.is_none_or(|(_, deepest)| ratio > deepest) {
                worst = Some((hole.feature.as_str(), ratio));
            }
        }
        let Some((feature, ratio)) = worst else {
            return Ok(None);
        };
        Ok(Some(Finding::new(
            self.id(),
            self.severity(),
            Location::features([feature.to_owned()]),
            ratio,
            Limit::AtMost(self.maximum),
            Unit::Ratio,
            format!("deepest of {} holes", part.holes.len()),
        )))
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DraftAngle {
    pub minimum_deg: f64,
}

impl DraftAngle {
    #[must_use]
    pub const fn new(minimum_deg: f64) -> Self {
        Self { minimum_deg }
    }
}

impl Rule for DraftAngle {
    fn id(&self) -> RuleId {
        RuleId::DraftAngle
    }

    fn severity(&self) -> Severity {
        Severity::Warning
    }

    fn evaluate(&self, part: &Part) -> Result<Option<Finding>, AnalyzeError> {
        let Some(least) = part
            .draft_faces
            .iter()
            .map(|face| face.angle_deg)
            .reduce(f64::min)
        else {
            return Ok(None);
        };
        let faces = part
            .draft_faces
            .iter()
            .filter(|face| (face.angle_deg - least).abs() <= TOLERANCE)
            .map(|face| face.face);
        Ok(Some(Finding::new(
            self.id(),
            self.severity(),
            Location::faces(faces),
            least,
            Limit::AtLeast(self.minimum_deg),
            Unit::Degree,
            format!("least drafted of {} faces", part.draft_faces.len()),
        )))
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Undercut {
    pub maximum_mm2: f64,
}

impl Undercut {
    #[must_use]
    pub const fn new(maximum_mm2: f64) -> Self {
        Self { maximum_mm2 }
    }
}

impl Rule for Undercut {
    fn id(&self) -> RuleId {
        RuleId::Undercut
    }

    fn severity(&self) -> Severity {
        Severity::Error
    }

    fn evaluate(&self, part: &Part) -> Result<Option<Finding>, AnalyzeError> {
        if part.undercut_faces.is_empty() {
            return Ok(None);
        }
        let total: f64 = part.undercut_faces.iter().map(|face| face.area_mm2).sum();
        let faces = part
            .undercut_faces
            .iter()
            .filter(|face| face.area_mm2 > 0.0)
            .map(|face| face.face);
        Ok(Some(Finding::new(
            self.id(),
            self.severity(),
            Location::faces(faces),
            total,
            Limit::AtMost(self.maximum_mm2),
            Unit::SquareMillimetre,
            format!("{} faces the pull cannot reach", part.undercut_faces.len()),
        )))
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SheetBendRadius {
    pub minimum_ratio: f64,
}

impl SheetBendRadius {
    #[must_use]
    pub const fn new(minimum_ratio: f64) -> Self {
        Self { minimum_ratio }
    }
}

impl Rule for SheetBendRadius {
    fn id(&self) -> RuleId {
        RuleId::SheetBendRadius
    }

    fn severity(&self) -> Severity {
        Severity::Warning
    }

    fn evaluate(&self, part: &Part) -> Result<Option<Finding>, AnalyzeError> {
        let mut tightest: Option<(&str, f64)> = None;
        for bend in &part.bends {
            if bend.thickness_mm <= 0.0 || !bend.thickness_mm.is_finite() {
                return Err(AnalyzeError::BendThickness {
                    feature: bend.feature.clone(),
                    thickness_mm: bend.thickness_mm,
                });
            }
            let ratio = bend.inside_radius_mm / bend.thickness_mm;
            if tightest.is_none_or(|(_, smallest)| ratio < smallest) {
                tightest = Some((bend.feature.as_str(), ratio));
            }
        }
        let Some((feature, ratio)) = tightest else {
            return Ok(None);
        };
        Ok(Some(Finding::new(
            self.id(),
            self.severity(),
            Location::features([feature.to_owned()]),
            ratio,
            Limit::AtLeast(self.minimum_ratio),
            Unit::Ratio,
            format!("tightest of {} bends", part.bends.len()),
        )))
    }
}

#[cfg(test)]
#[path = "rules.test.rs"]
mod tests;
