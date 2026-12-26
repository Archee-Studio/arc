mod geom;
mod lex;
mod parse;
mod surf;
#[cfg(test)]
#[path = "step.test.rs"]
mod tests;

use arc_mesh::Skin;
use arc_solid::V3;
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub use geom::{
    check_step_bounds, clash_with_bodies as clash_step_bodies, preview_glb, project_silhouette_svg,
    to_markdown, transform_bounds,
};
pub use parse::parse_step;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Error)]
pub enum StepError {
    #[error("STEP payload contains binary NUL bytes")]
    BinaryPayload,
    #[error("STEP payload is not valid UTF-8")]
    InvalidUtf8,
    #[error("STEP payload is missing ISO-10303-21 header")]
    MissingHeader,
    #[error("STEP payload is missing DATA section")]
    MissingData,
    #[error("STEP payload contains no 3D geometry")]
    EmptyGeometry,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct StepBounds {
    pub min: [f64; 3],
    pub max: [f64; 3],
}

impl StepBounds {
    #[must_use]
    pub fn size(self) -> [f64; 3] {
        [
            self.max[0] - self.min[0],
            self.max[1] - self.min[1],
            self.max[2] - self.min[2],
        ]
    }

    #[must_use]
    pub fn contains_point(self, p: V3, tol: f64) -> bool {
        p.x >= self.min[0] - tol
            && p.x <= self.max[0] + tol
            && p.y >= self.min[1] - tol
            && p.y <= self.max[1] + tol
            && p.z >= self.min[2] - tol
            && p.z <= self.max[2] + tol
    }

    #[must_use]
    pub fn overlaps(self, other: Self, allowance: f64) -> bool {
        self.min[0] < other.max[0] - allowance
            && self.max[0] > other.min[0] + allowance
            && self.min[1] < other.max[1] - allowance
            && self.max[1] > other.min[1] + allowance
            && self.min[2] < other.max[2] - allowance
            && self.max[2] > other.min[2] + allowance
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum StepFaceKind {
    Plane {
        normal: [f64; 3],
    },
    Cylinder {
        axis: [f64; 3],
        radius: f64,
        diameter: f64,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StepFace {
    pub name: String,
    pub kind: StepFaceKind,
    pub origin: [f64; 3],
    pub points: Vec<[f64; 3]>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct StepHeader {
    pub description: String,
    pub file_name: String,
    pub timestamp: String,
    pub originating_system: String,
    pub preprocessor: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum StepSurfaceKind {
    Plane {
        normal: [f64; 3],
    },
    Cylinder {
        axis: [f64; 3],
        radius: f64,
        diameter: f64,
    },
    Cone {
        axis: [f64; 3],
        radius: f64,
        semi_angle_rad: f64,
    },
    Sphere {
        radius: f64,
    },
    Torus {
        axis: [f64; 3],
        major_radius: f64,
        minor_radius: f64,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StepSurface {
    pub name: String,
    pub kind: StepSurfaceKind,
    pub origin: [f64; 3],
}

#[derive(Clone, Debug, PartialEq)]
pub struct StepRef {
    pub schema: String,
    pub header: StepHeader,
    pub unit_scale_mm: f64,
    pub products: Vec<String>,
    pub solids: Vec<String>,
    pub bounds: StepBounds,
    pub faces: Vec<StepFace>,
    pub surfaces: Vec<StepSurface>,
    pub skin: Skin,
    pub body_bounds: Vec<(String, StepBounds)>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StepClash {
    pub step_part: String,
    pub body_path: String,
    pub overlap_min: [f64; 3],
    pub overlap_max: [f64; 3],
}
