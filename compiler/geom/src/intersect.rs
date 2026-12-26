use std::f64::consts::TAU;

use crate::EPSILON;
use crate::boxes::BBox;
use crate::bvh::Bvh;
use crate::path::PointDeduper;
use crate::piece::{MERGE, Piece};
use crate::segment::{Point, Segment};
use crate::shape::Shape;

#[derive(Debug, Clone, Copy)]
pub(crate) struct HitPts {
    pts: [Point; 2],
    len: usize,
}

impl HitPts {
    const EMPTY: Self = Self {
        pts: [Point::new(0.0, 0.0); 2],
        len: 0,
    };

    const fn one(a: Point) -> Self {
        Self {
            pts: [a, Point::new(0.0, 0.0)],
            len: 1,
        }
    }

    const fn two(a: Point, b: Point) -> Self {
        Self {
            pts: [a, b],
            len: 2,
        }
    }

    fn push(&mut self, p: Point) {
        if let Some(slot) = self.pts.get_mut(self.len) {
            *slot = p;
            self.len += 1;
        }
    }

    fn as_slice(&self) -> &[Point] {
        self.pts.get(..self.len).unwrap_or(&[])
    }
}

impl IntoIterator for HitPts {
    type Item = Point;
    type IntoIter = std::iter::Take<std::array::IntoIter<Point, 2>>;

    fn into_iter(self) -> Self::IntoIter {
        self.pts.into_iter().take(self.len)
    }
}

#[derive(Debug, Clone, Copy)]
struct SharedPts {
    pts: [Point; 4],
    len: usize,
}

impl IntoIterator for SharedPts {
    type Item = Point;
    type IntoIter = std::iter::Take<std::array::IntoIter<Point, 4>>;

    fn into_iter(self) -> Self::IntoIter {
        self.pts.into_iter().take(self.len)
    }
}

fn line_line(p: Segment, q: Segment) -> HitPts {
    let r = (p.b.x - p.a.x, p.b.y - p.a.y);
    let s = (q.b.x - q.a.x, q.b.y - q.a.y);
    let r2 = r.0.mul_add(r.0, r.1 * r.1);
    let s2 = s.0.mul_add(s.0, s.1 * s.1);
    let t = if r2 > 1e-150 && r2 < 1e150 && s2 > 1e-150 && s2 < 1e150 {
        let cross = r.0 * s.1 - r.1 * s.0;
        if !cross.is_finite() || cross * cross <= (EPSILON * EPSILON) * r2 * s2 {
            return HitPts::EMPTY;
        }
        ((q.a.x - p.a.x) * s.1 - (q.a.y - p.a.y) * s.0) / cross
    } else {
        let r_len = if r2 > 1e-300 && r2 < 1e300 {
            r2.sqrt()
        } else {
            r.0.hypot(r.1)
        };
        let s_len = if s2 > 1e-300 && s2 < 1e300 {
            s2.sqrt()
        } else {
            s.0.hypot(s.1)
        };
        if r_len == 0.0 || s_len == 0.0 || !r_len.is_finite() || !s_len.is_finite() {
            return HitPts::EMPTY;
        }
        let (urx, ury) = (r.0 / r_len, r.1 / r_len);
        let (usx, usy) = (s.0 / s_len, s.1 / s_len);
        let sin_angle = urx * usy - ury * usx;
        if !sin_angle.is_finite() || sin_angle.abs() <= EPSILON {
            return HitPts::EMPTY;
        }
        ((q.a.x - p.a.x) * usy - (q.a.y - p.a.y) * usx) / (sin_angle * r_len)
    };
    let pt = Point::new(p.a.x + t * r.0, p.a.y + t * r.1);
    if !pt.x.is_finite() || !pt.y.is_finite() {
        return HitPts::EMPTY;
    }
    HitPts::one(pt)
}

