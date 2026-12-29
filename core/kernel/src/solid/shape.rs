mod curves;
mod fast;
mod hull;

use std::f64::consts::TAU;

use serde::{Deserialize, Serialize};

use crate::solid::outline::Outline;
use crate::solid::vector::{Box3, V3};

pub(crate) use fast::{Analytic, OrthoAnalytic};
pub(crate) use hull::Hull;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Shape {
    Extrude { outline: Outline, length: f64 },
    Turn { outline: Outline, sweep: f64 },
}

impl Shape {
    #[must_use]
    pub const fn outline(&self) -> &Outline {
        match self {
            Self::Extrude { outline, .. } | Self::Turn { outline, .. } => outline,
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
        }
    }

    #[must_use]
    pub fn bounds(&self) -> Box3 {
        let (low, high) = self.outline().bounds();
        match self {
            Self::Extrude { length, .. } => Box3 {
                low: V3::new(0.0, low.0, low.1),
                high: V3::new(*length, high.0, high.1),
            },
            Self::Turn { .. } => Box3 {
                low: V3::new(low.0, -high.1, -high.1),
                high: V3::new(high.0, high.1, high.1),
            },
        }
    }

    #[must_use]
    pub fn spans(&self, from: V3, way: V3) -> Vec<(f64, f64)> {
        Hull::cached(self).spans(from, way)
    }
}
