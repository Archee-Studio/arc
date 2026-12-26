use std::f64::consts::TAU;

use crate::arc::Arc;
use crate::piece::{MERGE, Piece};
use crate::segment::Point;
use crate::shape::{Circle, Polyline, Shape, Vertex};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Line,
    Arc,
    Polyline,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Closure {
    Open,
    Closed,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Path {
    pub(crate) pieces: Vec<Piece>,
    pub(crate) closed: bool,
    pub(crate) kind: Kind,
}

pub(crate) fn count(n: usize) -> f64 {
    f64::from(u32::try_from(n).unwrap_or(u32::MAX))
}

impl Path {
    pub(crate) fn of(shape: &Shape) -> Self {
        let (pieces, closed, kind) = match shape {
            Shape::Line(s) => (vec![Piece::Line(*s)], false, Kind::Line),
            Shape::Circle(Circle { center, radius }) => (
                vec![Piece::Round {
                    center: *center,
                    radius: *radius,
                    start: 0.0,
                    sweep: TAU,
                }],
                true,
                Kind::Arc,
            ),
            Shape::Arc(a) => (
                vec![Piece::Round {
                    center: a.center,
                    radius: a.radius,
                    start: a.start,
                    sweep: a.sweep(),
                }],
                false,
                Kind::Arc,
            ),
            Shape::Polyline(p) => (polyline_pieces(p), p.closed, Kind::Polyline),
        };
        Self {
            pieces,
            closed,
            kind,
        }
    }

    pub(crate) fn with(&self, pieces: Vec<Piece>, closure: Closure) -> Self {
        Self {
            pieces,
            closed: closure == Closure::Closed,
            kind: self.kind,
        }
    }

    pub(crate) fn closure(&self) -> Closure {
        if self.closed {
            Closure::Closed
        } else {
            Closure::Open
        }
    }

    pub(crate) fn len(&self) -> f64 {
        count(self.pieces.len())
    }

    pub(crate) fn reversed(&self) -> Self {
        let pieces = self.pieces.iter().rev().map(|p| p.reversed()).collect();
        self.with(pieces, self.closure())
    }

    pub(crate) fn start_point(&self) -> Option<Point> {
        self.pieces.first().map(|p| p.start_point())
    }

    pub(crate) fn end_point(&self) -> Option<Point> {
        self.pieces.last().map(|p| p.end_point())
    }

    pub(crate) fn nearest(&self, p: Point) -> Option<(usize, f64, Point, f64)> {
        let mut best: Option<(usize, f64, Point, f64)> = None;
        for (i, piece) in self.pieces.iter().enumerate() {
            let (t, q) = piece.nearest(p);
            let d_sq = p.distance_sq(q);
            if best.is_none_or(|b| d_sq < b.3) {
                best = Some((i, count(i) + t, q, d_sq));
            }
        }
        best.map(|(i, s, q, d_sq)| (i, s, q, d_sq.sqrt()))
    }

    pub(crate) fn slice(&self, s0: f64, s1: f64) -> Vec<Piece> {
        if self.pieces.is_empty() || s1 <= s0 {
            return Vec::new();
        }
        #[expect(
            clippy::as_conversions,
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "clamped to [0, pieces.len()] before converting to slice indices"
        )]
        let (start_idx, end_idx) = (
            s0.floor().max(0.0).min(count(self.pieces.len())) as usize,
            s1.ceil().max(0.0).min(count(self.pieces.len())) as usize,
        );
        let mut out = Vec::with_capacity(end_idx.saturating_sub(start_idx));
        if let Some(window) = self.pieces.get(start_idx..end_idx) {
            for (offset, piece) in window.iter().enumerate() {
                let base = count(start_idx + offset);
                let (lo, hi) = (s0.max(base) - base, s1.min(base + 1.0) - base);
                if hi > lo && piece.length() * (hi - lo) > crate::EPSILON {
                    out.push(piece.slice(lo, hi));
                }
            }
        }
        out
    }

    pub(crate) fn forward(&self, s0: f64, s1: f64) -> Vec<Piece> {
        if s1 >= s0 {
            self.slice(s0, s1)
        } else {
            let mut out = self.slice(s0, self.len());
            out.extend(self.slice(0.0, s1));
            out
        }
    }

    pub(crate) fn shape_of(&self, pieces: &[Piece], closure: Closure) -> Option<Shape> {
        let first = pieces.first()?;
        match (self.kind, first) {
            (Kind::Line, Piece::Line(s)) => Some(Shape::Line(*s)),
            (
                Kind::Arc,
                Piece::Round {
                    center,
                    radius,
                    start,
                    ..
                },
            ) => {
                let total = pieces.iter().fold(0.0, |sum, p| match p {
                    Piece::Round { sweep, .. } => sum + sweep,
                    Piece::Line(_) => sum,
                });
                let (from, to) = if total > 0.0 {
                    (*start, start + total)
                } else {
                    (start + total, *start)
                };
                Some(Shape::Arc(Arc {
                    center: *center,
                    radius: *radius,
                    start: from,
                    end: to,
                }))
            }
            (Kind::Polyline, _) => Some(Shape::Polyline(polyline_of(pieces, closure))),
            _ => None,
        }
    }
}

