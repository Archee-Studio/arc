mod curves;
mod fast;
mod hull;
mod mesh;

use std::f64::consts::{FRAC_PI_2, TAU};

use serde::{Deserialize, Serialize};

use crate::solid::outline::Outline;
use crate::solid::vector::{Box3, V3};

pub(crate) use fast::{Analytic, OrthoAnalytic};
pub(crate) use hull::Hull;
pub(crate) use mesh::ShapeMesh;

const fn default_scale() -> f64 {
    1.0
}

pub type MeshData = (Vec<V3>, Vec<[usize; 3]>, Vec<usize>);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Shape {
    Extrude {
        outline: Outline,
        length: f64,
    },
    Turn {
        outline: Outline,
        sweep: f64,
    },
    Loft {
        sections: Vec<Vec<V3>>,
        #[serde(default = "default_steps")]
        steps: usize,
        #[serde(default)]
        smooth: bool,
    },
    Sweep {
        outline: Outline,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        holes: Vec<Outline>,
        path: Vec<V3>,
        #[serde(default)]
        twist: f64,
        #[serde(default = "default_scale")]
        scale: f64,
    },
    Shell {
        inner: Box<Self>,
        thickness: f64,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        open: Vec<usize>,
    },
}

const fn default_steps() -> usize {
    1
}

fn fan(near: f64, far: f64, sweep: f64) -> ((f64, f64), (f64, f64)) {
    if sweep >= TAU {
        return ((-far, far), (-far, far));
    }
    let quarters = (0..4).map(|turn| f64::from(turn) * FRAC_PI_2);
    let angles = quarters.filter(|angle| *angle < sweep).chain([sweep]);
    let wide = |(low, high): (f64, f64), at: f64| (low.min(at), high.max(at));
    let none = (f64::INFINITY, f64::NEG_INFINITY);
    angles.fold((none, none), |(across, up), angle| {
        let (sin, cos) = angle.sin_cos();
        (
            wide(wide(across, near * cos), far * cos),
            wide(wide(up, near * sin), far * sin),
        )
    })
}

impl Shape {
    #[must_use]
    pub fn outline(&self) -> &Outline {
        match self {
            Self::Extrude { outline, .. }
            | Self::Turn { outline, .. }
            | Self::Sweep { outline, .. } => outline,
            Self::Shell { inner, .. } => inner.outline(),
            Self::Loft { .. } => mesh::empty_outline(),
        }
    }

    #[must_use]
    pub fn contains(&self, p: V3) -> bool {
        match self {
            Self::Extrude { outline, length } => {
                p.x > 0.0 && p.x < *length && outline.contains(p.y, p.z)
            }
            Self::Turn { outline, sweep } => {
                (*sweep >= TAU || p.z.atan2(p.y).rem_euclid(TAU) < *sweep)
                    && outline.contains(p.x, p.y.hypot(p.z))
            }
            Self::Loft { .. } | Self::Sweep { .. } | Self::Shell { .. } => {
                Hull::cached(self).contains(p)
            }
        }
    }

    pub(crate) fn rough_bounds(&self) -> Option<Box3> {
        match self {
            Self::Extrude { outline, length } => {
                let (low, high) = outline.bounds();
                Some(Box3 {
                    low: V3::new(0.0, low.0, low.1),
                    high: V3::new(*length, high.0, high.1),
                })
            }
            Self::Turn { outline, sweep } => {
                let (low, high) = outline.bounds();
                let (across, up) = fan(low.1.max(0.0), high.1, *sweep);
                Some(Box3 {
                    low: V3::new(low.0, across.0, up.0),
                    high: V3::new(high.0, across.1, up.1),
                })
            }
            Self::Loft { sections, .. } => {
                Box3::around(sections.iter().flat_map(|ring| ring.iter().copied()))
            }
            Self::Sweep {
                outline,
                path,
                scale,
                ..
            } => {
                let (low, high) = outline.bounds();
                let rad = low
                    .0
                    .abs()
                    .max(low.1.abs())
                    .max(high.0.abs())
                    .max(high.1.abs())
                    * scale.max(1.0);
                let base = Box3::around(path.iter().copied())?;
                let pad = V3::new(rad, rad, rad);
                Some(Box3 {
                    low: base.low - pad,
                    high: base.high + pad,
                })
            }
            Self::Shell {
                inner, thickness, ..
            } => {
                let base = inner.rough_bounds()?;
                let pad = V3::new(*thickness, *thickness, *thickness);
                Some(Box3 {
                    low: base.low - pad,
                    high: base.high + pad,
                })
            }
        }
    }

    #[must_use]
    pub fn bounds(&self) -> Box3 {
        match self {
            Self::Extrude { .. } | Self::Turn { .. } => self.rough_bounds().unwrap_or(Box3 {
                low: V3::new(0.0, 0.0, 0.0),
                high: V3::new(0.0, 0.0, 0.0),
            }),
            Self::Loft { .. } | Self::Sweep { .. } | Self::Shell { .. } => {
                Hull::cached(self).bounds
            }
        }
    }

    #[must_use]
    pub fn spans(&self, from: V3, way: V3) -> Vec<(f64, f64)> {
        Hull::cached(self).spans(from, way)
    }

    #[must_use]
    pub fn skin_mesh(&self, sag: f64) -> Option<MeshData> {
        let built = ShapeMesh::build(self, Some(sag))?;
        Some((built.points, built.faces, built.on))
    }
}
