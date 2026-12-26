use std::fmt;

use arc_solid::{Body, Box3, V3, overlap};
use serde::{Deserialize, Serialize};

pub const ESCAPE_MARGIN_MM: f64 = 0.5;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Axis {
    PosX,
    NegX,
    PosY,
    NegY,
    PosZ,
    NegZ,
}

impl Axis {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::PosX => "+X",
            Self::NegX => "-X",
            Self::PosY => "+Y",
            Self::NegY => "-Y",
            Self::PosZ => "+Z",
            Self::NegZ => "-Z",
        }
    }

    #[must_use]
    pub const fn unit(self) -> V3 {
        match self {
            Self::PosX => V3::new(1.0, 0.0, 0.0),
            Self::NegX => V3::new(-1.0, 0.0, 0.0),
            Self::PosY => V3::new(0.0, 1.0, 0.0),
            Self::NegY => V3::new(0.0, -1.0, 0.0),
            Self::PosZ => V3::new(0.0, 0.0, 1.0),
            Self::NegZ => V3::new(0.0, 0.0, -1.0),
        }
    }

    #[must_use]
    pub const fn sign(self) -> f64 {
        match self {
            Self::PosX | Self::PosY | Self::PosZ => 1.0,
            Self::NegX | Self::NegY | Self::NegZ => -1.0,
        }
    }
}

impl fmt::Display for Axis {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Escape {
    pub axis: Axis,
    pub depth_mm: f64,
    pub delta_mm: f64,
}

fn finite_box(area: &Box3) -> bool {
    area.low.x.is_finite()
        && area.low.y.is_finite()
        && area.low.z.is_finite()
        && area.high.x.is_finite()
        && area.high.y.is_finite()
        && area.high.z.is_finite()
        && area.low.x <= area.high.x
        && area.low.y <= area.high.y
        && area.low.z <= area.high.z
}

fn shift_box(area: &Box3, offset: V3) -> Box3 {
    Box3 {
        low: area.low + offset,
        high: area.high + offset,
    }
}

impl Escape {
    #[must_use]
    pub fn from_boxes(a: &Box3, b: &Box3) -> Option<Self> {
        Self::from_boxes_with_margin(a, b, ESCAPE_MARGIN_MM)
    }

    #[must_use]
    pub fn from_boxes_with_margin(a: &Box3, b: &Box3, margin_mm: f64) -> Option<Self> {
        if !finite_box(a) || !finite_box(b) || !margin_mm.is_finite() || margin_mm < 0.0 {
            return None;
        }
        let pos_x = b.high.x - a.low.x;
        let neg_x = a.high.x - b.low.x;
        let pos_y = b.high.y - a.low.y;
        let neg_y = a.high.y - b.low.y;
        let pos_z = b.high.z - a.low.z;
        let neg_z = a.high.z - b.low.z;
        if pos_x <= 0.0
            || neg_x <= 0.0
            || pos_y <= 0.0
            || neg_y <= 0.0
            || pos_z <= 0.0
            || neg_z <= 0.0
        {
            return None;
        }
        let mut best = (Axis::PosX, pos_x);
        for candidate in [
            (Axis::NegX, neg_x),
            (Axis::PosY, pos_y),
            (Axis::NegY, neg_y),
            (Axis::PosZ, pos_z),
            (Axis::NegZ, neg_z),
        ] {
            if candidate.1 < best.1 {
                best = candidate;
            }
        }
        Some(Self {
            axis: best.0,
            depth_mm: best.1,
            delta_mm: best.1 + margin_mm,
        })
    }

    #[must_use]
    pub fn from_bodies(a: &Body, b: &Body) -> Option<Self> {
        Self::from_bodies_with_margin(a, b, ESCAPE_MARGIN_MM)
    }

    #[must_use]
    pub fn from_bodies_with_margin(a: &Body, b: &Body, margin_mm: f64) -> Option<Self> {
        let ab = a.bounds()?;
        let bb = b.bounds()?;
        let escape = Self::from_boxes_with_margin(&ab, &bb, margin_mm)?;
        overlap(a, b, 0.0)?;
        Some(escape)
    }

    #[must_use]
    pub fn min_vector(self) -> V3 {
        self.axis.unit() * self.depth_mm
    }

    #[must_use]
    pub fn vector(self) -> V3 {
        self.axis.unit() * self.delta_mm
    }

    #[must_use]
    pub fn translate_exact(self, area: &Box3) -> Box3 {
        shift_box(area, self.min_vector())
    }

    #[must_use]
    pub fn translate(self, area: &Box3) -> Box3 {
        shift_box(area, self.vector())
    }

    #[must_use]
    pub fn hint(self, part: &str) -> String {
        format!(
            "move {part} by +{:.1} mm along {} (depth {:.1} mm)",
            self.delta_mm,
            self.axis.label(),
            self.depth_mm
        )
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Clash {
    pub a: String,
    pub b: String,
    pub at: [f64; 3],
    pub escape: Option<Escape>,
}

impl Clash {
    #[must_use]
    pub fn between_boxes(
        a: impl Into<String>,
        a_box: &Box3,
        b: impl Into<String>,
        b_box: &Box3,
    ) -> Option<Self> {
        Self::between_boxes_with_margin(a, a_box, b, b_box, ESCAPE_MARGIN_MM)
    }

    #[must_use]
    pub fn between_boxes_with_margin(
        a: impl Into<String>,
        a_box: &Box3,
        b: impl Into<String>,
        b_box: &Box3,
        margin_mm: f64,
    ) -> Option<Self> {
        let escape = Escape::from_boxes_with_margin(a_box, b_box, margin_mm)?;
        let shared = a_box.overlap(b_box, 0.0)?;
        let mid = shared.low.mix(shared.high, 0.5);
        Some(Self {
            a: a.into(),
            b: b.into(),
            at: [mid.x, mid.y, mid.z],
            escape: Some(escape),
        })
    }

    #[must_use]
    pub fn from_bodies(a: &Body, b: &Body) -> Option<Self> {
        Self::from_bodies_with_margin(a, b, ESCAPE_MARGIN_MM)
    }

    #[must_use]
    pub fn from_bodies_with_margin(a: &Body, b: &Body, margin_mm: f64) -> Option<Self> {
        let ab = a.bounds()?;
        let bb = b.bounds()?;
        let escape = Escape::from_boxes_with_margin(&ab, &bb, margin_mm)?;
        let hit = overlap(a, b, 0.0)?;
        Some(Self {
            a: a.path.clone(),
            b: b.path.clone(),
            at: [hit.x, hit.y, hit.z],
            escape: Some(escape),
        })
    }

    #[must_use]
    pub fn fix_hint(&self) -> String {
        self.escape.map_or_else(
            || "move or resize one".to_owned(),
            |escape| escape.hint(&self.a),
        )
    }
}