fn polyline_pieces(p: &Polyline) -> Vec<Piece> {
    let n = p.vertices.len();
    if n < 2 {
        return Vec::new();
    }
    let spans = if p.closed { n } else { n - 1 };
    let mut pieces = Vec::with_capacity(spans);
    for i in 0..spans {
        if let (Some(a), Some(b)) = (p.vertices.get(i), p.vertices.get((i + 1) % n))
            && let Some(piece) = Piece::bulged(a.at, b.at, a.bulge)
        {
            pieces.push(piece);
        }
    }
    pieces
}

fn bulge_of(piece: Piece) -> f64 {
    match piece {
        Piece::Line(_) => 0.0,
        Piece::Round { sweep, .. } => (sweep / 4.0).tan(),
    }
}

fn polyline_of(pieces: &[Piece], closure: Closure) -> Polyline {
    let closed = closure == Closure::Closed;
    let mut vertices = Vec::with_capacity(pieces.len() + usize::from(!closed));
    for p in pieces {
        vertices.push(Vertex {
            at: p.start_point(),
            bulge: bulge_of(*p),
        });
    }
    if !closed && let Some(last) = pieces.last() {
        vertices.push(Vertex {
            at: last.end_point(),
            bulge: 0.0,
        });
    }
    Polyline { vertices, closed }
}

pub(crate) fn push_unique(points: &mut Vec<Point>, p: Point) {
    let merge_sq = MERGE * MERGE;
    if !points.iter().any(|q| q.distance_sq(p) <= merge_sq) {
        points.push(p);
    }
}

pub(crate) struct PointDeduper {
    points: Vec<Point>,
    grid: Option<SpatialHash>,
    overflow: bool,
}

const SPATIAL_THRESHOLD: usize = 32;
const MAX_GRID_COORD: f64 = 1.0e10;

struct SpatialHash {
    slots: Vec<(i64, i64, u32)>,
    mask: usize,
    occupied: usize,
    next: Vec<u32>,
}

impl SpatialHash {
    fn new(cap_points: usize) -> Self {
        let table_len = (cap_points.saturating_mul(2)).next_power_of_two().max(64);
        Self {
            slots: vec![(0, 0, 0); table_len],
            mask: table_len - 1,
            occupied: 0,
            next: Vec::with_capacity(cap_points),
        }
    }

