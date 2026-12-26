use robust::{Coord, orient2d};
use rstar::primitives::{GeomWithData, Rectangle};
use rstar::{AABB, RTree};

type Pt = [f64; 2];

const BAND: f64 = 1e-9;

fn within(dist: f64, threshold: f64) -> Option<bool> {
    let band = BAND * threshold.abs().max(1.0);
    if dist < threshold - band {
        Some(true)
    } else if dist > threshold + band {
        Some(false)
    } else {
        None
    }
}
type Entry = GeomWithData<Rectangle<Pt>, usize>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LabelVerdict {
    Blocked = 0,
    Clear = 1,
    Undecided = 2,
}

impl From<LabelVerdict> for u8 {
    fn from(verdict: LabelVerdict) -> Self {
        match verdict {
            LabelVerdict::Blocked => 0,
            LabelVerdict::Clear => 1,
            LabelVerdict::Undecided => 2,
        }
    }
}

#[derive(Debug, Clone)]
pub enum LabelShape {
    Line(Box<[Pt]>),
    Polygon(Box<[Box<[Pt]>]>),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LabelRect {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

impl LabelRect {
    fn grown(self, by: f64) -> Self {
        Self {
            x0: self.x0 - by,
            y0: self.y0 - by,
            x1: self.x1 + by,
            y1: self.y1 + by,
        }
    }

    fn contains(self, p: Pt) -> bool {
        self.x0 <= p[0] && p[0] <= self.x1 && self.y0 <= p[1] && p[1] <= self.y1
    }

    fn aabb(self) -> AABB<Pt> {
        AABB::from_corners([self.x0, self.y0], [self.x1, self.y1])
    }

    fn ring(self) -> [Pt; 5] {
        [
            [self.x1, self.y0],
            [self.x1, self.y1],
            [self.x0, self.y1],
            [self.x0, self.y0],
            [self.x1, self.y0],
        ]
    }
}

fn coord(p: Pt) -> Coord<f64> {
    Coord { x: p[0], y: p[1] }
}

fn orientation(a: Pt, b: Pt, c: Pt) -> i8 {
    let det = orient2d(coord(a), coord(b), coord(c));
    if det > 0.0 {
        1
    } else if det < 0.0 {
        -1
    } else {
        0
    }
}

fn envelopes_meet(a: Pt, b: Pt, c: Pt, d: Pt) -> bool {
    a[0].min(b[0]) <= c[0].max(d[0])
        && c[0].min(d[0]) <= a[0].max(b[0])
        && a[1].min(b[1]) <= c[1].max(d[1])
        && c[1].min(d[1]) <= a[1].max(b[1])
}

fn segments_meet(p1: Pt, p2: Pt, q1: Pt, q2: Pt) -> bool {
    if !envelopes_meet(p1, p2, q1, q2) {
        return false;
    }
    let (pq1, pq2) = (orientation(p1, p2, q1), orientation(p1, p2, q2));
    if (pq1 > 0 && pq2 > 0) || (pq1 < 0 && pq2 < 0) {
        return false;
    }
    let (qp1, qp2) = (orientation(q1, q2, p1), orientation(q1, q2, p2));
    !((qp1 > 0 && qp2 > 0) || (qp1 < 0 && qp2 < 0))
}

fn segment_meets_rect(a: Pt, b: Pt, r: LabelRect) -> bool {
    if r.contains(a) || r.contains(b) {
        return true;
    }
    let ring = r.ring();
    ring.windows(2).any(|edge| match edge {
        [c, d] => segments_meet(a, b, *c, *d),
        _ => false,
    })
}

#[expect(
    clippy::float_cmp,
    reason = "GEOS compares coordinates exactly, and parity with it needs the same test"
)]
fn in_ring(p: Pt, ring: &[Pt]) -> bool {
    let mut crossings = 0_u32;
    for edge in ring.windows(2) {
        let [p1, p2] = [edge.first().copied(), edge.get(1).copied()];
        let (Some(p1), Some(p2)) = (p1, p2) else {
            continue;
        };
        if p1[0] < p[0] && p2[0] < p[0] {
            continue;
        }
        if p == p2 {
            return true;
        }
        if p1[1] == p[1] && p2[1] == p[1] {
            let (lo, hi) = (p1[0].min(p2[0]), p1[0].max(p2[0]));
            if lo <= p[0] && p[0] <= hi {
                return true;
            }
            continue;
        }
        if (p1[1] > p[1] && p2[1] <= p[1]) || (p2[1] > p[1] && p1[1] <= p[1]) {
            let mut turn = orientation(p1, p2, p);
            if turn == 0 {
                return true;
            }
            if p2[1] < p1[1] {
                turn = -turn;
            }
            if turn > 0 {
                crossings += 1;
            }
        }
    }
    crossings % 2 == 1
}