fn line_circle(s: Segment, center: Point, radius: f64) -> HitPts {
    let length = s.length();
    if length <= EPSILON || !length.is_finite() || radius <= 0.0 || !radius.is_finite() {
        return HitPts::EMPTY;
    }
    let (dx, dy) = ((s.b.x - s.a.x) / length, (s.b.y - s.a.y) / length);
    let along = (center.x - s.a.x) * dx + (center.y - s.a.y) * dy;
    let foot = Point::new(s.a.x + along * dx, s.a.y + along * dy);
    let height = foot.distance(center);
    let slack = EPSILON * radius.max(1.0);
    if height > radius + slack {
        return HitPts::EMPTY;
    }
    let ratio = (height / radius).min(1.0);
    let half = radius * ((1.0 - ratio) * (1.0 + ratio)).max(0.0).sqrt();
    if half + half <= MERGE {
        if height > EPSILON {
            let scale = radius / height;
            return HitPts::one(Point::new(
                center.x + (foot.x - center.x) * scale,
                center.y + (foot.y - center.y) * scale,
            ));
        }
        return HitPts::one(foot);
    }
    HitPts::two(
        Point::new(foot.x - half * dx, foot.y - half * dy),
        Point::new(foot.x + half * dx, foot.y + half * dy),
    )
}

fn circle_circle(c1: Point, r1: f64, c2: Point, r2: f64) -> HitPts {
    let swapped = r1 > r2;
    let ((c1, r1), (c2, r2)) = if swapped {
        ((c2, r2), (c1, r1))
    } else {
        ((c1, r1), (c2, r2))
    };
    if r2 <= 0.0 || !r2.is_finite() {
        return HitPts::EMPTY;
    }
    let slack = EPSILON * r2.max(1.0);
    let dx = c2.x - c1.x;
    let dy = c2.y - c1.y;
    let d_sq = dx.mul_add(dx, dy * dy);
    let max_sum = r1 + r2 + slack;
    let min_diff = (r2 - r1 - slack).max(0.0);
    if d_sq.is_finite()
        && max_sum < 1e150
        && (d_sq > max_sum * max_sum || d_sq < min_diff * min_diff)
    {
        return HitPts::EMPTY;
    }
    let d = c1.distance(c2);
    if d <= EPSILON || !d.is_finite() {
        return HitPts::EMPTY;
    }
    if d > r1 + r2 + slack || d < r2 - r1 - slack {
        return HitPts::EMPTY;
    }
    let scale = r2.max(d);
    let (sr1, sr2, sd) = (r1 / scale, r2 / scale, d / scale);
    let sa = ((sd - sr2) * (sd + sr2) + sr1 * sr1) / (2.0 * sd);
    let sh2 = (sr1 - sa) * (sr1 + sa);
    let a = sa * scale;
    let (ux, uy) = ((c2.x - c1.x) / d, (c2.y - c1.y) / d);
    let mid = Point::new(c1.x + a * ux, c1.y + a * uy);
    let h = scale * sh2.max(0.0).sqrt();
    if h <= slack {
        return HitPts::one(mid);
    }
    let p0 = Point::new(mid.x - h * uy, mid.y + h * ux);
    let p1 = Point::new(mid.x + h * uy, mid.y - h * ux);
    if swapped {
        HitPts::two(p1, p0)
    } else {
        HitPts::two(p0, p1)
    }
}

pub(crate) fn curve_points(p: &Piece, q: &Piece) -> HitPts {
    match (p, q) {
        (Piece::Line(a), Piece::Line(b)) => line_line(*a, *b),
        (Piece::Line(s), Piece::Round { center, radius, .. })
        | (Piece::Round { center, radius, .. }, Piece::Line(s)) => {
            line_circle(*s, *center, *radius)
        }
        (
            Piece::Round {
                center: c1,
                radius: r1,
                ..
            },
            Piece::Round {
                center: c2,
                radius: r2,
                ..
            },
        ) => circle_circle(*c1, *r1, *c2, *r2),
    }
}

pub(crate) fn piece_hits(p: &Piece, q: &Piece) -> HitPts {
    let raw = curve_points(p, q);
    let mut hits = [(0.0_f64, Point::new(0.0, 0.0)); 2];
    let mut len = 0_usize;
    for &pt in raw.as_slice() {
        if q.contains(q.param(pt, 0.5)) {
            let t = p.param(pt, 0.5);
            if p.contains(t)
                && let Some(slot) = hits.get_mut(len)
            {
                *slot = (t, pt);
                len += 1;
            }
        }
    }
    if len == 2
        && let (Some(a), Some(b)) = (hits.first(), hits.get(1))
        && a.0.total_cmp(&b.0).is_gt()
    {
        hits.swap(0, 1);
    }
    let mut out = HitPts::EMPTY;
    for &(_, pt) in hits.get(..len).unwrap_or(&[]) {
        out.push(pt);
    }
    out
}

