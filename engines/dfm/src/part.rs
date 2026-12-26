use crate::error::{AnalyzeError, finite};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FaceId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Wall {
    pub face_a: FaceId,
    pub face_b: FaceId,
    pub thickness_mm: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InternalEdge {
    pub face: FaceId,
    pub radius_mm: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Hole {
    pub feature: String,
    pub diameter_mm: f64,
    pub depth_mm: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DraftFace {
    pub face: FaceId,
    pub angle_deg: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UndercutFace {
    pub face: FaceId,
    pub area_mm2: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Bend {
    pub feature: String,
    pub inside_radius_mm: f64,
    pub thickness_mm: f64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Part {
    pub name: String,
    pub walls: Vec<Wall>,
    pub internal_edges: Vec<InternalEdge>,
    pub holes: Vec<Hole>,
    pub draft_faces: Vec<DraftFace>,
    pub undercut_faces: Vec<UndercutFace>,
    pub bends: Vec<Bend>,
}

impl Part {
    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            ..Self::default()
        }
    }

    pub fn validate(&self) -> Result<(), AnalyzeError> {
        for wall in &self.walls {
            finite(wall.thickness_mm, "a wall thickness")?;
        }
        for edge in &self.internal_edges {
            finite(edge.radius_mm, "an inside radius")?;
        }
        for hole in &self.holes {
            finite(hole.diameter_mm, "a hole diameter")?;
            finite(hole.depth_mm, "a hole depth")?;
        }
        for face in &self.draft_faces {
            finite(face.angle_deg, "a draft angle")?;
        }
        for face in &self.undercut_faces {
            finite(face.area_mm2, "an undercut area")?;
        }
        for bend in &self.bends {
            finite(bend.inside_radius_mm, "a bend inside radius")?;
            finite(bend.thickness_mm, "a bend thickness")?;
        }
        Ok(())
    }
}
