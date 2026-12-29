use std::f64::consts::PI;

use crate::geom::error::GeomError;

const EPS: f64 = 1e-12;
const AREA_EPS: f64 = 1e-18;

pub type Bounds2 = ((f64, f64), (f64, f64));

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ProfileCorner {
    Sharp,
    Fillet { radius_m: f64 },
    Chamfer { dist_m: f64 },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProfilePt {
    pub x: f64,
    pub y: f64,
    pub corner: ProfileCorner,
}

impl ProfilePt {
    #[must_use]
    pub const fn sharp(x: f64, y: f64) -> Self {
        Self { x, y, corner: ProfileCorner::Sharp }
    }

    #[must_use]
    pub const fn fillet(x: f64, y: f64, radius_m: f64) -> Self {
        Self { x, y, corner: ProfileCorner::Fillet { radius_m } }
    }

    #[must_use]
    pub const fn chamfer(x: f64, y: f64, dist_m: f64) -> Self {
        Self { x, y, corner: ProfileCorner::Chamfer { dist_m } }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Profile2 {
    pub points: Vec<ProfilePt>,
    pub closed: bool,
}

impl Profile2 {
    #[must_use]
    pub const fn new(points: Vec<ProfilePt>, closed: bool) -> Self {
        Self { points, closed }
    }

    #[must_use]
    pub fn signed_area(&self) -> f64 {
        if !self.closed || self.points.len() < 3 {
            return 0.0;
        }
        let n = self.points.len();
        let mut sum = 0.0_f64;
        for i in 0..n {
            let j = (i + 1) % n;
            if let (Some(a), Some(b)) = (self.points.get(i), self.points.get(j)) {
                sum += a.x * b.y - b.x * a.y;
            }
        }
        0.5 * sum
    }

    pub fn ensure_ccw(&mut self) {
        if self.closed && self.signed_area() < 0.0 {
            self.points.reverse();
        }
    }

    pub fn bounds(&self) -> Result<Bounds2, GeomError> {
        let first = self.points.first().ok_or(GeomError::EmptyPointSet)?;
        if !first.x.is_finite() || !first.y.is_finite() {
            return Err(GeomError::NonFiniteValue);
        }
        let mut min_x = first.x;
        let mut min_y = first.y;
        let mut max_x = first.x;
        let mut max_y = first.y;
        for p in self.points.iter().skip(1) {
            if !p.x.is_finite() || !p.y.is_finite() {
                return Err(GeomError::NonFiniteValue);
            }
            min_x = min_x.min(p.x);
            min_y = min_y.min(p.y);
            max_x = max_x.max(p.x);
            max_y = max_y.max(p.y);
        }
        Ok(((min_x, min_y), (max_x, max_y)))
    }

    pub fn centroid(&self) -> Result<(f64, f64), GeomError> {
        if self.points.is_empty() {
            return Err(GeomError::EmptyPointSet);
        }
        for p in &self.points {
            if !p.x.is_finite() || !p.y.is_finite() {
                return Err(GeomError::NonFiniteValue);
            }
        }
        if !self.closed || self.points.len() < 3 {
            let mut sx = 0.0_f64;
            let mut sy = 0.0_f64;
            for p in &self.points {
                sx += p.x;
                sy += p.y;
            }
            let count = usize_to_f64(self.points.len())?;
            return Ok((sx / count, sy / count));
        }
        let n = self.points.len();
        let mut area2 = 0.0_f64;
        let mut cx = 0.0_f64;
        let mut cy = 0.0_f64;
        for i in 0..n {
            let j = (i + 1) % n;
            let a = self.points.get(i).ok_or(GeomError::IndexOverflow)?;
            let b = self.points.get(j).ok_or(GeomError::IndexOverflow)?;
            let cross = a.x * b.y - b.x * a.y;
            area2 += cross;
            cx += (a.x + b.x) * cross;
            cy += (a.y + b.y) * cross;
        }
        if area2.abs() <= AREA_EPS {
            return Err(GeomError::DegenerateProfile);
        }
        let inv = 1.0 / (3.0 * area2);
        Ok((cx * inv, cy * inv))
    }

    pub fn sample_points(&self, arc_segs: usize) -> Result<Vec<(f64, f64)>, GeomError> {
        if arc_segs == 0 {
            return Err(GeomError::InvalidSegmentCount { name: "arc_segs", value: arc_segs });
        }
        let n = self.points.len();
        let min_pts = if self.closed { 3 } else { 2 };
        if n < min_pts {
            return Err(GeomError::DegenerateProfile);
        }
        for p in &self.points {
            if !p.x.is_finite() || !p.y.is_finite() {
                return Err(GeomError::NonFiniteValue);
            }
            match p.corner {
                ProfileCorner::Sharp => {}
                ProfileCorner::Fillet { radius_m } => {
                    if !radius_m.is_finite() {
                        return Err(GeomError::NonFiniteValue);
                    }
                    if radius_m < 0.0 {
                        return Err(GeomError::NegativeDimension { name: "radius_m", value: radius_m });
                    }
                }
                ProfileCorner::Chamfer { dist_m } => {
                    if !dist_m.is_finite() {
                        return Err(GeomError::NonFiniteValue);
                    }
                    if dist_m < 0.0 {
                        return Err(GeomError::NegativeDimension { name: "dist_m", value: dist_m });
                    }
                }
            }
        }

        let edge_count = if self.closed { n } else { n - 1 };
        let mut edge_lens = Vec::with_capacity(edge_count);
        for i in 0..edge_count {
            let j = (i + 1) % n;
            let a = self.points.get(i).ok_or(GeomError::IndexOverflow)?;
            let b = self.points.get(j).ok_or(GeomError::IndexOverflow)?;
            let len = (b.x - a.x).hypot(b.y - a.y);
            if !len.is_finite() || len <= EPS {
                return Err(GeomError::DegenerateProfile);
            }
            edge_lens.push(len);
        }

        let mut setbacks = vec![0.0_f64; n];
        let mut corner_frames: Vec<Option<CornerFrame>> = vec![None; n];
        for i in 0..n {
            if !self.closed && (i == 0 || i + 1 == n) {
                continue;
            }
            let prev_idx = (i + n - 1) % n;
            let next_idx = (i + 1) % n;
            let p_prev = self.points.get(prev_idx).ok_or(GeomError::IndexOverflow)?;
            let p_curr = self.points.get(i).ok_or(GeomError::IndexOverflow)?;
            let p_next = self.points.get(next_idx).ok_or(GeomError::IndexOverflow)?;
            let len_in = edge_lens.get(prev_idx).copied().ok_or(GeomError::IndexOverflow)?;
            let len_out = edge_lens.get(i).copied().ok_or(GeomError::IndexOverflow)?;

            let u1 = ((p_prev.x - p_curr.x) / len_in, (p_prev.y - p_curr.y) / len_in);
            let u2 = ((p_next.x - p_curr.x) / len_out, (p_next.y - p_curr.y) / len_out);
            let dot = (u1.0 * u2.0 + u1.1 * u2.1).clamp(-1.0, 1.0);
            let theta = dot.acos();
            if theta <= 1e-6 || (PI - theta).abs() <= 1e-6 {
                continue;
            }
            let half = 0.5 * theta;
            let desired = match p_curr.corner {
                ProfileCorner::Sharp => 0.0,
                ProfileCorner::Fillet { radius_m } => {
                    if radius_m <= EPS { 0.0 } else { radius_m / half.tan() }
                }
                ProfileCorner::Chamfer { dist_m } => {
                    if dist_m <= EPS { 0.0 } else { dist_m }
                }
            };
            if desired > EPS {
                if let Some(slot) = setbacks.get_mut(i) {
                    *slot = desired;
                }
                if let Some(slot) = corner_frames.get_mut(i) {
                    *slot = Some(CornerFrame { u1, u2, half, kind: p_curr.corner });
                }
            }
        }

        let mut scales = vec![1.0_f64; n];
        for (i, &len) in edge_lens.iter().enumerate() {
            let j = (i + 1) % n;
            let ti = setbacks.get(i).copied().ok_or(GeomError::IndexOverflow)?;
            let tj = setbacks.get(j).copied().ok_or(GeomError::IndexOverflow)?;
            let s = edge_setback_scale(ti, tj, len);
            if s < 1.0 {
                if let Some(si) = scales.get_mut(i) {
                    *si = si.min(s);
                }
                if let Some(sj) = scales.get_mut(j) {
                    *sj = sj.min(s);
                }
            }
        }

        let mut sampled: Vec<(f64, f64)> = Vec::with_capacity(n * (arc_segs + 1));
        for i in 0..n {
            let p = self.points.get(i).ok_or(GeomError::IndexOverflow)?;
            let t_raw = setbacks.get(i).copied().ok_or(GeomError::IndexOverflow)?;
            let sc = scales.get(i).copied().ok_or(GeomError::IndexOverflow)?;
            let t_eff = t_raw * sc;
            let frame_opt = corner_frames.get(i).copied().ok_or(GeomError::IndexOverflow)?;
            match frame_opt {
                Some(frame) if t_eff > EPS => {
                    let p_in = (p.x + frame.u1.0 * t_eff, p.y + frame.u1.1 * t_eff);
                    let p_out = (p.x + frame.u2.0 * t_eff, p.y + frame.u2.1 * t_eff);
                    match frame.kind {
                        ProfileCorner::Chamfer { .. } => {
                            push_unique(&mut sampled, p_in);
                            push_unique(&mut sampled, p_out);
                        }
                        ProfileCorner::Fillet { .. } => {
                            let r_eff = t_eff * frame.half.tan();
                            let bx = frame.u1.0 + frame.u2.0;
                            let by = frame.u1.1 + frame.u2.1;
                            let blen = bx.hypot(by);
                            if blen <= EPS || r_eff <= EPS {
                                push_unique(&mut sampled, (p.x, p.y));
                                continue;
                            }
                            let d_c = r_eff / frame.half.sin();
                            let cx = p.x + (bx / blen) * d_c;
                            let cy = p.y + (by / blen) * d_c;
                            let a0 = (p_in.1 - cy).atan2(p_in.0 - cx);
                            let a1 = (p_out.1 - cy).atan2(p_out.0 - cx);
                            let da = wrap_angle_pi(a1 - a0);
                            let segs_f = usize_to_f64(arc_segs)?;
                            for k in 0..=arc_segs {
                                let t = usize_to_f64(k)? / segs_f;
                                let (s, c) = (a0 + da * t).sin_cos();
                                push_unique(&mut sampled, (cx + r_eff * c, cy + r_eff * s));
                            }
                        }
                        ProfileCorner::Sharp => push_unique(&mut sampled, (p.x, p.y)),
                    }
                }
                _ => push_unique(&mut sampled, (p.x, p.y)),
            }
        }

        if self.closed
            && sampled.len() > 2
            && let (Some(first), Some(last)) = (sampled.first().copied(), sampled.last().copied())
            && (first.0 - last.0).hypot(first.1 - last.1) <= EPS
        {
            let _ = sampled.pop();
        }

        if self.closed {
            if sampled.len() < 3 {
                return Err(GeomError::DegenerateProfile);
            }
        } else if sampled.len() < 2 {
            return Err(GeomError::DegenerateProfile);
        }

        if has_self_intersection(&sampled, self.closed) {
            return Err(GeomError::SelfIntersectingProfile);
        }
        if self.closed && polygon_signed_area(&sampled).abs() <= AREA_EPS {
            return Err(GeomError::DegenerateProfile);
        }
        Ok(sampled)
    }
}

#[derive(Clone, Copy)]
struct CornerFrame {
    u1: (f64, f64),
    u2: (f64, f64),
    half: f64,
    kind: ProfileCorner,
}

fn push_unique(out: &mut Vec<(f64, f64)>, pt: (f64, f64)) {
    if let Some(prev) = out.last()
        && (prev.0 - pt.0).hypot(prev.1 - pt.1) <= EPS
    {
        return;
    }
    out.push(pt);
}

fn wrap_angle_pi(mut a: f64) -> f64 {
    let two_pi = 2.0 * PI;
    while a > PI {
        a -= two_pi;
    }
    while a < -PI {
        a += two_pi;
    }
    a
}

pub fn polygon_signed_area(pts: &[(f64, f64)]) -> f64 {
    let n = pts.len();
    if n < 3 {
        return 0.0;
    }
    let mut sum = 0.0_f64;
    for i in 0..n {
        let j = (i + 1) % n;
        if let (Some(a), Some(b)) = (pts.get(i), pts.get(j)) {
            sum += a.0 * b.1 - b.0 * a.1;
        }
    }
    0.5 * sum
}

pub(crate) fn cross2(o: (f64, f64), a: (f64, f64), b: (f64, f64)) -> f64 {
    (a.0 - o.0) * (b.1 - o.1) - (a.1 - o.1) * (b.0 - o.0)
}

fn on_segment(a: (f64, f64), b: (f64, f64), p: (f64, f64)) -> bool {
    p.0 >= a.0.min(b.0) - EPS
        && p.0 <= a.0.max(b.0) + EPS
        && p.1 >= a.1.min(b.1) - EPS
        && p.1 <= a.1.max(b.1) + EPS
}

pub fn segments_intersect(
    a1: (f64, f64),
    a2: (f64, f64),
    b1: (f64, f64),
    b2: (f64, f64),
) -> bool {
    let d1 = cross2(b1, b2, a1);
    let d2 = cross2(b1, b2, a2);
    let d3 = cross2(a1, a2, b1);
    let d4 = cross2(a1, a2, b2);
    if ((d1 > EPS && d2 < -EPS) || (d1 < -EPS && d2 > EPS))
        && ((d3 > EPS && d4 < -EPS) || (d3 < -EPS && d4 > EPS))
    {
        return true;
    }
    if d1.abs() <= EPS && on_segment(b1, b2, a1) {
        return true;
    }
    if d2.abs() <= EPS && on_segment(b1, b2, a2) {
        return true;
    }
    if d3.abs() <= EPS && on_segment(a1, a2, b1) {
        return true;
    }
    if d4.abs() <= EPS && on_segment(a1, a2, b2) {
        return true;
    }
    false
}

fn has_self_intersection(pts: &[(f64, f64)], closed: bool) -> bool {
    let n = pts.len();
    let edge_count = if closed { n } else { n.saturating_sub(1) };
    for i in 0..edge_count {
        let i_next = (i + 1) % n;
        let (Some(&a1), Some(&a2)) = (pts.get(i), pts.get(i_next)) else {
            return true;
        };
        for j in (i + 1)..edge_count {
            if j == i || j == i_next || (closed && (j + 1) % n == i) {
                continue;
            }
            let j_next = (j + 1) % n;
            let (Some(&b1), Some(&b2)) = (pts.get(j), pts.get(j_next)) else {
                return true;
            };
            if segments_intersect(a1, a2, b1, b2) {
                return true;
            }
        }
    }
    false
}

pub(crate) fn edge_setback_scale(ti: f64, tj: f64, len: f64) -> f64 {
    let sum = ti + tj;
    let limit = 0.98 * len;
    if sum > limit && sum > EPS { limit / sum } else { 1.0 }
}

pub(crate) fn usize_to_f64(n: usize) -> Result<f64, GeomError> {
    u32::try_from(n).ok().map(f64::from).ok_or(GeomError::IndexOverflow)
}

pub(crate) fn usize_to_u32(n: usize) -> Result<u32, GeomError> {
    u32::try_from(n).ok().ok_or(GeomError::IndexOverflow)
}

pub(crate) fn u32_to_usize(n: u32) -> Result<usize, GeomError> {
    usize::try_from(n).ok().ok_or(GeomError::IndexOverflow)
}