fn same_curve(p: &Piece, q: &Piece) -> bool {
    let merge_sq = MERGE * MERGE;
    match (p, q) {
        (Piece::Line(a), Piece::Line(b)) => {
            let line = Piece::Line(*a);
            [b.a, b.b]
                .iter()
                .all(|e| e.distance_sq(line.at(line.param(*e, 0.5))) <= merge_sq)
        }
        (
            Piece::Round {
                center: c1,
                radius: r1,
                ..
            },
            Piece::Round {
                center: c2,
                radius: r2,
                ..
            },
        ) => c1.distance_sq(*c2) <= merge_sq && (r1 - r2).abs() <= MERGE,
        _ => false,
    }
}

fn shared_ends(p: &Piece, q: &Piece) -> SharedPts {
    let mut out = SharedPts {
        pts: [Point::new(0.0, 0.0); 4],
        len: 0,
    };
    if !same_curve(p, q) {
        return out;
    }
    let on = |piece: &Piece, pt: Point| piece.contains(piece.param(pt, 0.5));
    let mut buf = [(0.0_f64, Point::new(0.0, 0.0)); 4];
    let mut count = 0_usize;
    let mut consider = |piece: &Piece| {
        if matches!(piece, Piece::Round { sweep, .. } if sweep.abs() >= TAU - EPSILON) {
            return;
        }
        for pt in [piece.start_point(), piece.end_point()] {
            if on(p, pt)
                && on(q, pt)
                && let Some(slot) = buf.get_mut(count)
            {
                *slot = (p.param(pt, 0.5), pt);
                count += 1;
            }
        }
    };
    consider(p);
    consider(q);
    if let Some(used) = buf.get_mut(..count) {
        for i in 1..used.len() {
            let mut j = i;
            while j > 0 {
                let swap = match (used.get(j - 1), used.get(j)) {
                    (Some(prev), Some(curr)) => curr.0.total_cmp(&prev.0).is_lt(),
                    _ => false,
                };
                if !swap {
                    break;
                }
                used.swap(j - 1, j);
                j -= 1;
            }
        }
        for (i, &(_, pt)) in used.iter().enumerate() {
            if let Some(slot) = out.pts.get_mut(i) {
                *slot = pt;
            }
        }
        out.len = count;
    }
    out
}

#[must_use]
pub fn intersections(a: &Shape, b: &Shape) -> Vec<Point> {
    if a.validate().is_err() || b.validate().is_err() {
        return Vec::new();
    }
    let (pa, pb) = (a.path(), b.path());
    let mut out = PointDeduper::new();
    let na = pa.pieces.len();
    let nb = pb.pieces.len();
    if na == 0 || nb == 0 {
        return Vec::new();
    }
    if na == 1 && nb == 1 {
        if let (Some(p), Some(q)) = (pa.pieces.first(), pb.pieces.first()) {
            for hit in piece_hits(p, q).into_iter().chain(shared_ends(p, q)) {
                out.push(hit);
            }
        }
        return out.into_vec();
    }
    let boxes_a: Vec<BBox> = pa
        .pieces
        .iter()
        .map(|p| BBox::of_piece(*p).grown(MERGE))
        .collect();
    let boxes_b: Vec<BBox> = pb
        .pieces
        .iter()
        .map(|q| BBox::of_piece(*q).grown(MERGE))
        .collect();
    if na.saturating_mul(nb) < 64 {
        for (p, &ba) in pa.pieces.iter().zip(&boxes_a) {
            for (q, &bb) in pb.pieces.iter().zip(&boxes_b) {
                if !ba.intersects(bb) {
                    continue;
                }
                for hit in piece_hits(p, q).into_iter().chain(shared_ends(p, q)) {
                    out.push(hit);
                }
            }
        }
        return out.into_vec();
    }
    let bvh = Bvh::build(&boxes_b);
    let mut hits_b = Vec::new();
    for (p, &ba) in pa.pieces.iter().zip(&boxes_a) {
        hits_b.clear();
        bvh.query(ba, |j| {
            if boxes_b.get(j).is_some_and(|&bb| ba.intersects(bb)) {
                hits_b.push(j);
            }
            false
        });
        hits_b.sort_unstable();
        for &j in &hits_b {
            if let Some(q) = pb.pieces.get(j) {
                for hit in piece_hits(p, q).into_iter().chain(shared_ends(p, q)) {
                    out.push(hit);
                }
            }
        }
    }
    out.into_vec()
}

#[cfg(test)]
#[path = "intersect.test.rs"]
mod tests;
