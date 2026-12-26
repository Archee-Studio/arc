use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::body::{Body, Leaf};
use crate::outline::Outline;
use crate::shape::Shape;
use crate::vector::{Box3, Pose, V3};

const EPS: f64 = 1e-9;
const PAD: f64 = 1.0;

#[derive(Clone, Copy, Debug, PartialEq, Error)]
pub enum SplitError {
    #[error("cannot split an empty body")]
    EmptyBody,
    #[error("pull direction must be finite and non-zero")]
    InvalidPull,
    #[error("parting plane offset must be finite")]
    NonFinitePlane,
    #[error("parting plane lies outside body bounds along pull direction")]
    PlaneOutsideBounds,
    #[error("mold margin must be finite and positive")]
    InvalidMargin,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MoldHalf {
    Core,
    Cavity,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SplitHalf {
    pub body: Body,
    pub pull: V3,
    pub kind: MoldHalf,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct DraftClearance {
    pub passed: bool,
    pub undercut_samples: usize,
    pub tested_rays: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PartingSplit {
    pub pull: V3,
    pub plane_offset: f64,
    pub core: SplitHalf,
    pub cavity: SplitHalf,
}

fn unit_pull(pull: V3) -> Result<V3, SplitError> {
    if !pull.x.is_finite() || !pull.y.is_finite() || !pull.z.is_finite() {
        return Err(SplitError::InvalidPull);
    }
    let size = pull.size();
    if size <= EPS {
        return Err(SplitError::InvalidPull);
    }
    Ok(pull * (1.0 / size))
}

fn proj_span(bounds: &Box3, axis: V3) -> (f64, f64) {
    let mut low = f64::INFINITY;
    let mut high = f64::NEG_INFINITY;
    for corner in bounds.corners() {
        let p = corner.dot(axis);
        low = low.min(p);
        high = high.max(p);
    }
    (low, high)
}

#[derive(Clone, Copy)]
enum LeafRole {
    Solid,
    Cut,
}

fn half_space_leaf(
    path: &str,
    bounds: &Box3,
    pull: V3,
    from: f64,
    to: f64,
    role: LeafRole,
) -> Leaf {
    let u = pull.normal();
    let v = pull.cross(u);
    let (u0, u1) = proj_span(bounds, u);
    let (v0, v1) = proj_span(bounds, v);
    let outline = Outline::polygon(&[
        (u0 - PAD, v0 - PAD),
        (u1 + PAD, v0 - PAD),
        (u1 + PAD, v1 + PAD),
        (u0 - PAD, v1 + PAD),
    ]);
    let length = (to - from).max(EPS);
    let pose = Pose::new(pull * from, pull, u);
    let shape = Shape::Extrude { outline, length };
    let leaf = Leaf::new(path, shape, pose);
    match role {
        LeafRole::Cut => leaf.hole(),
        LeafRole::Solid => leaf,
    }
}

fn clip_body(body: &Body, path_suffix: &str, clip: Leaf) -> Body {
    let mut leaves = body.leaves.clone();
    leaves.push(clip);
    Body {
        path: format!("{}.{path_suffix}", body.path),
        leaves,
    }
}

fn invert_half(
    body: &Body,
    bounds: &Box3,
    pull: V3,
    span: (f64, f64),
    clip_span: (f64, f64),
    margin: f64,
    suffix: &str,
) -> Body {
    let padded = Box3 {
        low: bounds.low - V3::new(margin, margin, margin),
        high: bounds.high + V3::new(margin, margin, margin),
    };
    let mut leaves = vec![half_space_leaf(
        &format!("{}.{suffix}.block", body.path),
        &padded,
        pull,
        span.0,
        span.1,
        LeafRole::Solid,
    )];
    for leaf in &body.leaves {
        let mut flipped = leaf.clone();
        flipped.cut = !leaf.cut;
        leaves.push(flipped);
    }
    leaves.push(half_space_leaf(
        &format!("{}.{suffix}.clip", body.path),
        &padded,
        pull,
        clip_span.0,
        clip_span.1,
        LeafRole::Cut,
    ));
    Body {
        path: format!("{}.{suffix}", body.path),
        leaves,
    }
}

impl PartingSplit {
    pub fn auto_plane(body: &Body, pull: V3) -> Result<f64, SplitError> {
        let pull = unit_pull(pull)?;
        let bounds = body.bounds().ok_or(SplitError::EmptyBody)?;
        let (low, high) = proj_span(&bounds, pull);
        Ok(f64::midpoint(low, high))
    }

    pub fn split(body: &Body, pull: V3, plane_offset: Option<f64>) -> Result<Self, SplitError> {
        let pull = unit_pull(pull)?;
        let bounds = body.bounds().ok_or(SplitError::EmptyBody)?;
        let (low, high) = proj_span(&bounds, pull);
        let z_split = match plane_offset {
            Some(z) => {
                if !z.is_finite() {
                    return Err(SplitError::NonFinitePlane);
                }
                if z <= low + EPS || z >= high - EPS {
                    return Err(SplitError::PlaneOutsideBounds);
                }
                z
            }
            None => f64::midpoint(low, high),
        };
        let core_clip = half_space_leaf(
            &format!("{}.core.clip", body.path),
            &bounds,
            pull,
            z_split,
            high + PAD,
            LeafRole::Cut,
        );
        let cavity_clip = half_space_leaf(
            &format!("{}.cavity.clip", body.path),
            &bounds,
            pull,
            low - PAD,
            z_split,
            LeafRole::Cut,
        );
        Ok(Self {
            pull,
            plane_offset: z_split,
            core: SplitHalf {
                body: clip_body(body, "core", core_clip),
                pull: -pull,
                kind: MoldHalf::Core,
            },
            cavity: SplitHalf {
                body: clip_body(body, "cavity", cavity_clip),
                pull,
                kind: MoldHalf::Cavity,
            },
        })
    }

    #[must_use]
    pub fn classify(&self, p: V3) -> Option<MoldHalf> {
        let z = p.dot(self.pull);
        if z < self.plane_offset - EPS {
            Some(MoldHalf::Core)
        } else if z > self.plane_offset + EPS {
            Some(MoldHalf::Cavity)
        } else {
            None
        }
    }

    pub fn mold_blocks(&self, margin: f64) -> Result<(Body, Body), SplitError> {
        if !margin.is_finite() || margin <= EPS {
            return Err(SplitError::InvalidMargin);
        }
        let source = &self.core.body;
        let orig_leaves: Vec<Leaf> = source
            .leaves
            .iter()
            .filter(|leaf| !leaf.path.ends_with(".core.clip"))
            .cloned()
            .collect();
        let orig = Body {
            path: source
                .path
                .strip_suffix(".core")
                .unwrap_or(&source.path)
                .to_owned(),
            leaves: orig_leaves,
        };
        let bounds = orig.bounds().ok_or(SplitError::EmptyBody)?;
        let (low, high) = proj_span(&bounds, self.pull);
        let core_mold = invert_half(
            &orig,
            &bounds,
            self.pull,
            (low - margin, self.plane_offset),
            (self.plane_offset, high + margin + PAD),
            margin,
            "core_mold",
        );
        let cavity_mold = invert_half(
            &orig,
            &bounds,
            self.pull,
            (self.plane_offset, high + margin),
            (low - margin - PAD, self.plane_offset),
            margin,
            "cavity_mold",
        );
        Ok((core_mold, cavity_mold))
    }

    #[must_use]
    pub fn verify_draft_clearance(&self, samples_per_axis: usize) -> DraftClearance {
        let Some(bounds) = self.core.body.bounds() else {
            return DraftClearance {
                passed: true,
                undercut_samples: 0,
                tested_rays: 0,
            };
        };
        let n = samples_per_axis.max(2);
        let u = self.pull.normal();
        let v = self.pull.cross(u);
        let (u0, u1) = proj_span(&bounds, u);
        let (v0, v1) = proj_span(&bounds, v);
        let denom = f64::from(u32::try_from(n - 1).unwrap_or(1));
        let mut undercuts = 0;
        let mut tested = 0;
        for iu in 0..n {
            let su = f64::from(u32::try_from(iu).unwrap_or(0)) / denom;
            let cu = (u1 - u0).mul_add(su, u0);
            for iv in 0..n {
                let sv = f64::from(u32::try_from(iv).unwrap_or(0)) / denom;
                let cv = (v1 - v0).mul_add(sv, v0);
                let origin = self.pull * self.plane_offset + u * cu + v * cv;
                for (half, dir) in [
                    (&self.core.body, -self.pull),
                    (&self.cavity.body, self.pull),
                ] {
                    let spans = half.spans(origin, dir);
                    let forward: Vec<(f64, f64)> =
                        spans.into_iter().filter(|(_, b)| *b > 1e-5).collect();
                    tested += 1;
                    if forward.len() > 1 {
                        undercuts += 1;
                    }
                }
            }
        }
        DraftClearance {
            passed: undercuts == 0,
            undercut_samples: undercuts,
            tested_rays: tested,
        }
    }
}

#[cfg(test)]
#[path = "split.test.rs"]
mod tests;
