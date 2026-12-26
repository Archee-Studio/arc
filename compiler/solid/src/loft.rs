use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::body::{Body, Leaf};
use crate::outline::{Outline, Point};
use crate::shape::Shape;
use crate::vector::{Pose, V3};

const EPS: f64 = 1e-9;
const OVER: f64 = 1.0;

#[derive(Clone, Copy, Debug, PartialEq, Error)]
pub enum LoftError {
    #[error("loft requires at least two cross-section profiles")]
    TooFewSections,
    #[error("section outline must contain at least three vertices")]
    EmptySection,
    #[error("section profile has zero area or degenerate geometry")]
    InvalidSection,
    #[error("loft contains a non-finite coordinate")]
    NonFinite,
    #[error("ring_points must be at least 3")]
    InvalidRingPoints,
    #[error("chord tolerance must be finite and positive")]
    InvalidTolerance,
    #[error("wall thickness must be finite and positive")]
    InvalidWallThickness,
    #[error("wall thickness collapses the inner cavity")]
    WallTooThick,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LoftSection {
    pub pose: Pose,
    pub profile: Outline,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LoftSpec {
    pub sections: Vec<LoftSection>,
    #[serde(default)]
    pub closed: bool,
    #[serde(default = "default_smooth")]
    pub smooth: bool,
    #[serde(default = "default_samples")]
    pub samples_per_seg: usize,
    #[serde(default = "default_ring_points")]
    pub ring_points: usize,
}

const fn default_smooth() -> bool {
    true
}

const fn default_samples() -> usize {
    6
}

const fn default_ring_points() -> usize {
    32
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ShellSpec {
    pub thickness: f64,
    #[serde(default)]
    pub open_faces: Vec<String>,
}

fn signed_area(pts: &[Point]) -> f64 {
    let next = pts.iter().cycle().skip(1);
    pts.iter()
        .zip(next)
        .map(|(a, b)| a.0.mul_add(b.1, -(b.0 * a.1)))
        .sum::<f64>()
        * 0.5
}

fn as_f64(value: usize) -> f64 {
    f64::from(u32::try_from(value).unwrap_or(u32::MAX))
}

fn dedup_ring(raw: Vec<Point>) -> Vec<Point> {
    let mut out: Vec<Point> = Vec::with_capacity(raw.len());
    for pt in raw {
        if out
            .last()
            .is_none_or(|prev| (pt.0 - prev.0).hypot(pt.1 - prev.1) > EPS)
        {
            out.push(pt);
        }
    }
    if out.len() > 2
        && let (Some(first), Some(last)) = (out.first().copied(), out.last().copied())
        && (first.0 - last.0).hypot(first.1 - last.1) <= EPS
    {
        out.pop();
    }
    out
}

pub fn sample_closed_outline(outline: &Outline, chord_tol: f64) -> Result<Vec<Point>, LoftError> {
    if !chord_tol.is_finite() || chord_tol <= 0.0 {
        return Err(LoftError::InvalidTolerance);
    }
    let chords = outline.chords(chord_tol);
    let raw: Vec<Point> = chords.into_iter().map(|(a, _)| a).collect();
    let mut pts = dedup_ring(raw);
    if pts.len() < 3 {
        return Err(LoftError::EmptySection);
    }
    if pts.iter().any(|p| !p.0.is_finite() || !p.1.is_finite()) {
        return Err(LoftError::NonFinite);
    }
    let area = signed_area(&pts);
    if area.abs() <= EPS {
        return Err(LoftError::InvalidSection);
    }
    if area < 0.0 {
        pts.reverse();
    }
    Ok(pts)
}

pub(crate) fn resample_closed_outline(
    outline: &Outline,
    count: usize,
    chord_tol: f64,
) -> Result<Vec<Point>, LoftError> {
    if count < 3 {
        return Err(LoftError::InvalidRingPoints);
    }
    let pts = sample_closed_outline(outline, chord_tol)?;
    let n = pts.len();
    let mut cum = Vec::with_capacity(n + 1);
    cum.push(0.0);
    let mut total = 0.0;
    for i in 0..n {
        let (Some(&a), Some(&b)) = (pts.get(i), pts.get((i + 1) % n)) else {
            continue;
        };
        total += (b.0 - a.0).hypot(b.1 - a.1);
        cum.push(total);
    }
    if total <= EPS {
        return Err(LoftError::InvalidSection);
    }
    let mut out = Vec::with_capacity(count);
    let mut seg = 0;
    let denom = as_f64(count);
    for idx in 0..count {
        let target = total * (as_f64(idx) / denom);
        while seg + 1 < n && cum.get(seg + 1).is_some_and(|&v| v < target) {
            seg += 1;
        }
        let (Some(&s0), Some(&s1), Some(&a), Some(&b)) = (
            cum.get(seg),
            cum.get(seg + 1),
            pts.get(seg),
            pts.get((seg + 1) % n),
        ) else {
            continue;
        };
        let span = (s1 - s0).max(EPS);
        let t = ((target - s0) / span).clamp(0.0, 1.0);
        out.push(((b.0 - a.0).mul_add(t, a.0), (b.1 - a.1).mul_add(t, a.1)));
    }
    Ok(out)
}

pub(crate) fn align_ring(prev: &[V3], cur: &mut [V3]) {
    let n = cur.len();
    if n == 0 || prev.len() != n {
        return;
    }
    let mut best_shift = 0;
    let mut best_cost = f64::INFINITY;
    for shift in 0..n {
        let mut cost = 0.0;
        for (i, &p) in prev.iter().enumerate() {
            if let Some(&q) = cur.get((i + shift) % n) {
                let d = q - p;
                cost += d.dot(d);
            }
        }
        if cost < best_cost {
            best_cost = cost;
            best_shift = shift;
        }
    }
    cur.rotate_left(best_shift);
}

fn catmull_rom(p0: V3, p1: V3, p2: V3, p3: V3, t: f64) -> V3 {
    let t2 = t * t;
    let t3 = t2 * t;
    let a = p1 * 2.0;
    let b = p2 - p0;
    let c = p0 * 2.0 - p1 * 5.0 + p2 * 4.0 - p3;
    let d = -p0 + p1 * 3.0 - p2 * 3.0 + p3;
    (a + b * t + c * t2 + d * t3) * 0.5
}

impl LoftSpec {
    pub fn validate(&self) -> Result<(), LoftError> {
        if self.sections.len() < 2 {
            return Err(LoftError::TooFewSections);
        }
        if self.ring_points < 3 {
            return Err(LoftError::InvalidRingPoints);
        }
        for section in &self.sections {
            let vectors = [
                section.pose.at,
                section.pose.x,
                section.pose.y,
                section.pose.z,
            ];
            if vectors
                .iter()
                .any(|v| !v.x.is_finite() || !v.y.is_finite() || !v.z.is_finite())
            {
                return Err(LoftError::NonFinite);
            }
            let _ = sample_closed_outline(&section.profile, 0.25)?;
        }
        Ok(())
    }

    pub fn rings_3d(&self, chord_tol: f64) -> Result<Vec<Vec<V3>>, LoftError> {
        self.validate()?;
        let mut anchors: Vec<Vec<V3>> = Vec::with_capacity(self.sections.len());
        for section in &self.sections {
            let pts2 = resample_closed_outline(&section.profile, self.ring_points, chord_tol)?;
            let mut ring: Vec<V3> = pts2
                .into_iter()
                .map(|(u, v)| section.pose.apply(V3::new(u, v, 0.0)))
                .collect();
            if let Some(prev) = anchors.last() {
                align_ring(prev, &mut ring);
            }
            anchors.push(ring);
        }
        let n = anchors.len();
        let steps = if self.smooth && n >= 3 {
            self.samples_per_seg.max(1)
        } else {
            1
        };
        if steps == 1 {
            return Ok(anchors);
        }
        let segs = if self.closed { n } else { n - 1 };
        let m = self.ring_points;
        let get_anchor = |idx: isize| -> Option<&Vec<V3>> {
            let total = isize::try_from(n).unwrap_or(1);
            let mapped = if self.closed {
                usize::try_from(idx.rem_euclid(total)).unwrap_or(0)
            } else {
                usize::try_from(idx.clamp(0, total - 1)).unwrap_or(0)
            };
            anchors.get(mapped)
        };
        let mut dense = Vec::with_capacity(segs * steps + usize::from(!self.closed));
        let denom = as_f64(steps);
        for seg in 0..segs {
            let i = isize::try_from(seg).unwrap_or(0);
            let (Some(r0), Some(r1), Some(r2), Some(r3)) = (
                get_anchor(i - 1),
                get_anchor(i),
                get_anchor(i + 1),
                get_anchor(i + 2),
            ) else {
                continue;
            };
            for s in 0..steps {
                let t = as_f64(s) / denom;
                let ring = (0..m)
                    .filter_map(|j| {
                        Some(catmull_rom(
                            *r0.get(j)?,
                            *r1.get(j)?,
                            *r2.get(j)?,
                            *r3.get(j)?,
                            t,
                        ))
                    })
                    .collect();
                dense.push(ring);
            }
        }
        if !self.closed
            && let Some(last) = anchors.last()
        {
            dense.push(last.clone());
        }
        Ok(dense)
    }
}

pub fn offset_outline_inward(outline: &Outline, thickness: f64) -> Result<Outline, LoftError> {
    if !thickness.is_finite() || thickness <= EPS {
        return Err(LoftError::InvalidWallThickness);
    }
    let pts = sample_closed_outline(outline, 0.1)?;
    let n = pts.len();
    let (low, high) = outline.bounds();
    let min_span = (high.0 - low.0).min(high.1 - low.1);
    if thickness * 2.0 >= min_span - EPS {
        return Err(LoftError::WallTooThick);
    }
    let mut normals: Vec<Point> = Vec::with_capacity(n);
    for i in 0..n {
        let (Some(&a), Some(&b)) = (pts.get(i), pts.get((i + 1) % n)) else {
            continue;
        };
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let len = dx.hypot(dy);
        if len <= EPS {
            return Err(LoftError::InvalidSection);
        }
        normals.push((-dy / len, dx / len));
    }
    let mut inner: Vec<Point> = Vec::with_capacity(n);
    for i in 0..n {
        let prev = (i + n - 1) % n;
        let (Some(&p), Some(&n0), Some(&n1)) = (pts.get(i), normals.get(prev), normals.get(i))
        else {
            continue;
        };
        let denom = 1.0 + n0.0.mul_add(n1.0, n0.1 * n1.1);
        let bisector = (n0.0 + n1.0, n0.1 + n1.1);
        let scale = if denom > 0.125 {
            thickness / denom
        } else {
            let blen = bisector.0.hypot(bisector.1).max(EPS);
            (thickness * 4.0) / blen
        };
        inner.push((
            bisector.0.mul_add(scale, p.0),
            bisector.1.mul_add(scale, p.1),
        ));
    }
    let inner_area = signed_area(&inner);
    let outer_area = signed_area(&pts);
    if !inner_area.is_finite() || inner_area <= EPS || inner_area >= outer_area {
        return Err(LoftError::WallTooThick);
    }
    let inner_outline = Outline::polygon(&inner);
    if !inner.iter().all(|&(x, y)| outline.contains(x, y)) {
        return Err(LoftError::WallTooThick);
    }
    Ok(inner_outline)
}

pub fn shell_outline_body(
    outer: &Outline,
    length: f64,
    spec: &ShellSpec,
    path: &str,
) -> Result<Body, LoftError> {
    if !length.is_finite() || length <= EPS {
        return Err(LoftError::InvalidSection);
    }
    let inner = offset_outline_inward(outer, spec.thickness)?;
    let open_start = spec
        .open_faces
        .iter()
        .any(|f| matches!(f.as_str(), "start" | "bottom"));
    let open_end = spec
        .open_faces
        .iter()
        .any(|f| matches!(f.as_str(), "end" | "top"));
    let z0 = if open_start { -OVER } else { spec.thickness };
    let z1 = if open_end {
        length + OVER
    } else {
        length - spec.thickness
    };
    if z1 <= z0 + EPS {
        return Err(LoftError::WallTooThick);
    }
    let outer_leaf = Leaf::new(
        format!("{path}.outer"),
        Shape::Extrude {
            outline: outer.clone(),
            length,
        },
        Pose::default(),
    );
    let cavity_leaf = Leaf::new(
        format!("{path}.cavity"),
        Shape::Extrude {
            outline: inner,
            length: z1 - z0,
        },
        Pose::shift(V3::X * z0),
    )
    .hole();
    Ok(Body {
        path: path.to_owned(),
        leaves: vec![outer_leaf, cavity_leaf],
    })
}

pub fn shell_body(body: &Body, thickness: f64, open_faces: &[String]) -> Result<Body, LoftError> {
    let mut leaves = body.leaves.clone();
    let open_start = open_faces
        .iter()
        .any(|f| matches!(f.as_str(), "start" | "bottom"));
    let open_end = open_faces
        .iter()
        .any(|f| matches!(f.as_str(), "end" | "top"));
    let mut added = 0;
    for leaf in &body.leaves {
        if leaf.cut {
            continue;
        }
        if let Shape::Extrude { outline, length } = &leaf.shape {
            let inner = offset_outline_inward(outline, thickness)?;
            let z0 = if open_start { -OVER } else { thickness };
            let z1 = if open_end {
                length + OVER
            } else {
                length - thickness
            };
            if z1 <= z0 + EPS {
                return Err(LoftError::WallTooThick);
            }
            let cavity_pose = leaf.pose.then(&Pose::shift(V3::X * z0));
            leaves.push(
                Leaf::new(
                    format!("{}.cavity", leaf.path),
                    Shape::Extrude {
                        outline: inner,
                        length: z1 - z0,
                    },
                    cavity_pose,
                )
                .hole(),
            );
            added += 1;
        }
    }
    if added == 0 {
        return Err(LoftError::InvalidSection);
    }
    Ok(Body {
        path: format!("{}.shell", body.path),
        leaves,
    })
}

pub fn shell_loft_spec(
    spec: &LoftSpec,
    thickness: f64,
    open_ends: (bool, bool),
) -> Result<(LoftSpec, LoftSpec), LoftError> {
    spec.validate()?;
    let mut inner_sections = Vec::with_capacity(spec.sections.len());
    for (idx, section) in spec.sections.iter().enumerate() {
        let profile = offset_outline_inward(&section.profile, thickness)?;
        let mut pose = section.pose;
        if !spec.closed && idx == 0 && !open_ends.0 {
            pose.at = pose.at + pose.z * thickness;
        }
        if !spec.closed && idx + 1 == spec.sections.len() && !open_ends.1 {
            pose.at = pose.at - pose.z * thickness;
        }
        inner_sections.push(LoftSection { pose, profile });
    }
    let inner = LoftSpec {
        sections: inner_sections,
        closed: spec.closed,
        smooth: spec.smooth,
        samples_per_seg: spec.samples_per_seg,
        ring_points: spec.ring_points,
    };
    Ok((spec.clone(), inner))
}

#[cfg(test)]
#[path = "loft.test.rs"]
mod tests;