    #[inline]
    fn cell(p: Point) -> Option<(i64, i64)> {
        if p.x.abs() > MAX_GRID_COORD || p.y.abs() > MAX_GRID_COORD {
            return None;
        }
        #[expect(
            clippy::as_conversions,
            clippy::cast_possible_truncation,
            reason = "coordinates are bounded by MAX_GRID_COORD (1e10 / 1e-8 = 1e18 < i64::MAX)"
        )]
        Some(((p.x / MERGE).floor() as i64, (p.y / MERGE).floor() as i64))
    }

    #[inline]
    fn hash_cell(cx: i64, cy: i64) -> usize {
        let h = cx.cast_unsigned().wrapping_mul(0x9E37_79B9_7F4A_7C15)
            ^ cy.cast_unsigned().wrapping_mul(0xBF58_476D_1CE4_E5B9);
        #[expect(
            clippy::as_conversions,
            clippy::cast_possible_truncation,
            reason = "hash truncation to usize index is intentional before bitmasking"
        )]
        {
            (h ^ (h >> 32)) as usize
        }
    }

    fn grow(&mut self) {
        let new_len = self.slots.len().saturating_mul(2).max(64);
        let new_mask = new_len - 1;
        let mut new_slots = vec![(0_i64, 0_i64, 0_u32); new_len];
        for &(cx, cy, head) in &self.slots {
            if head == 0 {
                continue;
            }
            let mut idx = Self::hash_cell(cx, cy) & new_mask;
            while let Some(slot) = new_slots.get_mut(idx) {
                if slot.2 == 0 {
                    *slot = (cx, cy, head);
                    break;
                }
                idx = (idx + 1) & new_mask;
            }
        }
        self.slots = new_slots;
        self.mask = new_mask;
    }

    fn contains_near(&self, points: &[Point], p: Point, cx: i64, cy: i64) -> bool {
        let merge_sq = MERGE * MERGE;
        for dy in -1_i64..=1 {
            for dx in -1_i64..=1 {
                let (nx, ny) = (cx + dx, cy + dy);
                let mut idx = Self::hash_cell(nx, ny) & self.mask;
                while let Some(&(sx, sy, head)) = self.slots.get(idx) {
                    if head == 0 {
                        break;
                    }
                    if sx == nx && sy == ny {
                        let mut cur = head;
                        while cur > 0 {
                            let pi = usize::try_from(cur - 1).unwrap_or(usize::MAX);
                            if points.get(pi).is_some_and(|q| q.distance_sq(p) <= merge_sq) {
                                return true;
                            }
                            cur = self.next.get(pi).copied().unwrap_or(0);
                        }
                        break;
                    }
                    idx = (idx + 1) & self.mask;
                }
            }
        }
        false
    }

    fn insert(&mut self, cx: i64, cy: i64, point_idx: usize) {
        if self.occupied.saturating_mul(4) >= self.slots.len().saturating_mul(3) {
            self.grow();
        }
        let Ok(entry) = u32::try_from(point_idx.saturating_add(1)) else {
            return;
        };
        let mut idx = Self::hash_cell(cx, cy) & self.mask;
        while let Some(slot) = self.slots.get_mut(idx) {
            if slot.2 == 0 {
                *slot = (cx, cy, entry);
                self.occupied += 1;
                self.next.push(0);
                return;
            }
            if slot.0 == cx && slot.1 == cy {
                let prev = slot.2;
                slot.2 = entry;
                self.next.push(prev);
                return;
            }
            idx = (idx + 1) & self.mask;
        }
    }
}

impl PointDeduper {
    pub(crate) fn new() -> Self {
        Self {
            points: Vec::new(),
            grid: None,
            overflow: false,
        }
    }

    pub(crate) fn push(&mut self, p: Point) {
        if let Some(grid) = &mut self.grid {
            if let Some((cx, cy)) = SpatialHash::cell(p) {
                if !grid.contains_near(&self.points, p, cx, cy) {
                    let idx = self.points.len();
                    self.points.push(p);
                    grid.insert(cx, cy, idx);
                }
                return;
            }
            self.grid = None;
            self.overflow = true;
        }
        let before = self.points.len();
        push_unique(&mut self.points, p);
        if !self.overflow && self.points.len() > before && self.points.len() >= SPATIAL_THRESHOLD {
            let mut grid = SpatialHash::new(self.points.len() * 2);
            let mut ok = true;
            for (i, &pt) in self.points.iter().enumerate() {
                if let Some((cx, cy)) = SpatialHash::cell(pt) {
                    grid.insert(cx, cy, i);
                } else {
                    ok = false;
                    break;
                }
            }
            if ok {
                self.grid = Some(grid);
            } else {
                self.overflow = true;
            }
        }
    }

    pub(crate) fn into_vec(self) -> Vec<Point> {
        self.points
    }
}