fn in_polygon(p: Pt, rings: &[Box<[Pt]>]) -> bool {
    let Some((exterior, holes)) = rings.split_first() else {
        return false;
    };
    in_ring(p, exterior) && !holes.iter().any(|hole| in_hole(p, hole))
}

fn in_hole(p: Pt, hole: &[Pt]) -> bool {
    in_ring(p, hole) && !on_ring(p, hole)
}

fn on_ring(p: Pt, ring: &[Pt]) -> bool {
    ring.windows(2).any(|edge| match edge {
        [a, b] => segments_meet(p, p, *a, *b),
        _ => false,
    })
}

impl LabelShape {
    fn paths(&self) -> Box<dyn Iterator<Item = &[Pt]> + '_> {
        match self {
            Self::Line(points) => Box::new(std::iter::once(points.as_ref())),
            Self::Polygon(rings) => Box::new(rings.iter().map(AsRef::as_ref)),
        }
    }

    fn segments(&self) -> impl Iterator<Item = (Pt, Pt)> + '_ {
        self.paths().flat_map(|path| {
            path.windows(2).filter_map(|edge| match edge {
                [a, b] => Some((*a, *b)),
                _ => None,
            })
        })
    }

    fn vertices(&self) -> impl Iterator<Item = Pt> + '_ {
        self.paths().flat_map(|path| path.iter().copied())
    }

    fn bounds(&self) -> Option<LabelRect> {
        let mut out: Option<LabelRect> = None;
        for p in self.vertices() {
            out = Some(match out {
                None => LabelRect {
                    x0: p[0],
                    y0: p[1],
                    x1: p[0],
                    y1: p[1],
                },
                Some(r) => LabelRect {
                    x0: r.x0.min(p[0]),
                    y0: r.y0.min(p[1]),
                    x1: r.x1.max(p[0]),
                    y1: r.y1.max(p[1]),
                },
            });
        }
        out
    }

    fn meets_rect(&self, r: LabelRect) -> bool {
        if self.segments().any(|(a, b)| segment_meets_rect(a, b, r)) {
            return true;
        }
        match self {
            Self::Line(_) => false,
            Self::Polygon(rings) => in_polygon([r.x1, r.y0], rings),
        }
    }

    fn distance_to_rect(&self, r: LabelRect) -> f64 {
        if self.vertices().next().is_some_and(|p| r.contains(p)) {
            return 0.0;
        }
        if let Self::Polygon(rings) = self
            && in_polygon([r.x1, r.y0], rings)
        {
            return 0.0;
        }
        let ring = r.ring();
        let mut best = f64::INFINITY;
        for (a, b) in self.segments() {
            for edge in ring.windows(2) {
                if let [c, d] = edge {
                    let found = segment_to_segment(a, b, *c, *d);
                    if found == 0.0 {
                        return 0.0;
                    }
                    best = best.min(found);
                }
            }
        }
        best
    }
}

fn point_distance(p: Pt, q: Pt) -> f64 {
    let (dx, dy) = (p[0] - q[0], p[1] - q[1]);
    (dx * dx + dy * dy).sqrt()
}

#[expect(
    clippy::float_cmp,
    reason = "GEOS compares coordinates exactly, and parity with it needs the same test"
)]
fn point_to_segment(p: Pt, a: Pt, b: Pt) -> f64 {
    if a == b {
        return point_distance(p, a);
    }
    let len2 = (b[0] - a[0]) * (b[0] - a[0]) + (b[1] - a[1]) * (b[1] - a[1]);
    let r = ((p[0] - a[0]) * (b[0] - a[0]) + (p[1] - a[1]) * (b[1] - a[1])) / len2;
    if r <= 0.0 {
        return point_distance(p, a);
    }
    if r >= 1.0 {
        return point_distance(p, b);
    }
    let s = ((a[1] - p[1]) * (b[0] - a[0]) - (a[0] - p[0]) * (b[1] - a[1])) / len2;
    s.abs() * len2.sqrt()
}

