#![forbid(unsafe_code)]

use std::f64::consts::PI;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::outline::{Outline, Point};

const EPS: f64 = 1e-9;
const MIN_DIN_K: f64 = 0.20;
const MAX_DIN_K: f64 = 0.50;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum SheetMetalError {
    #[error("sheet thickness must be finite and positive")]
    InvalidThickness,
    #[error("sheet width must be finite and positive")]
    InvalidWidth,
    #[error("bend radius must be finite and non-negative")]
    InvalidBendRadius,
    #[error("bend radius is below material minimum bend radius")]
    MinBendRadiusViolation,
    #[error("bend angle must be finite and in (0, pi]")]
    InvalidBendAngle,
    #[error("k-factor must be finite and in [0, 1]")]
    InvalidKFactor,
    #[error("leg length must be finite and positive")]
    InvalidLegLength,
    #[error("relief dimensions must be finite and non-negative")]
    InvalidRelief,
    #[error("sheet part must contain at least one leg")]
    EmptyLegs,
    #[error("last leg cannot have a trailing bend")]
    TrailingBend,
    #[error("non-final leg must specify a bend")]
    MissingBend,
    #[error("bend table entries must have valid ratio bounds and k-factor")]
    InvalidBendTable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MetalGrade {
    MildSteel,
    Stainless304,
    Aluminum5052,
    Aluminum6061,
    Copper,
    Brass,
}

impl MetalGrade {
    #[must_use]
    pub const fn density_kg_m3(self) -> f64 {
        match self {
            Self::MildSteel => 7850.0,
            Self::Stainless304 => 8000.0,
            Self::Aluminum5052 => 2680.0,
            Self::Aluminum6061 => 2700.0,
            Self::Copper => 8960.0,
            Self::Brass => 8500.0,
        }
    }

    #[must_use]
    pub const fn min_bend_radius_factor(self) -> f64 {
        match self {
            Self::Copper => 0.5,
            Self::Aluminum5052 => 1.0,
            Self::MildSteel => 1.0,
            Self::Brass => 1.0,
            Self::Stainless304 => 1.5,
            Self::Aluminum6061 => 2.0,
        }
    }

    #[must_use]
    pub const fn nominal_k_factor(self) -> f64 {
        match self {
            Self::Copper => 0.33,
            Self::Aluminum5052 => 0.38,
            Self::Aluminum6061 => 0.41,
            Self::MildSteel => 0.40,
            Self::Brass => 0.42,
            Self::Stainless304 => 0.44,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BendDirection {
    Up,
    Down,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RadiusPolicy {
    Strict,
    Advisory,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KFactorRule {
    AutoDin6935,
    Explicit(f64),
    FromTable,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct BendTableEntry {
    pub ratio: f64,
    pub k_factor: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BendTable {
    entries: Vec<BendTableEntry>,
}

impl BendTable {
    pub fn new(mut entries: Vec<BendTableEntry>) -> Result<Self, SheetMetalError> {
        if entries.is_empty() {
            return Err(SheetMetalError::InvalidBendTable);
        }
        for e in &entries {
            if !e.ratio.is_finite()
                || e.ratio < 0.0
                || !e.k_factor.is_finite()
                || e.k_factor < 0.0
                || e.k_factor > 1.0
            {
                return Err(SheetMetalError::InvalidBendTable);
            }
        }
        entries.sort_by(|a, b| a.ratio.total_cmp(&b.ratio));
        Ok(Self { entries })
    }

    #[must_use]
    pub fn lookup(&self, ratio: f64) -> Option<f64> {
        let first = self.entries.first()?;
        let last = self.entries.last()?;
        if ratio <= first.ratio {
            return Some(first.k_factor);
        }
        if ratio >= last.ratio {
            return Some(last.k_factor);
        }
        for pair in self.entries.windows(2) {
            let (lo, hi) = (pair.first()?, pair.get(1)?);
            if ratio >= lo.ratio && ratio <= hi.ratio {
                let span = hi.ratio - lo.ratio;
                if span <= EPS {
                    return Some(lo.k_factor);
                }
                let t = (ratio - lo.ratio) / span;
                return Some((hi.k_factor - lo.k_factor).mul_add(t, lo.k_factor));
            }
        }
        Some(last.k_factor)
    }
}

#[must_use]
pub fn din6935_correction_v(inner_radius: f64, thickness: f64) -> f64 {
    if thickness <= EPS {
        return 1.0;
    }
    let ratio = (inner_radius / thickness).max(0.0);
    if ratio >= 5.0 {
        return 1.0;
    }
    let clamped = ratio.max(0.1);
    (0.5_f64.mul_add(clamped.log10(), 0.65)).clamp(MIN_DIN_K * 2.0, MAX_DIN_K * 2.0)
}

#[must_use]
pub fn din6935_k_factor(inner_radius: f64, thickness: f64) -> f64 {
    (0.5 * din6935_correction_v(inner_radius, thickness)).clamp(MIN_DIN_K, MAX_DIN_K)
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReliefKind {
    None,
    Rectangular { width: f64, depth: f64 },
    Obround { width: f64, depth: f64 },
    Tear,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReliefStatus {
    Sufficient,
    UndersizedWidth,
    UndersizedDepth,
    UndersizedBoth,
    NotRequired,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct BendSpec {
    pub angle_rad: f64,
    pub inner_radius: f64,
    pub direction: BendDirection,
    pub k_rule: KFactorRule,
    pub relief: ReliefKind,
}

impl BendSpec {
    #[must_use]
    pub const fn new(angle_rad: f64, inner_radius: f64, k_rule: KFactorRule) -> Self {
        Self {
            angle_rad,
            inner_radius,
            direction: BendDirection::Up,
            k_rule,
            relief: ReliefKind::None,
        }
    }

    pub fn resolve_k(
        &self,
        thickness: f64,
        table: Option<&BendTable>,
    ) -> Result<f64, SheetMetalError> {
        let ratio = self.inner_radius / thickness;
        let k = match self.k_rule {
            KFactorRule::AutoDin6935 => din6935_k_factor(self.inner_radius, thickness),
            KFactorRule::Explicit(val) => val,
            KFactorRule::FromTable => table
                .and_then(|t| t.lookup(ratio))
                .ok_or(SheetMetalError::InvalidBendTable)?,
        };
        if !k.is_finite() || k < 0.0 || k > 1.0 {
            return Err(SheetMetalError::InvalidKFactor);
        }
        Ok(k)
    }

    pub fn validate(&self, thickness: f64) -> Result<(), SheetMetalError> {
        if !self.angle_rad.is_finite() || self.angle_rad <= EPS || self.angle_rad > PI + EPS {
            return Err(SheetMetalError::InvalidBendAngle);
        }
        if !self.inner_radius.is_finite() || self.inner_radius < 0.0 {
            return Err(SheetMetalError::InvalidBendRadius);
        }
        match self.relief {
            ReliefKind::Rectangular { width, depth } | ReliefKind::Obround { width, depth } => {
                if !width.is_finite() || width < 0.0 || !depth.is_finite() || depth < 0.0 {
                    return Err(SheetMetalError::InvalidRelief);
                }
            }
            ReliefKind::None | ReliefKind::Tear => {}
        }
        if let KFactorRule::Explicit(k) = self.k_rule
            && (!k.is_finite() || k < 0.0 || k > 1.0)
        {
            return Err(SheetMetalError::InvalidKFactor);
        }
        if !thickness.is_finite() || thickness <= EPS {
            return Err(SheetMetalError::InvalidThickness);
        }
        Ok(())
    }

    #[must_use]
    pub fn allowance(&self, thickness: f64, k_factor: f64) -> f64 {
        self.angle_rad * k_factor.mul_add(thickness, self.inner_radius)
    }

    #[must_use]
    pub fn inside_setback(&self, _thickness: f64) -> f64 {
        self.inner_radius * (self.angle_rad * 0.5).tan()
    }

    #[must_use]
    pub fn outside_setback(&self, thickness: f64) -> f64 {
        (self.inner_radius + thickness) * (self.angle_rad * 0.5).tan()
    }

    #[must_use]
    pub fn deduction(&self, thickness: f64, k_factor: f64) -> f64 {
        2.0_f64.mul_add(
            self.outside_setback(thickness),
            -self.allowance(thickness, k_factor),
        )
    }

    #[must_use]
    pub fn neutral_radius(&self, thickness: f64, k_factor: f64) -> f64 {
        k_factor.mul_add(thickness, self.inner_radius)
    }

    #[must_use]
    pub fn evaluate_relief(&self, thickness: f64) -> (f64, f64, ReliefStatus) {
        let req_w = thickness;
        let req_d = self.inner_radius + thickness;
        match self.relief {
            ReliefKind::None => (0.0, 0.0, ReliefStatus::NotRequired),
            ReliefKind::Tear => {
                let status = if self.inner_radius <= thickness + EPS {
                    ReliefStatus::Sufficient
                } else {
                    ReliefStatus::UndersizedWidth
                };
                (0.0, 0.0, status)
            }
            ReliefKind::Rectangular { width, depth } | ReliefKind::Obround { width, depth } => {
                let ok_w = width + EPS >= req_w;
                let ok_d = depth + EPS >= req_d;
                let status = match (ok_w, ok_d) {
                    (true, true) => ReliefStatus::Sufficient,
                    (false, true) => ReliefStatus::UndersizedWidth,
                    (true, false) => ReliefStatus::UndersizedDepth,
                    (false, false) => ReliefStatus::UndersizedBoth,
                };
                (width, depth, status)
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct MetalLeg {
    pub length: f64,
    pub bend: Option<BendSpec>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BendLine {
    pub index: usize,
    pub x_start: f64,
    pub x_center: f64,
    pub x_end: f64,
    pub length: f64,
    pub direction: BendDirection,
    pub angle_rad: f64,
    pub inner_radius: f64,
    pub k_factor: f64,
    pub allowance: f64,
    pub deduction: f64,
    pub outside_setback: f64,
    pub inside_setback: f64,
    pub annotation: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReliefNotch2D {
    pub bend_index: usize,
    pub x_center: f64,
    pub width: f64,
    pub depth: f64,
    pub status: ReliefStatus,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FlatPattern2D {
    pub outline: Outline,
    pub total_length: f64,
    pub width: f64,
    pub thickness: f64,
    pub blank_area_mm2: f64,
    pub volume_mm3: f64,
    pub mass_kg: f64,
    pub bend_lines: Vec<BendLine>,
    pub notches: Vec<ReliefNotch2D>,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MetalPart {
    pub grade: MetalGrade,
    pub thickness: f64,
    pub width: f64,
    pub legs: Vec<MetalLeg>,
}

fn polygon_area(pts: &[Point]) -> f64 {
    if pts.len() < 3 {
        return 0.0;
    }
    let mut sum = 0.0;
    for i in 0..pts.len() {
        if let (Some(a), Some(b)) = (pts.get(i), pts.get((i + 1) % pts.len())) {
            sum += a.0.mul_add(b.1, -(b.0 * a.1));
        }
    }
    0.5 * sum.abs()
}

fn bend_annotation(bend: &BendSpec, k: f64) -> String {
    let dir = match bend.direction {
        BendDirection::Up => "UP",
        BendDirection::Down => "DOWN",
    };
    let deg = bend.angle_rad.to_degrees();
    format!("{dir} {deg:.1}deg R{:.2} K{k:.3}", bend.inner_radius)
}

fn build_blank_outline(total_length: f64, half_w: f64, notches: &[ReliefNotch2D]) -> Vec<Point> {
    let mut pts: Vec<Point> = vec![(0.0, -half_w)];
    push_notches(&mut pts, total_length, -half_w, 1.0, notches.iter());
    pts.push((total_length, -half_w));
    pts.push((total_length, half_w));
    push_notches(&mut pts, total_length, half_w, -1.0, notches.iter().rev());
    pts.push((0.0, half_w));
    pts
}

fn push_notches<'a>(
    pts: &mut Vec<Point>,
    total_length: f64,
    edge_y: f64,
    inward: f64,
    notches: impl Iterator<Item = &'a ReliefNotch2D>,
) {
    for n in notches {
        if n.width > EPS && n.depth > EPS {
            let x0 = (n.x_center - n.width * 0.5).max(EPS);
            let x1 = (n.x_center + n.width * 0.5).min(total_length - EPS);
            if x1 > x0 + EPS {
                let (xa, xb) = if inward > 0.0 { (x0, x1) } else { (x1, x0) };
                let inner_y = inward.mul_add(n.depth, edge_y);
                pts.push((xa, edge_y));
                pts.push((xa, inner_y));
                pts.push((xb, inner_y));
                pts.push((xb, edge_y));
            }
        }
    }
}

impl MetalPart {
    pub fn l_bracket(
        leg_a_outside: f64,
        leg_b_outside: f64,
        width: f64,
        thickness: f64,
        grade: MetalGrade,
        bend: BendSpec,
    ) -> Result<Self, SheetMetalError> {
        bend.validate(thickness)?;
        let ossb = bend.outside_setback(thickness);
        let len_a = leg_a_outside - ossb;
        let len_b = leg_b_outside - ossb;
        if !len_a.is_finite() || len_a <= EPS || !len_b.is_finite() || len_b <= EPS {
            return Err(SheetMetalError::InvalidLegLength);
        }
        let part = Self {
            grade,
            thickness,
            width,
            legs: vec![
                MetalLeg {
                    length: len_a,
                    bend: Some(bend),
                },
                MetalLeg {
                    length: len_b,
                    bend: None,
                },
            ],
        };
        part.validate()?;
        Ok(part)
    }

    pub fn u_channel(
        side_a_outside: f64,
        web_outside: f64,
        side_b_outside: f64,
        width: f64,
        thickness: f64,
        grade: MetalGrade,
        bend: BendSpec,
    ) -> Result<Self, SheetMetalError> {
        bend.validate(thickness)?;
        let ossb = bend.outside_setback(thickness);
        let len_a = side_a_outside - ossb;
        let len_web = web_outside - 2.0 * ossb;
        let len_b = side_b_outside - ossb;
        if !len_a.is_finite()
            || len_a <= EPS
            || !len_web.is_finite()
            || len_web <= EPS
            || !len_b.is_finite()
            || len_b <= EPS
        {
            return Err(SheetMetalError::InvalidLegLength);
        }
        let part = Self {
            grade,
            thickness,
            width,
            legs: vec![
                MetalLeg {
                    length: len_a,
                    bend: Some(bend),
                },
                MetalLeg {
                    length: len_web,
                    bend: Some(bend),
                },
                MetalLeg {
                    length: len_b,
                    bend: None,
                },
            ],
        };
        part.validate()?;
        Ok(part)
    }

    pub fn validate(&self) -> Result<(), SheetMetalError> {
        if !self.thickness.is_finite() || self.thickness <= EPS {
            return Err(SheetMetalError::InvalidThickness);
        }
        if !self.width.is_finite() || self.width <= EPS {
            return Err(SheetMetalError::InvalidWidth);
        }
        if self.legs.is_empty() {
            return Err(SheetMetalError::EmptyLegs);
        }
        let last = self.legs.len() - 1;
        for (idx, leg) in self.legs.iter().enumerate() {
            if !leg.length.is_finite() || leg.length <= EPS {
                return Err(SheetMetalError::InvalidLegLength);
            }
            match (idx == last, &leg.bend) {
                (true, Some(_)) => return Err(SheetMetalError::TrailingBend),
                (false, None) => return Err(SheetMetalError::MissingBend),
                (_, Some(bend)) => bend.validate(self.thickness)?,
                (true, None) => {}
            }
        }
        Ok(())
    }

    pub fn unfold(
        &self,
        table: Option<&BendTable>,
        radius_policy: RadiusPolicy,
    ) -> Result<FlatPattern2D, SheetMetalError> {
        self.validate()?;
        let min_r = self.grade.min_bend_radius_factor() * self.thickness;
        let half_w = self.width * 0.5;
        let max_depth = half_w * 0.45;
        let mut x = 0.0;
        let mut bend_lines = Vec::new();
        let mut notches = Vec::new();
        let mut warnings = Vec::new();
        for (idx, leg) in self.legs.iter().enumerate() {
            x += leg.length;
            if let Some(bend) = leg.bend {
                if bend.inner_radius + EPS < min_r {
                    match radius_policy {
                        RadiusPolicy::Strict => {
                            return Err(SheetMetalError::MinBendRadiusViolation);
                        }
                        RadiusPolicy::Advisory => {
                            warnings.push(format!(
                                "bend {idx}: inner radius {:.2} < min {:.2}",
                                bend.inner_radius, min_r
                            ));
                        }
                    }
                }
                let k = bend.resolve_k(self.thickness, table)?;
                let ba = bend.allowance(self.thickness, k);
                let bd = bend.deduction(self.thickness, k);
                let ossb = bend.outside_setback(self.thickness);
                let issb = bend.inside_setback(self.thickness);
                let x_start = x;
                let x_end = x + ba;
                let x_center = ba.mul_add(0.5, x);
                bend_lines.push(BendLine {
                    index: idx,
                    x_start,
                    x_center,
                    x_end,
                    length: self.width,
                    direction: bend.direction,
                    angle_rad: bend.angle_rad,
                    inner_radius: bend.inner_radius,
                    k_factor: k,
                    allowance: ba,
                    deduction: bd,
                    outside_setback: ossb,
                    inside_setback: issb,
                    annotation: bend_annotation(&bend, k),
                });
                let (rw, rd, status) = bend.evaluate_relief(self.thickness);
                if status != ReliefStatus::Sufficient && status != ReliefStatus::NotRequired {
                    warnings.push(format!("bend {idx}: relief status {status:?}"));
                }
                let depth = rd.min(max_depth);
                if status != ReliefStatus::NotRequired {
                    notches.push(ReliefNotch2D {
                        bend_index: idx,
                        x_center,
                        width: rw,
                        depth,
                        status,
                    });
                }
                x = x_end;
            }
        }
        let total_length = x;
        let pts = build_blank_outline(total_length, half_w, &notches);
        let blank_area_mm2 = polygon_area(&pts);
        let volume_mm3 = blank_area_mm2 * self.thickness;
        let mass_kg = volume_mm3 * 1e-9 * self.grade.density_kg_m3();
        Ok(FlatPattern2D {
            outline: Outline::polygon(&pts),
            total_length,
            width: self.width,
            thickness: self.thickness,
            blank_area_mm2,
            volume_mm3,
            mass_kg,
            bend_lines,
            notches,
            warnings,
        })
    }
}

#[cfg(test)]
#[path = "sheet_metal.test.rs"]
mod tests;
