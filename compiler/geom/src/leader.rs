use std::collections::HashMap;

use crate::boxes::BBox;
use crate::bvh::Bvh;
use crate::leader_math::{EPSILON_SQ, Edge, Meeting, crosses, hits_box, meeting, span_within};
use crate::segment::{Point, Segment, point_segment_distance_sq};
use crate::{EPSILON, GeomError};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Face {
    Plain,
    Sectioned,
}

#[derive(Debug, Clone)]
pub struct Region {
    item: i64,
    component: u32,
    face: Face,
    edges: Vec<Edge>,
    edge_bvh: Bvh,
    bounds: Option<BBox>,
}

impl Region {
    pub fn new(item: i64, component: u32, face: Face, rings: &[&[f64]]) -> Result<Self, GeomError> {
        let mut edges = Vec::new();
        for ring in rings {
            if !ring.len().is_multiple_of(2) || ring.iter().any(|v| !v.is_finite()) {
                return Err(GeomError::BadShape("a ring is not finite x, y pairs"));
            }
            let mut points: Vec<Point> = ring
                .as_chunks::<2>()
                .0
                .iter()
                .map(|[x, y]| Point::new(*x, *y))
                .collect();
            if distinct(&points) < 3 {
                return Err(GeomError::BadShape(
                    "a ring has fewer than three distinct points",
                ));
            }
            if let (Some(first), Some(last)) = (points.first().copied(), points.last().copied())
                && first.distance(last) > EPSILON
            {
                points.push(first);
            }
            edges.extend(
                points
                    .windows(2)
                    .filter_map(|w| Some(Edge::new(Segment::new(*w.first()?, *w.get(1)?)))),
            );
        }
        let edge_boxes: Vec<BBox> = edges.iter().map(|e| e.bounds).collect();
        let bounds = edge_boxes.iter().copied().reduce(BBox::union);
        let edge_bvh = Bvh::build(&edge_boxes);
        Ok(Self {
            item,
            component,
            face,
            edges,
            edge_bvh,
            bounds,
        })
    }

    fn covers(&self, p: Point) -> bool {
        if !self.bounds.is_some_and(|b| b.grown(EPSILON).contains(p)) {
            return false;
        }
        let ray = BBox {
            min: Point::new(p.x - EPSILON, p.y - EPSILON),
            max: Point::new(f64::INFINITY, p.y + EPSILON),
        };
        let mut inside = false;
        let on_boundary = self.edge_bvh.query(ray, |idx| {
            let Some(edge) = self.edges.get(idx) else {
                return false;
            };
            let e = edge.segment;
            if point_segment_distance_sq(p, e) <= EPSILON_SQ {
                return true;
            }
            if (e.a.y > p.y) != (e.b.y > p.y)
                && p.x < (e.b.x - e.a.x) * (p.y - e.a.y) / (e.b.y - e.a.y) + e.a.x
            {
                inside = !inside;
            }
            false
        });
        on_boundary || inside
    }

    fn meets(&self, s: Segment, reach: BBox) -> bool {
        let query = reach.grown(EPSILON);
        let hit_edge = self.edge_bvh.query(query, |idx| {
            self.edges
                .get(idx)
                .is_some_and(|e| !matches!(meeting(s, e.segment), Meeting::Apart))
        });
        hit_edge || self.covers(s.a)
    }

    fn length_inside(&self, s: Segment, reach: BBox) -> f64 {
        let mut ts = Vec::with_capacity(8);
        ts.push(0.0);
        ts.push(1.0);
        let query = reach.grown(EPSILON);
        self.edge_bvh.query(query, |idx| {
            if let Some(edge) = self.edges.get(idx) {
                match meeting(s, edge.segment) {
                    Meeting::Apart => {}
                    Meeting::At { t, .. } => ts.push(t),
                    Meeting::Along { from, to } => {
                        ts.push(from);
                        ts.push(to);
                    }
                }
            }
            false
        });
        ts.sort_by(f64::total_cmp);
        let length = s.length();
        ts.windows(2)
            .filter_map(|w| {
                let (t0, t1) = (*w.first()?, *w.get(1)?);
                if t1 <= t0 {
                    return None;
                }
                let mid = lerp(s, 0.5 * (t0 + t1));
                self.covers(mid).then_some((t1 - t0) * length)
            })
            .sum()
    }
}

fn distinct(points: &[Point]) -> usize {
    let mut seen: Vec<Point> = Vec::with_capacity(3);
    for p in points {
        if seen.iter().all(|q| p.distance_sq(*q) > EPSILON_SQ) {
            seen.push(*p);
            if seen.len() == 3 {
                break;
            }
        }
    }
    seen.len()
}

#[derive(Debug, Clone, Copy)]
struct Stroke {
    segment: Segment,
    bounds: BBox,
}

