use std::f64::consts::TAU;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::vector::V3;

mod ring;

use ring::{circle_ring, rounded_rect, signed_area_2d};

const ZERO_LEN: f64 = 1e-12;
const CLOSE_LOOP: f64 = 1e-6;
const MAX_CUBIC_DEPTH: u8 = 12;
const MAX_ARC_STEPS: usize = 4096;
const FILLET_STEPS: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Error)]
pub enum SweepError {
    #[error("spine must contain at least one segment")]
    EmptySpine,
    #[error("spine contains a non-finite coordinate")]
    NonFinite,
    #[error("spine segment has degenerate zero length")]
    DegenerateSegment,
    #[error("chord tolerance must be finite and positive")]
    InvalidTolerance,
    #[error("profile parameters are invalid: {0}")]
    InvalidProfile(&'static str),
    #[error("scale_end must be finite and positive")]
    InvalidScale,
    #[error("twist_rad must be finite")]
    InvalidTwist,
    #[error("bend radius {bend_radius:.6} does not exceed profile radius {profile_radius:.6}")]
    SelfIntersectingBend {
        bend_radius: f64,
        profile_radius: f64,
    },
    #[error("closed spine endpoints do not meet")]
    OpenClosedLoop,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum SpineSeg {
    Line {
        to: [f64; 3],
    },
    Arc3 {
        mid: [f64; 3],
        to: [f64; 3],
    },
    Cubic {
        c1: [f64; 3],
        c2: [f64; 3],
        to: [f64; 3],
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Spine {
    pub start: [f64; 3],
    pub segments: Vec<SpineSeg>,
    pub closed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct BishopFrame {
    pub pos: [f64; 3],
    pub tangent: [f64; 3],
    pub normal: [f64; 3],
    pub binormal: [f64; 3],
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum SweepProfile {
    Circle {
        radius: f64,
        sides: usize,
    },
    Tube {
        outer_r: f64,
        inner_r: f64,
        sides: usize,
    },
    Rect {
        width: f64,
        height: f64,
        fillet_r: f64,
    },
    Polygon {
        points: Vec<[f64; 2]>,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProfileLoops {
    pub outer: Vec<[f64; 2]>,
    pub inner: Option<Vec<[f64; 2]>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SweepSpec {
    pub profile: SweepProfile,
    pub spine: Spine,
    pub scale_end: f64,
    pub twist_rad: f64,
}

const fn v3(p: [f64; 3]) -> V3 {
    V3::new(p[0], p[1], p[2])
}

const fn arr(v: V3) -> [f64; 3] {
    [v.x, v.y, v.z]
}

fn finite(v: V3) -> bool {
    v.x.is_finite() && v.y.is_finite() && v.z.is_finite()
}

fn try_unit(v: V3) -> Option<V3> {
    let size = v.size();
    (size > ZERO_LEN).then(|| v * (1.0 / size))
}

fn as_f64(value: usize) -> f64 {
    f64::from(u32::try_from(value).unwrap_or(u32::MAX))
}

fn count_steps(span: f64, step: f64, least: usize, most: usize) -> usize {
    let target = span / step.max(ZERO_LEN);
    let mut n = least;
    while n < most && as_f64(n) < target {
        n += 1;
    }
    n
}

fn point_to_line_dist(p: V3, a: V3, b: V3) -> f64 {
    let ab = b - a;
    let ap = p - a;
    let ab_len = ab.size();
    if ab_len <= ZERO_LEN {
        return ap.size();
    }
    let dir = ab * (1.0 / ab_len);
    let proj = ap.dot(dir);
    let perp = ap.cross(dir).size();
    let over = if proj < 0.0 {
        -proj
    } else if proj > ab_len {
        proj - ab_len
    } else {
        0.0
    };
    perp.hypot(over)
}

fn sample_arc(p0: V3, p1: V3, p2: V3, tol: f64, out: &mut Vec<V3>) -> Result<(), SweepError> {
    if !finite(p1) || !finite(p2) {
        return Err(SweepError::NonFinite);
    }
    let (a, b, c) = (p1 - p0, p2 - p0, p2 - p1);
    let (la, lb, lc) = (a.size(), b.size(), c.size());
    if la <= ZERO_LEN || lc <= ZERO_LEN {
        return Err(SweepError::DegenerateSegment);
    }
    let n = a.cross(b);
    let n2 = n.dot(n);
    let n_len = n2.sqrt();
    if n_len <= ZERO_LEN * la * lb {
        if lb > ZERO_LEN && a.dot(c) > 0.0 {
            out.push(p2);
            return Ok(());
        }
        return Err(SweepError::DegenerateSegment);
    }
    let rel = (b.cross(n) * a.dot(a) + n.cross(a) * b.dot(b)) * (1.0 / (2.0 * n2));
    let radius = rel.size();
    if !radius.is_finite() || radius <= ZERO_LEN {
        return Err(SweepError::DegenerateSegment);
    }
    let center = p0 + rel;
    let u = try_unit(p0 - center).ok_or(SweepError::DegenerateSegment)?;
    let v = (n * (1.0 / n_len)).cross(u);
    let (r1, r2) = (p1 - center, p2 - center);
    let theta1 = r1.dot(v).atan2(r1.dot(u)).rem_euclid(TAU);
    let mut theta2 = r2.dot(v).atan2(r2.dot(u)).rem_euclid(TAU);
    if theta2 <= theta1 {
        theta2 += TAU;
    }
    let step_angle = 2.0 * (1.0 - (tol / radius).clamp(1e-9, 0.5)).acos();
    let steps = count_steps(theta2, step_angle, 4, MAX_ARC_STEPS);
    let denom = as_f64(steps);
    for idx in 1..steps {
        let (sin, cos) = (theta2 * (as_f64(idx) / denom)).sin_cos();
        out.push(center + u * (radius * cos) + v * (radius * sin));
    }
    out.push(p2);
    Ok(())
}

fn sample_cubic_rec(pts: [V3; 4], tol: f64, depth: u8, out: &mut Vec<V3>) {
    let [p0, p1, p2, p3] = pts;
    if depth >= MAX_CUBIC_DEPTH
        || point_to_line_dist(p1, p0, p3).max(point_to_line_dist(p2, p0, p3)) <= tol
    {
        out.push(p3);
        return;
    }
    let (p01, p12, p23) = (p0.mix(p1, 0.5), p1.mix(p2, 0.5), p2.mix(p3, 0.5));
    let (p012, p123) = (p01.mix(p12, 0.5), p12.mix(p23, 0.5));
    let mid = p012.mix(p123, 0.5);
    sample_cubic_rec([p0, p01, p012, mid], tol, depth + 1, out);
    sample_cubic_rec([mid, p123, p23, p3], tol, depth + 1, out);
}

fn sample_cubic(
    p0: V3,
    c1: V3,
    c2: V3,
    p3: V3,
    tol: f64,
    out: &mut Vec<V3>,
) -> Result<(), SweepError> {
    if !finite(c1) || !finite(c2) || !finite(p3) {
        return Err(SweepError::NonFinite);
    }
    if (c1 - p0).size() + (c2 - c1).size() + (p3 - c2).size() <= ZERO_LEN {
        return Err(SweepError::DegenerateSegment);
    }
    sample_cubic_rec([p0, c1, c2, p3], tol, 0, out);
    Ok(())
}

fn dedup_points(raw: Vec<V3>) -> Vec<V3> {
    let mut out: Vec<V3> = Vec::with_capacity(raw.len());
    for pt in raw {
        if out.last().is_none_or(|prev| (pt - *prev).size() > ZERO_LEN) {
            out.push(pt);
        }
    }
    out
}

enum SpineKind {
    Open,
    Closed,
}

fn compute_tangents(points: &[V3], kind: SpineKind) -> Result<Vec<V3>, SweepError> {
    let n = points.len();
    let mut tangents = Vec::with_capacity(n);
    let get = |idx: usize| {
        points
            .get(idx)
            .copied()
            .ok_or(SweepError::DegenerateSegment)
    };
    for idx in 0..n {
        let cur = get(idx)?;
        let tangent = match kind {
            SpineKind::Closed => {
                let u_in =
                    try_unit(cur - get((idx + n - 1) % n)?).ok_or(SweepError::DegenerateSegment)?;
                let u_out =
                    try_unit(get((idx + 1) % n)? - cur).ok_or(SweepError::DegenerateSegment)?;
                try_unit(u_in + u_out).unwrap_or(u_out)
            }
            SpineKind::Open if idx == 0 => {
                try_unit(get(1)? - cur).ok_or(SweepError::DegenerateSegment)?
            }
            SpineKind::Open if idx + 1 == n => {
                try_unit(cur - get(idx - 1)?).ok_or(SweepError::DegenerateSegment)?
            }
            SpineKind::Open => {
                let u_in = try_unit(cur - get(idx - 1)?).ok_or(SweepError::DegenerateSegment)?;
                let u_out = try_unit(get(idx + 1)? - cur).ok_or(SweepError::DegenerateSegment)?;
                try_unit(u_in + u_out).unwrap_or(u_out)
            }
        };
        tangents.push(tangent);
    }
    Ok(tangents)
}

fn initial_normal(tangent: V3) -> V3 {
    let ref_axis = if tangent.z.abs() < 0.9 { V3::Z } else { V3::X };
    try_unit(ref_axis - tangent * ref_axis.dot(tangent)).unwrap_or(V3::Y)
}

fn transport_normal(p_cur: V3, t_cur: V3, n_cur: V3, p_next: V3, t_next: V3) -> V3 {
    let v1 = p_next - p_cur;
    let c1 = v1.dot(v1);
    let (r_l, t_l) = if c1 > 1e-24 {
        (
            n_cur - v1 * (2.0 * v1.dot(n_cur) / c1),
            t_cur - v1 * (2.0 * v1.dot(t_cur) / c1),
        )
    } else {
        (n_cur, t_cur)
    };
    let v2 = t_next - t_l;
    let c2 = v2.dot(v2);
    let r_next = if c2 > 1e-24 {
        r_l - v2 * (2.0 * v2.dot(r_l) / c2)
    } else {
        r_l
    };
    try_unit(r_next - t_next * r_next.dot(t_next)).unwrap_or_else(|| initial_normal(t_next))
}

fn rotate_around(v: V3, axis: V3, angle: f64) -> V3 {
    let (sin, cos) = angle.sin_cos();
    v * cos + axis.cross(v) * sin + axis * (axis.dot(v) * (1.0 - cos))
}

fn close_holonomy(frames: &mut [BishopFrame]) {
    let (Some(first), Some(last)) = (frames.first().copied(), frames.last().copied()) else {
        return;
    };
    let (f_pos, f_tan, f_norm) = (v3(first.pos), v3(first.tangent), v3(first.normal));
    let n_back = transport_normal(
        v3(last.pos),
        v3(last.tangent),
        v3(last.normal),
        f_pos,
        f_tan,
    );
    let phi = n_back.cross(f_norm).dot(f_tan).atan2(n_back.dot(f_norm));
    if phi.abs() <= ZERO_LEN {
        return;
    }
    let mut lengths = Vec::with_capacity(frames.len());
    let mut acc = 0.0;
    lengths.push(0.0);
    for pair in frames.windows(2) {
        if let [a, b] = pair {
            acc += (v3(b.pos) - v3(a.pos)).size();
            lengths.push(acc);
        }
    }
    acc += (f_pos - v3(last.pos)).size();
    if acc <= ZERO_LEN {
        return;
    }
    for (frame, s) in frames.iter_mut().zip(lengths) {
        let (tan, norm) = (v3(frame.tangent), v3(frame.normal));
        let rotated = try_unit(rotate_around(norm, tan, phi * (s / acc))).unwrap_or(norm);
        frame.normal = arr(rotated);
        frame.binormal = arr(try_unit(tan.cross(rotated)).unwrap_or_else(|| v3(frame.binormal)));
    }
}

fn circumradius(a: V3, b: V3, c: V3) -> Option<f64> {
    let (u, v, w) = (b - a, c - b, c - a);
    let area2 = u.cross(w).size();
    if area2 <= ZERO_LEN {
        return None;
    }
    let r = (u.size() * v.size() * w.size()) / (2.0 * area2);
    (r.is_finite() && r > ZERO_LEN).then_some(r)
}

impl Spine {
    fn sample_v3(&self, chord_tol: f64) -> Result<Vec<V3>, SweepError> {
        if !chord_tol.is_finite() || chord_tol <= 0.0 {
            return Err(SweepError::InvalidTolerance);
        }
        if self.segments.is_empty() {
            return Err(SweepError::EmptySpine);
        }
        let start = v3(self.start);
        if !finite(start) {
            return Err(SweepError::NonFinite);
        }
        let mut raw = vec![start];
        let mut cur = start;
        for seg in &self.segments {
            match *seg {
                SpineSeg::Line { to } => {
                    let next = v3(to);
                    if !finite(next) {
                        return Err(SweepError::NonFinite);
                    }
                    if (next - cur).size() <= ZERO_LEN {
                        return Err(SweepError::DegenerateSegment);
                    }
                    raw.push(next);
                    cur = next;
                }
                SpineSeg::Arc3 { mid, to } => {
                    let next = v3(to);
                    sample_arc(cur, v3(mid), next, chord_tol, &mut raw)?;
                    cur = next;
                }
                SpineSeg::Cubic { c1, c2, to } => {
                    let next = v3(to);
                    sample_cubic(cur, v3(c1), v3(c2), next, chord_tol, &mut raw)?;
                    cur = next;
                }
            }
        }
        let mut points = dedup_points(raw);
        if self.closed {
            let last = points
                .last()
                .copied()
                .ok_or(SweepError::DegenerateSegment)?;
            if (last - start).size() > CLOSE_LOOP {
                return Err(SweepError::OpenClosedLoop);
            }
            points.pop();
            if points.len() < 3 {
                return Err(SweepError::DegenerateSegment);
            }
        } else if points.len() < 2 {
            return Err(SweepError::DegenerateSegment);
        }
        Ok(points)
    }

    pub fn sample(&self, chord_tol: f64) -> Result<Vec<[f64; 3]>, SweepError> {
        Ok(self.sample_v3(chord_tol)?.into_iter().map(arr).collect())
    }

    pub fn bishop_frames(&self, chord_tol: f64) -> Result<Vec<BishopFrame>, SweepError> {
        let points = self.sample_v3(chord_tol)?;
        let kind = if self.closed {
            SpineKind::Closed
        } else {
            SpineKind::Open
        };
        let tangents = compute_tangents(&points, kind)?;
        let mut frames = Vec::with_capacity(points.len());
        let p0 = points
            .first()
            .copied()
            .ok_or(SweepError::DegenerateSegment)?;
        let t0 = tangents
            .first()
            .copied()
            .ok_or(SweepError::DegenerateSegment)?;
        let n0 = initial_normal(t0);
        let b0 = try_unit(t0.cross(n0)).ok_or(SweepError::DegenerateSegment)?;
        frames.push(BishopFrame {
            pos: arr(p0),
            tangent: arr(t0),
            normal: arr(n0),
            binormal: arr(b0),
        });
        for idx in 1..points.len() {
            let prev = frames
                .last()
                .copied()
                .ok_or(SweepError::DegenerateSegment)?;
            let pos = points
                .get(idx)
                .copied()
                .ok_or(SweepError::DegenerateSegment)?;
            let tangent = tangents
                .get(idx)
                .copied()
                .ok_or(SweepError::DegenerateSegment)?;
            let normal = transport_normal(
                v3(prev.pos),
                v3(prev.tangent),
                v3(prev.normal),
                pos,
                tangent,
            );
            let binormal = try_unit(tangent.cross(normal)).ok_or(SweepError::DegenerateSegment)?;
            frames.push(BishopFrame {
                pos: arr(pos),
                tangent: arr(tangent),
                normal: arr(normal),
                binormal: arr(binormal),
            });
        }
        if self.closed {
            close_holonomy(&mut frames);
        }
        Ok(frames)
    }

    #[must_use]
    pub fn min_bend_radius(&self, chord_tol: f64) -> Option<f64> {
        let points = self.sample_v3(chord_tol).ok()?;
        let n = points.len();
        let mut min_r: Option<f64> = None;
        let mut record = |a: V3, b: V3, c: V3| {
            if let Some(r) = circumradius(a, b, c) {
                min_r = Some(min_r.map_or(r, |prev| prev.min(r)));
            }
        };
        if self.closed && n >= 3 {
            for idx in 0..n {
                let (Some(&a), Some(&b), Some(&c)) = (
                    points.get(idx),
                    points.get((idx + 1) % n),
                    points.get((idx + 2) % n),
                ) else {
                    continue;
                };
                record(a, b, c);
            }
        } else {
            for triple in points.windows(3) {
                if let [a, b, c] = triple {
                    record(*a, *b, *c);
                }
            }
        }
        min_r
    }
}

impl SweepProfile {
    pub fn max_radius(&self) -> Result<f64, SweepError> {
        match self {
            Self::Circle { radius, sides } => {
                if !radius.is_finite() || *radius <= 0.0 || *sides < 3 {
                    return Err(SweepError::InvalidProfile(
                        "circle requires finite positive radius and sides >= 3",
                    ));
                }
                Ok(*radius)
            }
            Self::Tube {
                outer_r,
                inner_r,
                sides,
            } => {
                if !outer_r.is_finite()
                    || !inner_r.is_finite()
                    || *inner_r <= 0.0
                    || *outer_r <= *inner_r
                    || *sides < 3
                {
                    return Err(SweepError::InvalidProfile(
                        "tube requires 0 < inner_r < outer_r and sides >= 3",
                    ));
                }
                Ok(*outer_r)
            }
            Self::Rect {
                width,
                height,
                fillet_r,
            } => {
                if !width.is_finite()
                    || *width <= 0.0
                    || !height.is_finite()
                    || *height <= 0.0
                    || !fillet_r.is_finite()
                    || *fillet_r < 0.0
                    || *fillet_r > width.min(*height) * 0.5
                {
                    return Err(SweepError::InvalidProfile(
                        "rect requires positive width/height and 0 <= fillet_r <= min/2",
                    ));
                }
                Ok((width * 0.5 - fillet_r).hypot(height * 0.5 - fillet_r) + fillet_r)
            }
            Self::Polygon { points } => {
                if points.len() < 3
                    || points
                        .iter()
                        .any(|p| !p[0].is_finite() || !p[1].is_finite())
                {
                    return Err(SweepError::InvalidProfile(
                        "polygon requires at least 3 finite vertices",
                    ));
                }
                if signed_area_2d(points).abs() <= ZERO_LEN {
                    return Err(SweepError::InvalidProfile("polygon has zero area"));
                }
                Ok(points.iter().map(|p| p[0].hypot(p[1])).fold(0.0, f64::max))
            }
        }
    }

    pub fn loops(&self) -> Result<ProfileLoops, SweepError> {
        let _ = self.max_radius()?;
        let (outer, inner) = match self {
            Self::Circle { radius, sides } => (circle_ring(*radius, *sides), None),
            Self::Tube {
                outer_r,
                inner_r,
                sides,
            } => (
                circle_ring(*outer_r, *sides),
                Some(circle_ring(*inner_r, *sides)),
            ),
            Self::Rect {
                width,
                height,
                fillet_r,
            } => (rounded_rect(*width, *height, *fillet_r), None),
            Self::Polygon { points } => {
                let mut outer = points.clone();
                if signed_area_2d(&outer) < 0.0 {
                    outer.reverse();
                }
                (outer, None)
            }
        };
        Ok(ProfileLoops { outer, inner })
    }
}
