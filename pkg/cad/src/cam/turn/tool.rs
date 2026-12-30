use crate::cam::error::CamError;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Holder {
    Outside,
    Bar { shank_mm: f64, least_bore_mm: f64, overhang_ratio: f64 },
    Groove { width_mm: f64, reach_mm: f64 },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TurnTool {
    pub number: u16,
    pub name: &'static str,
    pub holder: Holder,
    pub nose_mm: f64,
    pub lead_deg: f64,
    pub trail_deg: f64,
    pub edge_mm: f64,
    pub max_depth_mm: f64,
    pub feed_mm: (f64, f64),
}

const STEEL_BAR: Holder = Holder::Bar {
    shank_mm: 25.0,
    least_bore_mm: 32.0,
    overhang_ratio: 4.0,
};

impl TurnTool {
    pub const ROUGH: Self = Self {
        number: 1,
        name: "CNMG 120408, 95 deg",
        holder: Holder::Outside,
        nose_mm: 0.8,
        lead_deg: 95.0,
        trail_deg: 5.0,
        edge_mm: 12.9,
        max_depth_mm: 4.0,
        feed_mm: (0.15, 0.4),
    };
    pub const FINISH: Self = Self {
        number: 2,
        name: "DNMG 110404, 93 deg",
        holder: Holder::Outside,
        nose_mm: 0.4,
        lead_deg: 93.0,
        trail_deg: 32.0,
        edge_mm: 11.6,
        max_depth_mm: 1.5,
        feed_mm: (0.05, 0.2),
    };
    pub const GROOVE: Self = Self {
        number: 3,
        name: "Groove insert 3 mm, corner 0.2",
        holder: Holder::Groove { width_mm: 3.0, reach_mm: 15.0 },
        nose_mm: 0.2,
        lead_deg: 90.0,
        trail_deg: 90.0,
        edge_mm: 3.0,
        max_depth_mm: 3.0,
        feed_mm: (0.04, 0.1),
    };
    pub const BORE_ROUGH: Self = Self {
        number: 4,
        name: "CCMT 09T308 in a 25 mm steel bar, 95 deg",
        holder: STEEL_BAR,
        nose_mm: 0.8,
        lead_deg: 95.0,
        trail_deg: 5.0,
        edge_mm: 9.7,
        max_depth_mm: 2.0,
        feed_mm: (0.12, 0.3),
    };
    pub const BORE_FINISH: Self = Self {
        number: 5,
        name: "CCMT 09T304 in a 25 mm steel bar, 95 deg",
        nose_mm: 0.4,
        max_depth_mm: 1.0,
        feed_mm: (0.05, 0.2),
        ..Self::BORE_ROUGH
    };

    pub fn validate(&self) -> Result<(), CamError> {
        let sizes = [
            (self.nose_mm, "nose_mm"),
            (self.edge_mm, "edge_mm"),
            (self.max_depth_mm, "max_depth_mm"),
            (self.feed_mm.0, "feed_mm"),
            (self.feed_mm.1 - self.feed_mm.0, "feed_mm"),
        ];
        for (size, field) in sizes {
            if !size.is_finite() || size <= 0.0 {
                return Err(CamError::InvalidTool { field, reason: "must be finite and > 0" });
            }
        }
        if !(90.0..120.0).contains(&self.lead_deg) {
            return Err(CamError::InvalidTool {
                field: "lead_deg",
                reason: "a square shoulder needs 90 degrees or more",
            });
        }
        if !(self.trail_deg > 0.0 && self.trail_deg <= 90.0) {
            return Err(CamError::InvalidTool { field: "trail_deg", reason: "must be in (0, 90]" });
        }
        if matches!(self.holder, Holder::Groove { .. }) && self.flat_mm() <= 0.0 {
            return Err(CamError::InvalidTool {
                field: "width_mm",
                reason: "must be more than two corner radii",
            });
        }
        Ok(())
    }

    #[must_use]
    pub fn flat_mm(&self) -> f64 {
        match self.holder {
            Holder::Groove { width_mm, .. } => 2.0f64.mul_add(-self.nose_mm, width_mm),
            Holder::Outside | Holder::Bar { .. } => 0.0,
        }
    }

    #[must_use]
    pub fn behind_mm(&self) -> f64 {
        match self.holder {
            Holder::Groove { .. } => self.flat_mm() + self.nose_mm,
            Holder::Outside | Holder::Bar { .. } => {
                self.nose_mm.max(self.edge_mm * self.trail_deg.to_radians().cos())
            }
        }
    }

    #[must_use]
    pub fn edge_at(&self, ahead: f64) -> Option<f64> {
        let nose = self.nose_mm;
        let round = |x: f64| -(nose * nose - x * x).max(0.0).sqrt();
        if ahead > nose || ahead < -self.behind_mm() {
            return None;
        }
        if ahead >= 0.0 {
            return Some(round(ahead));
        }
        if let Holder::Groove { .. } = self.holder {
            return Some(round((-ahead - self.flat_mm()).max(0.0)));
        }
        let (sin, cos) = self.trail_deg.to_radians().sin_cos();
        let past = -ahead - nose * sin;
        Some(if past <= 0.0 { round(ahead) } else { (past * sin / cos).mul_add(1.0, -nose * cos) })
    }
}