#[expect(
    clippy::float_cmp,
    reason = "GEOS compares coordinates exactly, and parity with it needs the same test"
)]
fn segment_to_segment(a: Pt, b: Pt, c: Pt, d: Pt) -> f64 {
    if a == b {
        return point_to_segment(a, c, d);
    }
    if c == d {
        return point_to_segment(d, a, b);
    }
    let mut apart = !envelopes_meet(a, b, c, d);
    if !apart {
        let denom = (b[0] - a[0]) * (d[1] - c[1]) - (b[1] - a[1]) * (d[0] - c[0]);
        if denom == 0.0 {
            apart = true;
        } else {
            let r_num = (a[1] - c[1]) * (d[0] - c[0]) - (a[0] - c[0]) * (d[1] - c[1]);
            let s_num = (a[1] - c[1]) * (b[0] - a[0]) - (a[0] - c[0]) * (b[1] - a[1]);
            let s = s_num / denom;
            let r = r_num / denom;
            apart = !(0.0..=1.0).contains(&r) || !(0.0..=1.0).contains(&s);
        }
    }
    if apart {
        return point_to_segment(a, c, d)
            .min(point_to_segment(b, c, d))
            .min(point_to_segment(c, a, b))
            .min(point_to_segment(d, a, b));
    }
    0.0
}

fn tree(shapes: &[LabelShape]) -> RTree<Entry> {
    RTree::bulk_load(
        shapes
            .iter()
            .enumerate()
            .filter_map(|(i, s)| {
                let b = s.bounds()?;
                Some(GeomWithData::new(
                    Rectangle::from_corners([b.x0, b.y0], [b.x1, b.y1]),
                    i,
                ))
            })
            .collect(),
    )
}

#[derive(Debug)]
pub struct LabelIndex {
    centres: Vec<LabelShape>,
    centre_tree: RTree<Entry>,
    dims: Vec<LabelShape>,
    dim_owner: Vec<String>,
    dim_tree: RTree<Entry>,
    parts: Vec<LabelShape>,
    part_tree: RTree<Entry>,
    obstacles: Vec<LabelShape>,
    obstacle_tree: RTree<Entry>,
    arrow: f64,
    glyph_gap: f64,
}

fn hits<'a>(tree: &'a RTree<Entry>, r: LabelRect) -> impl Iterator<Item = usize> + 'a {
    tree.locate_in_envelope_intersecting(r.aabb())
        .map(|entry| entry.data)
}

impl LabelIndex {
    pub fn new(
        centres: Vec<LabelShape>,
        dims: Vec<(LabelShape, String)>,
        parts: Vec<LabelShape>,
        obstacles: Vec<LabelShape>,
        arrow: f64,
        glyph_gap: f64,
    ) -> Self {
        let (dims, dim_owner): (Vec<LabelShape>, Vec<String>) = dims.into_iter().unzip();
        Self {
            centre_tree: tree(&centres),
            centres,
            dim_tree: tree(&dims),
            dims,
            dim_owner,
            part_tree: tree(&parts),
            parts,
            obstacle_tree: tree(&obstacles),
            obstacles,
            arrow,
            glyph_gap,
        }
    }

    pub fn verdict(&self, ident: &str, tested: LabelRect) -> LabelVerdict {
        if !(tested.x0 < tested.x1 && tested.y0 < tested.y1) {
            return LabelVerdict::Undecided;
        }
        let mut undecided = hits(&self.centre_tree, tested)
            .filter_map(|i| self.centres.get(i))
            .any(|s| s.meets_rect(tested));
        for i in hits(&self.dim_tree, tested) {
            let (Some(dim), Some(owner)) = (self.dims.get(i), self.dim_owner.get(i)) else {
                continue;
            };
            if owner != ident && dim.meets_rect(tested) {
                return LabelVerdict::Blocked;
            }
        }
        let arrow_box = tested.grown(self.arrow);
        for i in hits(&self.dim_tree, arrow_box) {
            let (Some(dim), Some(owner)) = (self.dims.get(i), self.dim_owner.get(i)) else {
                continue;
            };
            if owner == ident {
                match within(dim.distance_to_rect(tested), self.arrow) {
                    Some(true) => return LabelVerdict::Blocked,
                    Some(false) => {}
                    None => undecided = true,
                }
            }
        }
        if hits(&self.part_tree, tested)
            .filter_map(|i| self.parts.get(i))
            .any(|s| s.meets_rect(tested))
        {
            return LabelVerdict::Blocked;
        }
        let reach = self.glyph_gap * (1.0 + 2.0 * BAND) + 2.0 * BAND;
        for i in hits(&self.obstacle_tree, tested.grown(reach)) {
            let Some(s) = self.obstacles.get(i) else {
                continue;
            };
            match within(s.distance_to_rect(tested), self.glyph_gap) {
                Some(true) => return LabelVerdict::Blocked,
                Some(false) => {}
                None => undecided = true,
            }
        }
        if undecided {
            LabelVerdict::Undecided
        } else {
            LabelVerdict::Clear
        }
    }
}
