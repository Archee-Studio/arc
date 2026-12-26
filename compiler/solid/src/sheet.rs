use std::f64::consts::PI;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::body::{Body, Leaf};
use crate::outline::{Outline, Point};
use crate::shape::Shape;
use crate::vector::{Pose, V3};

const EPS: f64 = 1e-9;

#[derive(Clone, Copy, Debug, PartialEq, Error)]
pub enum SheetError {
    #[error("sheet thickness must be finite and positive")]
    InvalidThickness,
    #[error("sheet width must be finite and positive")]
    InvalidWidth,
    #[error("bend radius must be finite and non-negative")]
    InvalidBendRadius,
    #[error("bend angle must be finite and in (0, pi]")]
    InvalidBendAngle,
    #[error("k-factor must be finite and in [0, 1]")]
    InvalidKFactor,
    #[error("leg length must be finite and positive")]
    InvalidFlangeLength,
    #[error("relief dimensions must be finite and non-negative")]
    InvalidRelief,
    #[error("sheet part must contain at least one leg")]
    EmptyFlanges,
    #[error("last leg cannot have a trailing bend")]
    TrailingBend,
    #[error("non-final leg must specify a bend")]
    MissingBend,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SheetMaterial {
    MildSteel,
    Stainless,
    Aluminum,
    Copper,
    Brass,
}

impl SheetMaterial {
    #[must_use]
    pub const fn default_k_factor(self) -> f64 {
        match self {
            Self::Copper => 0.33,
            Self::Aluminum => 0.38,
            Self::MildSteel => 0.40,
            Self::Brass => 0.42,
            Self::Stainless => 0.44,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SheetBend {
    pub angle_rad: f64,
    pub inner_radius: f64,
    pub k_factor: f64,
    #[serde(default)]
    pub relief_width: f64,
    #[serde(default)]
    pub relief_depth: f64,
}

impl SheetBend {
    #[must_use]
    pub const fn new(angle_rad: f64, inner_radius: f64, k_factor: f64) -> Self {
        Self {
            angle_rad,
            inner_radius,
            k_factor,
            relief_width: 0.0,
            relief_depth: 0.0,
        }
    }

    pub fn validate(&self) -> Result<(), SheetError> {
        if !self.angle_rad.is_finite() || self.angle_rad <= EPS || self.angle_rad > PI + EPS {
            return Err(SheetError::InvalidBendAngle);
        }
        if !self.inner_radius.is_finite() || self.inner_radius < 0.0 {
            return Err(SheetError::InvalidBendRadius);
        }
        if !self.k_factor.is_finite() || self.k_factor < 0.0 || self.k_factor > 1.0 {
            return Err(SheetError::InvalidKFactor);
        }
        if !self.relief_width.is_finite()
            || self.relief_width < 0.0
            || !self.relief_depth.is_finite()
            || self.relief_depth < 0.0
        {
            return Err(SheetError::InvalidRelief);
        }
        Ok(())
    }

    #[must_use]
    pub fn allowance(&self, thickness: f64) -> f64 {
        self.angle_rad * self.k_factor.mul_add(thickness, self.inner_radius)
    }

    #[must_use]
    pub fn outside_setback(&self, thickness: f64) -> f64 {
        (self.inner_radius + thickness) * (self.angle_rad * 0.5).tan()
    }

    #[must_use]
    pub fn deduction(&self, thickness: f64) -> f64 {
        2.0_f64.mul_add(self.outside_setback(thickness), -self.allowance(thickness))
    }

    #[must_use]
    pub fn effective_relief(&self, thickness: f64) -> (f64, f64) {
        let width = if self.relief_width > EPS {
            self.relief_width
        } else {
            thickness.max(1.0)
        };
        let depth = if self.relief_depth > EPS {
            self.relief_depth
        } else {
            thickness.max(self.inner_radius * 0.5)
        };
        (width, depth)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SheetLeg {
    pub length: f64,
    pub bend: Option<SheetBend>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SheetBendLine {
    pub x: f64,
    pub allowance: f64,
    pub deduction: f64,
    pub angle_rad: f64,
    pub inner_radius: f64,
    pub k_factor: f64,
    pub width: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SheetReliefNotch {
    pub x: f64,
    pub width: f64,
    pub depth: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FlatPattern {
    pub outline: Outline,
    pub total_length: f64,
    pub width: f64,
    pub thickness: f64,
    pub bend_lines: Vec<SheetBendLine>,
    pub notches: Vec<SheetReliefNotch>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SheetPart {
    pub thickness: f64,
    pub width: f64,
    pub legs: Vec<SheetLeg>,
}

impl SheetPart {
    pub fn l_bracket(
        leg_a_outside: f64,
        leg_b_outside: f64,
        width: f64,
        thickness: f64,
        bend: SheetBend,
    ) -> Result<Self, SheetError> {
        if !thickness.is_finite() || thickness <= EPS {
            return Err(SheetError::InvalidThickness);
        }
        bend.validate()?;
        let ossb = bend.outside_setback(thickness);
        let len_a = leg_a_outside - ossb;
        let len_b = leg_b_outside - ossb;
        if !len_a.is_finite() || len_a <= EPS || !len_b.is_finite() || len_b <= EPS {
            return Err(SheetError::InvalidFlangeLength);
        }
        let part = Self {
            thickness,
            width,
            legs: vec![
                SheetLeg {
                    length: len_a,
                    bend: Some(bend),
                },
                SheetLeg {
                    length: len_b,
                    bend: None,
                },
            ],
        };
        part.validate()?;
        Ok(part)
    }

    pub fn validate(&self) -> Result<(), SheetError> {
        if !self.thickness.is_finite() || self.thickness <= EPS {
            return Err(SheetError::InvalidThickness);
        }
        if !self.width.is_finite() || self.width <= EPS {
            return Err(SheetError::InvalidWidth);
        }
        if self.legs.is_empty() {
            return Err(SheetError::EmptyFlanges);
        }
        let last = self.legs.len() - 1;
        for (idx, leg) in self.legs.iter().enumerate() {
            if !leg.length.is_finite() || leg.length <= EPS {
                return Err(SheetError::InvalidFlangeLength);
            }
            match (idx == last, &leg.bend) {
                (true, Some(_)) => return Err(SheetError::TrailingBend),
                (false, None) => return Err(SheetError::MissingBend),
                (_, Some(bend)) => bend.validate()?,
                (true, None) => {}
            }
        }
        Ok(())
    }

    pub fn flat_pattern(&self) -> Result<FlatPattern, SheetError> {
        self.validate()?;
        let half_w = self.width * 0.5;
        let mut x = 0.0;
        let mut bend_lines = Vec::new();
        let mut notches = Vec::new();
        for leg in &self.legs {
            x += leg.length;
            if let Some(bend) = leg.bend {
                let allowance = bend.allowance(self.thickness);
                let deduction = bend.deduction(self.thickness);
                let mid_x = allowance.mul_add(0.5, x);
                let (rw, rd) = bend.effective_relief(self.thickness);
                bend_lines.push(SheetBendLine {
                    x: mid_x,
                    allowance,
                    deduction,
                    angle_rad: bend.angle_rad,
                    inner_radius: bend.inner_radius,
                    k_factor: bend.k_factor,
                    width: self.width,
                });
                let max_depth = half_w * 0.45;
                let depth = rd.min(max_depth);
                let half_rw = rw * 0.5;
                if depth > EPS && mid_x - half_rw > EPS {
                    notches.push(SheetReliefNotch {
                        x: mid_x,
                        width: rw,
                        depth,
                    });
                }
                x += allowance;
            }
        }
        let total_length = x;
        let mut pts: Vec<Point> = vec![(0.0, -half_w)];
        for notch in &notches {
            let x0 = (notch.x - notch.width * 0.5).max(EPS);
            let x1 = (notch.x + notch.width * 0.5).min(total_length - EPS);
            if x1 > x0 + EPS {
                pts.push((x0, -half_w));
                pts.push((x0, -half_w + notch.depth));
                pts.push((x1, -half_w + notch.depth));
                pts.push((x1, -half_w));
            }
        }
        pts.push((total_length, -half_w));
        pts.push((total_length, half_w));
        for notch in notches.iter().rev() {
            let x0 = (notch.x - notch.width * 0.5).max(EPS);
            let x1 = (notch.x + notch.width * 0.5).min(total_length - EPS);
            if x1 > x0 + EPS {
                pts.push((x1, half_w));
                pts.push((x1, half_w - notch.depth));
                pts.push((x0, half_w - notch.depth));
                pts.push((x0, half_w));
            }
        }
        pts.push((0.0, half_w));
        Ok(FlatPattern {
            outline: Outline::polygon(&pts),
            total_length,
            width: self.width,
            thickness: self.thickness,
            bend_lines,
            notches,
        })
    }

    pub fn folded_body(&self, path: &str) -> Result<Body, SheetError> {
        self.validate()?;
        let half_w = self.width * 0.5;
        let t = self.thickness;
        let leg_outline =
            Outline::polygon(&[(-half_w, 0.0), (half_w, 0.0), (half_w, t), (-half_w, t)]);
        let mut leaves = Vec::with_capacity(self.legs.len() * 2);
        let mut cursor = V3::default();
        let mut fwd = V3::X;
        let side = V3::Y;
        let mut up = V3::Z;
        for (idx, leg) in self.legs.iter().enumerate() {
            let pose = Pose::new(cursor, fwd, side);
            let shape = Shape::Extrude {
                outline: leg_outline.clone(),
                length: leg.length,
            };
            leaves.push(Leaf::new(format!("{path}.leg{idx}"), shape, pose));
            let end = cursor + fwd * leg.length;
            if let Some(bend) = leg.bend {
                let r = bend.inner_radius;
                let center = end + up * (r + t);
                let bend_outline = Outline::polygon(&[
                    (-half_w, r),
                    (half_w, r),
                    (half_w, r + t),
                    (-half_w, r + t),
                ]);
                let bend_pose = Pose::new(center, -side, -up);
                let bend_shape = Shape::Turn {
                    outline: bend_outline,
                    sweep: bend.angle_rad,
                };
                leaves.push(Leaf::new(
                    format!("{path}.bend{idx}"),
                    bend_shape,
                    bend_pose,
                ));
                let (sin, cos) = bend.angle_rad.sin_cos();
                let radial_end = -up * cos + fwd * sin;
                fwd = fwd * cos + up * sin;
                up = -radial_end;
                cursor = center + radial_end * (r + t);
            }
        }
        Ok(Body {
            path: path.to_owned(),
            leaves,
        })
    }
}

#[cfg(test)]
#[path = "sheet.test.rs"]
mod tests;
