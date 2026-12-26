use crate::EPSILON;
use crate::boxes::BBox;
use crate::piece::Piece;
use crate::segment::{Point, Segment, point_segment_distance_sq, segment_intersection};

const POINT: f64 = EPSILON;
pub(crate) const EPSILON_SQ: f64 = EPSILON * EPSILON;

#[derive(Debug, Clone, Copy)]
pub(crate) struct Edge {
    pub(crate) segment: Segment,
    pub(crate) bounds: BBox,
    pub(crate) length: f64,
    pub(crate) ux: f64,
    pub(crate) uy: f64,
}

impl Edge {
    pub(crate) fn new(segment: Segment) -> Self {
        let length = segment.length();
        let (ux, uy) = if length > 0.0 {
            (
                (segment.b.x - segment.a.x) / length,
                (segment.b.y - segment.a.y) / length,
            )
        } else {
            (0.0, 0.0)
        };
        Self {
            segment,
            bounds: BBox::of_segment(segment),
            length,
            ux,
            uy,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum Meeting {
    Apart,
    At { t: f64, through: bool },
    Along { from: f64, to: f64 },
}

pub(crate) fn meeting(s: Segment, e: Segment) -> Meeting {
    if s.length() <= POINT || e.length() <= POINT {
        return Meeting::Apart;
    }
    if let Some(hit) = segment_intersection(s, e) {
        let (ps, pe) = (Piece::Line(s), Piece::Line(e));
        let inside = |t: f64, piece: Piece| t > piece.slack() && t < 1.0 - piece.slack();
        return Meeting::At {
            t: hit.t,
            through: inside(hit.t, ps) && inside(hit.u, pe),
        };
    }
    let line = Piece::Line(s);
    let mut shared = [0.0_f64; 4];
    let mut len = 0_usize;
    for p in [e.a, e.b] {
        if point_segment_distance_sq(p, s) <= EPSILON_SQ
            && let Some(slot) = shared.get_mut(len)
        {
            *slot = line.param(p, 0.5).clamp(0.0, 1.0);
            len += 1;
        }
    }
    for (t, p) in [(0.0, s.a), (1.0, s.b)] {
        if point_segment_distance_sq(p, e) <= EPSILON_SQ
            && let Some(slot) = shared.get_mut(len)
        {
            *slot = t;
            len += 1;
        }
    }
    if len == 0 {
        return Meeting::Apart;
    }
    let Some(used) = shared.get_mut(..len) else {
        return Meeting::Apart;
    };
    used.sort_by(f64::total_cmp);
    match (used.first(), used.last()) {
        (Some(&from), Some(&to)) => Meeting::Along { from, to },
        _ => Meeting::Apart,
    }
}

pub(crate) fn crosses(p: Segment, q: Segment) -> bool {
    matches!(meeting(p, q), Meeting::At { through: true, .. })
}

pub(crate) fn hits_box(s: Segment, b: BBox) -> bool {
    let (dx, dy) = (s.b.x - s.a.x, s.b.y - s.a.y);
    let mut span = (0.0_f64, 1.0_f64);
    [
        (-dx, s.a.x - b.min.x),
        (dx, b.max.x - s.a.x),
        (-dy, s.a.y - b.min.y),
        (dy, b.max.y - s.a.y),
    ]
    .iter()
    .all(|&(p, q)| clip(&mut span, p, q))
}

fn clip(span: &mut (f64, f64), p: f64, q: f64) -> bool {
    if p == 0.0 {
        return q >= 0.0;
    }
    let t = q / p;
    if p < 0.0 {
        span.0 = span.0.max(t);
    } else {
        span.1 = span.1.min(t);
    }
    span.0 <= span.1
}

pub(crate) fn span_within(s: Segment, e: Edge, reach: f64) -> Option<(f64, f64)> {
    let discs = [e.segment.a, e.segment.b]
        .into_iter()
        .filter_map(|c| in_disc(s, c, reach));
    let strip = in_strip(s, e, reach);
    discs
        .chain(strip)
        .reduce(|(a, b), (c, d)| (a.min(c), b.max(d)))
}

fn in_disc(s: Segment, c: Point, r: f64) -> Option<(f64, f64)> {
    let (dx, dy) = (s.b.x - s.a.x, s.b.y - s.a.y);
    let (wx, wy) = (s.a.x - c.x, s.a.y - c.y);
    let a = dx.mul_add(dx, dy * dy);
    let c2 = wx.mul_add(wx, wy * wy) - r * r;
    if a == 0.0 {
        return (c2 <= 0.0).then_some((0.0, 1.0));
    }
    let b = wx.mul_add(dx, wy * dy);
    let disc = b * b - a * c2;
    if disc < 0.0 {
        return None;
    }
    let root = disc.sqrt();
    let (lo, hi) = ((-b - root) / a, (-b + root) / a);
    (hi >= 0.0 && lo <= 1.0).then_some((lo.max(0.0), hi.min(1.0)))
}

fn in_strip(s: Segment, e: Edge, r: f64) -> Option<(f64, f64)> {
    if e.length == 0.0 {
        return None;
    }
    let (ux, uy) = (e.ux, e.uy);
    let ea = e.segment.a;
    let along = |p: Point| (p.x - ea.x) * ux + (p.y - ea.y) * uy;
    let across = |p: Point| -(p.x - ea.x) * uy + (p.y - ea.y) * ux;
    let mut span = (0.0_f64, 1.0_f64);
    let (u0, u1) = (along(s.a), along(s.b));
    let (v0, v1) = (across(s.a), across(s.b));
    let (du, dv) = (u1 - u0, v1 - v0);
    let ok = [(-du, u0), (du, e.length - u0), (-dv, v0 + r), (dv, r - v0)]
        .iter()
        .all(|&(p, q)| clip(&mut span, p, q));
    ok.then_some(span)
}