impl Stroke {
    fn new(segment: Segment) -> Self {
        Self {
            segment,
            bounds: BBox::of_segment(segment),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Crossings {
    pub foreign: usize,
    pub hatched: f64,
    pub edge: f64,
    pub dimension_lines: usize,
    pub axes: usize,
}

#[derive(Debug, Clone)]
pub struct LeaderScene {
    regions: Vec<Region>,
    region_bvh: Bvh,
    regions_by_item: HashMap<i64, Vec<usize>>,
    texts: Vec<BBox>,
    text_bvh: Bvh,
    lines: Vec<Stroke>,
    line_bvh: Bvh,
    axes: Vec<Stroke>,
    axis_bvh: Bvh,
    edge_reach: f64,
}

impl LeaderScene {
    pub fn new(
        regions: Vec<Region>,
        texts: &[f64],
        lines: &[f64],
        axes: &[f64],
        edge_reach: f64,
    ) -> Result<Self, GeomError> {
        if !edge_reach.is_finite() || edge_reach < 0.0 {
            return Err(GeomError::BadShape("the edge reach is not a length"));
        }
        let strokes = |flat: &[f64]| -> Result<Vec<Stroke>, GeomError> {
            Ok(quads(flat)?
                .into_iter()
                .map(|q| Stroke::new(segment_of(q)))
                .collect())
        };
        let boxes: Vec<BBox> = quads(texts)?
            .into_iter()
            .map(|[x0, y0, x1, y1]| BBox {
                min: Point::new(x0, y0),
                max: Point::new(x1, y1),
            })
            .collect();
        let lines = strokes(lines)?;
        let axes = strokes(axes)?;

        let mut regions_by_item: HashMap<i64, Vec<usize>> = HashMap::new();
        let region_boxes: Vec<BBox> = regions
            .iter()
            .enumerate()
            .map(|(i, r)| {
                regions_by_item.entry(r.item).or_default().push(i);
                r.bounds.unwrap_or(BBox {
                    min: Point::new(f64::INFINITY, f64::INFINITY),
                    max: Point::new(f64::NEG_INFINITY, f64::NEG_INFINITY),
                })
            })
            .collect();
        let line_boxes: Vec<BBox> = lines.iter().map(|l| l.bounds).collect();
        let axis_boxes: Vec<BBox> = axes.iter().map(|a| a.bounds).collect();

        let region_bvh = Bvh::build(&region_boxes);
        let text_bvh = Bvh::build(&boxes);
        let line_bvh = Bvh::build(&line_boxes);
        let axis_bvh = Bvh::build(&axis_boxes);

        Ok(Self {
            regions,
            region_bvh,
            regions_by_item,
            texts: boxes,
            text_bvh,
            lines,
            line_bvh,
            axes,
            axis_bvh,
            edge_reach,
        })
    }

    #[must_use]
    pub fn crossings(
        &self,
        s: Segment,
        item: i64,
        max_foreign: Option<usize>,
    ) -> Option<Crossings> {
        if !s.a.x.is_finite() || !s.a.y.is_finite() || !s.b.x.is_finite() || !s.b.y.is_finite() {
            return None;
        }
        let reach = BBox::of_segment(s);
        let hit_text = self.text_bvh.query(reach, |idx| {
            self.texts.get(idx).is_some_and(|t| hits_box(s, *t))
        });
        if hit_text {
            return None;
        }
        let mut components: Vec<u32> = Vec::with_capacity(4);
        let mut hatched = 0.0;
        let query = reach.grown(EPSILON);
        let over_cap = self.region_bvh.query(query, |idx| {
            let Some(r) = self.regions.get(idx) else {
                return false;
            };
            if r.item == item || !r.meets(s, reach) {
                return false;
            }
            if !components.contains(&r.component) {
                components.push(r.component);
                if max_foreign.is_some_and(|cap| components.len() > cap) {
                    return true;
                }
            }
            if r.face == Face::Sectioned {
                hatched += r.length_inside(s, reach);
            }
            false
        });
        if over_cap {
            return None;
        }
        Some(Crossings {
            foreign: components.len(),
            hatched,
            edge: self.edge_length(s, reach, item),
            dimension_lines: count_crossed(&self.lines, &self.line_bvh, s, reach),
            axes: count_crossed(&self.axes, &self.axis_bvh, s, reach),
        })
    }

    fn edge_length(&self, s: Segment, reach: BBox, item: i64) -> f64 {
        let Some(indices) = self.regions_by_item.get(&item) else {
            return 0.0;
        };
        let near = reach.grown(self.edge_reach);
        let mut spans: Vec<(f64, f64)> = Vec::new();
        for &r_idx in indices {
            let Some(r) = self.regions.get(r_idx) else {
                continue;
            };
            if !r.bounds.is_some_and(|b| b.intersects(near)) {
                continue;
            }
            r.edge_bvh.query(near, |e_idx| {
                if let Some(edge) = r.edges.get(e_idx)
                    && edge.bounds.intersects(near)
                    && let Some(span) = span_within(s, *edge, self.edge_reach)
                {
                    spans.push(span);
                }
                false
            });
        }
        if spans.is_empty() {
            return 0.0;
        }
        spans.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut total = 0.0;
        let mut open: Option<(f64, f64)> = None;
        for (lo, hi) in spans {
            open = match open {
                Some((a, b)) if lo <= b => Some((a, b.max(hi))),
                Some((a, b)) => {
                    total += b - a;
                    Some((lo, hi))
                }
                None => Some((lo, hi)),
            };
        }
        total += open.map_or(0.0, |(a, b)| b - a);
        total * s.length()
    }
}

fn count_crossed(strokes: &[Stroke], bvh: &Bvh, s: Segment, reach: BBox) -> usize {
    let mut count = 0_usize;
    bvh.query(reach, |idx| {
        if let Some(l) = strokes.get(idx)
            && l.bounds.intersects(reach)
            && crosses(s, l.segment)
        {
            count += 1;
        }
        false
    });
    count
}

fn quads(flat: &[f64]) -> Result<Vec<[f64; 4]>, GeomError> {
    if !flat.len().is_multiple_of(4) || flat.iter().any(|v| !v.is_finite()) {
        return Err(GeomError::BadShape("a list is not finite groups of four"));
    }
    Ok(flat.as_chunks::<4>().0.to_vec())
}

fn segment_of([x0, y0, x1, y1]: [f64; 4]) -> Segment {
    Segment::new(Point::new(x0, y0), Point::new(x1, y1))
}

fn lerp(s: Segment, t: f64) -> Point {
    Point::new(s.a.x + t * (s.b.x - s.a.x), s.a.y + t * (s.b.y - s.a.y))
}
