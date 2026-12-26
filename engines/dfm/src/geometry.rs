mod spatial;
mod zbvh;

use crate::part::{Bend, DraftFace, FaceId, Hole, InternalEdge, Part, UndercutFace, Wall};
use spatial::{EdgeBvh, thinnest_wall_edges};
use zbvh::hidden_faces_edges;

pub type Point = [f64; 2];

#[derive(Clone, Copy, Debug)]
pub struct Segment {
    pub a: Point,
    pub b: Point,
}

impl Segment {
    #[must_use]
    pub fn length(self) -> f64 {
        (self.b[0] - self.a[0]).hypot(self.b[1] - self.a[1])
    }

    #[must_use]
    pub fn midpoint(self) -> Point {
        [(self.a[0] + self.b[0]) / 2.0, (self.a[1] + self.b[1]) / 2.0]
    }

    #[must_use]
    pub fn closest_point(self, p: Point) -> Point {
        let (dx, dy) = (self.b[0] - self.a[0], self.b[1] - self.a[1]);
        let len2 = dx.mul_add(dx, dy * dy);
        if len2 <= 0.0 {
            return self.a;
        }
        let t = (((p[0] - self.a[0]) * dx + (p[1] - self.a[1]) * dy) / len2).clamp(0.0, 1.0);
        [self.a[0] + t * dx, self.a[1] + t * dy]
    }

    #[must_use]
    pub fn distance_to(self, p: Point) -> f64 {
        let foot = self.closest_point(p);
        (p[0] - foot[0]).hypot(p[1] - foot[1])
    }
}

fn dist2(a: Point, b: Point) -> f64 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    dx.mul_add(dx, dy * dy)
}

pub(super) fn closest_pair_mid(first: Segment, second: Segment) -> (f64, Point) {
    if crosses(first, second) {
        return (0.0, first.midpoint());
    }
    let candidates = [
        (second.a, first.closest_point(second.a)),
        (second.b, first.closest_point(second.b)),
        (first.a, second.closest_point(first.a)),
        (first.b, second.closest_point(first.b)),
    ];
    let mut best_d2 = f64::INFINITY;
    for &(p, q) in &candidates {
        let d2 = dist2(p, q);
        if d2 < best_d2 {
            best_d2 = d2;
        }
    }
    if !best_d2.is_finite() {
        return (f64::INFINITY, first.midpoint());
    }
    let best_d = best_d2.sqrt();
    let limit = best_d + EPS;
    let limit2 = limit * limit;
    let mut sum_x = 0.0;
    let mut sum_y = 0.0;
    let mut count = 0.0;
    for &(p, q) in &candidates {
        if dist2(p, q) <= limit2 && (p[0] - q[0]).hypot(p[1] - q[1]) <= limit {
            sum_x += (p[0] + q[0]) * 0.5;
            sum_y += (p[1] + q[1]) * 0.5;
            count += 1.0;
        }
    }
    if count == 0.0 {
        return (f64::INFINITY, first.midpoint());
    }
    (best_d, [sum_x / count, sum_y / count])
}

#[must_use]
pub fn segment_distance(first: Segment, second: Segment) -> f64 {
    closest_pair_mid(first, second).0
}

pub(super) fn orientation(a: Point, b: Point, c: Point) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

fn crosses(first: Segment, second: Segment) -> bool {
    let d1 = orientation(first.a, first.b, second.a);
    let d2 = orientation(first.a, first.b, second.b);
    let d3 = orientation(second.a, second.b, first.a);
    let d4 = orientation(second.a, second.b, first.b);
    (d1 * d2 < 0.0) && (d3 * d4 < 0.0)
}

#[must_use]
pub fn segments(profile: &[Point]) -> Vec<Segment> {
    let mut out = Vec::with_capacity(profile.len());
    let Some(mut previous) = profile.last().copied() else {
        return out;
    };
    for &point in profile {
        out.push(Segment {
            a: previous,
            b: point,
        });
        previous = point;
    }
    out
}

#[must_use]
pub fn signed_area(profile: &[Point]) -> f64 {
    let mut sum = 0.0;
    let Some(mut previous) = profile.last().copied() else {
        return sum;
    };
    for &point in profile {
        sum += previous[0].mul_add(point[1], -(point[0] * previous[1]));
        previous = point;
    }
    sum
}

#[derive(Clone, Copy)]
enum WallEdges {
    All,
    SkipAxis,
}

#[must_use]
pub fn thinnest_wall(profile: &[Point]) -> Option<(f64, usize, usize)> {
    thinnest_wall_inner(profile, WallEdges::All)
}

#[derive(Clone, Copy)]
struct EdgeSlab {
    seg: Segment,
    orig: usize,
    minx: f64,
    maxx: f64,
    miny: f64,
    maxy: f64,
}

fn thinnest_wall_inner(profile: &[Point], mode: WallEdges) -> Option<(f64, usize, usize)> {
    let edges = segments(profile);
    if matches!(mode, WallEdges::All) {
        return thinnest_wall_edges(&edges);
    }
    let n = edges.len();
    if n < 4 {
        return None;
    }
    let mut slabs = Vec::with_capacity(n);
    for (orig, seg) in edges.into_iter().enumerate() {
        if seg.a[1] <= EPS && seg.b[1] <= EPS {
            continue;
        }
        slabs.push(EdgeSlab {
            seg,
            orig,
            minx: seg.a[0].min(seg.b[0]),
            maxx: seg.a[0].max(seg.b[0]),
            miny: seg.a[1].min(seg.b[1]),
            maxy: seg.a[1].max(seg.b[1]),
        });
    }
    slabs.sort_unstable_by(|a, b| a.minx.total_cmp(&b.minx));
    let mut best: Option<(f64, usize, usize)> = None;
    let mut best_d = f64::INFINITY;
    let mut best_d2 = f64::INFINITY;
    let len = slabs.len();
    for ii in 0..len {
        let Some(&a) = slabs.get(ii) else {
            continue;
        };
        for jj in (ii + 1)..len {
            let Some(&b) = slabs.get(jj) else {
                continue;
            };
            let gx = b.minx - a.maxx;
            if gx > best_d {
                break;
            }
            let (i, j) = if a.orig < b.orig {
                (a.orig, b.orig)
            } else {
                (b.orig, a.orig)
            };
            if j == i + 1 || (i == 0 && j == n - 1) {
                continue;
            }
            let gy = (a.miny - b.maxy).max(b.miny - a.maxy).max(0.0);
            let gx_pos = gx.max(0.0);
            let low2 = gx_pos.mul_add(gx_pos, gy * gy);
            if low2 > best_d2 {
                continue;
            }
            let (first, second) = if a.orig < b.orig {
                (a.seg, b.seg)
            } else {
                (b.seg, a.seg)
            };
            let (d, mid) = closest_pair_mid(first, second);
            let better = match best {
                None => true,
                Some((bd, bi, bj)) => match d.total_cmp(&bd) {
                    std::cmp::Ordering::Less => true,
                    std::cmp::Ordering::Equal => (i, j) < (bi, bj),
                    std::cmp::Ordering::Greater => false,
                },
            };
            if !better {
                continue;
            }
            if d > EPS && !inside(profile, mid) {
                continue;
            }
            best = Some((d, i, j));
            best_d = d;
            best_d2 = d * d;
        }
    }
    best
}

pub(super) const EPS: f64 = 1e-9;
const SHARP_RAD: f64 = 0.5;

fn sub(a: Point, b: Point) -> Point {
    [a[0] - b[0], a[1] - b[1]]
}

fn concave_radii(profile: &[Point]) -> Vec<(usize, f64)> {
    let n = profile.len();
    if n < 3 {
        return Vec::new();
    }
    let ccw = signed_area(profile) >= 0.0;
    let mut radii = Vec::new();
    for i in 0..n {
        let (Some(previous), Some(current), Some(next)) = (
            profile.get((i + n - 1) % n),
            profile.get(i),
            profile.get((i + 1) % n),
        ) else {
            continue;
        };
        let (previous, current, next) = (*previous, *current, *next);
        let first = sub(current, previous);
        let second = sub(next, current);
        let cross = first[0].mul_add(second[1], -(first[1] * second[0]));
        let dot = first[0].mul_add(second[0], first[1] * second[1]);
        let concave = if ccw { cross < 0.0 } else { cross > 0.0 };
        if !concave {
            continue;
        }
        let turn = cross.atan2(dot).abs();
        if turn > SHARP_RAD {
            radii.push((i, 0.0));
            continue;
        }
        let a = first[0].hypot(first[1]);
        let b = second[0].hypot(second[1]);
        let c = (next[0] - previous[0]).hypot(next[1] - previous[1]);
        if cross.abs() < EPS {
            continue;
        }
        radii.push((i, a * b * c / (2.0 * cross.abs())));
    }
    radii
}

#[derive(Clone, Copy, Debug)]
pub(super) enum Side {
    Above,
    Below,
}

fn inside(profile: &[Point], point: Point) -> bool {
    let mut inside = false;
    let Some(mut previous) = profile.last().copied() else {
        return inside;
    };
    for &current in profile {
        let (a, b) = (current, previous);
        if (a[1] > point[1]) != (b[1] > point[1]) {
            let x = (b[0] - a[0]) * (point[1] - a[1]) / (b[1] - a[1]) + a[0];
            if point[0] < x {
                inside = !inside;
            }
        }
        previous = current;
    }
    inside
}

fn draft(a: Point, b: Point) -> Option<f64> {
    if a[1] <= EPS && b[1] <= EPS {
        return None;
    }
    let (dz, dr) = (b[0] - a[0], b[1] - a[1]);
    if dz.abs() <= EPS && dr.abs() <= EPS {
        return None;
    }
    Some(dr.abs().atan2(dz.abs()).to_degrees())
}

#[derive(Clone, Debug, Default)]
pub struct ArcPart {
    pub name: String,
    pub kind: String,
    pub sections: Vec<Section>,
    pub features: Vec<Feature>,
}

#[derive(Clone, Debug)]
pub enum Section {
    Revolve {
        profile: Vec<Point>,
    },
    Extrude {
        depth: f64,
        z_start: f64,
        profile: Vec<Point>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub enum FeatureOp {
    Drill { diameter: f64, depth: f64 },
    Bend { inside_r: f64 },
    Mill { tool_r: f64 },
    Other,
}

#[derive(Clone, Debug)]
pub struct Feature {
    pub id: String,
    pub origin: [f64; 3],
    pub axis: [f64; 3],
    pub operations: Vec<FeatureOp>,
}

impl ArcPart {
    #[must_use]
    pub fn sheet_thickness(&self) -> Option<f64> {
        self.sections
            .iter()
            .filter_map(|section| match section {
                Section::Extrude { depth, .. } => Some(*depth),
                _ => None,
            })
            .reduce(f64::min)
    }

    #[must_use]
    pub fn to_part(&self) -> Part {
        let mut part = Part::new(self.name.clone());
        let mut face = 0_u32;
        for section in &self.sections {
            let profile: &[Point] = match section {
                Section::Revolve { profile } => profile,
                Section::Extrude { profile, .. } => profile,
            };
            let edges = segments(profile);
            let base = face;
            let at = |index: usize| FaceId(base.saturating_add(offset(index)));
            let mode = match section {
                Section::Revolve { .. } => WallEdges::SkipAxis,
                Section::Extrude { .. } => WallEdges::All,
            };
            if let Some((thickness, a, b)) = thinnest_wall_inner(profile, mode) {
                part.walls.push(Wall {
                    face_a: at(a),
                    face_b: at(b),
                    thickness_mm: thickness,
                });
            }
            for (index, radius) in concave_radii(profile) {
                part.internal_edges.push(InternalEdge {
                    face: at(index),
                    radius_mm: radius,
                });
            }
            match section {
                Section::Revolve { .. } => {
                    for (index, edge) in edges.iter().enumerate() {
                        if let Some(angle_deg) = draft(edge.a, edge.b) {
                            part.draft_faces.push(DraftFace {
                                face: at(index),
                                angle_deg,
                            });
                        }
                    }
                    for (index, area_mm2) in hidden_faces_edges(&edges) {
                        part.undercut_faces.push(UndercutFace {
                            face: at(index),
                            area_mm2,
                        });
                    }
                }
                Section::Extrude { .. } => {
                    for index in 0..edges.len() {
                        part.draft_faces.push(DraftFace {
                            face: at(index),
                            angle_deg: 0.0,
                        });
                    }
                }
            }
            face = base.saturating_add(offset(edges.len()));
        }
        let thickness = self.sheet_thickness().unwrap_or(0.0);
        for feature in &self.features {
            for op in &feature.operations {
                match op {
                    FeatureOp::Drill { diameter, depth } => {
                        part.holes.push(Hole {
                            feature: feature.id.clone(),
                            diameter_mm: *diameter,
                            depth_mm: *depth,
                        });
                    }
                    FeatureOp::Bend { inside_r } => part.bends.push(Bend {
                        feature: feature.id.clone(),
                        inside_radius_mm: *inside_r,
                        thickness_mm: thickness,
                    }),
                    FeatureOp::Mill { .. } | FeatureOp::Other => {}
                }
            }
        }
        part
    }

    #[must_use]
    pub fn side_holes(&self, pull: [f64; 3]) -> Vec<Hole> {
        let drills: Vec<&Feature> = self
            .features
            .iter()
            .filter(|feature| {
                !feature.along(pull)
                    && feature
                        .operations
                        .iter()
                        .any(|op| matches!(op, FeatureOp::Drill { .. }))
            })
            .collect();
        let mut holes = Vec::new();
        if drills.is_empty() {
            return holes;
        }
        let mut stack = Vec::with_capacity(64);
        for section in &self.sections {
            let Section::Extrude { profile, .. } = section else {
                continue;
            };
            let edges = segments(profile);
            let bvh = EdgeBvh::build(&edges);
            for feature in &drills {
                let origin = [feature.origin[0], feature.origin[1]];
                if !bvh.inside(&edges, origin, &mut stack) {
                    continue;
                }
                for op in &feature.operations {
                    if let FeatureOp::Drill { diameter, depth } = op {
                        holes.push(Hole {
                            feature: feature.id.clone(),
                            diameter_mm: *diameter,
                            depth_mm: *depth,
                        });
                    }
                }
            }
        }
        holes
    }
}

impl Feature {
    #[must_use]
    pub fn along(&self, pull: [f64; 3]) -> bool {
        let norm = self.axis[0].hypot(self.axis[1]).hypot(self.axis[2]);
        if norm <= 0.0 {
            return false;
        }
        let dot = (self.axis[0] * pull[0] + self.axis[1] * pull[1] + self.axis[2] * pull[2]) / norm;
        dot.abs() >= 1.0 - 1e-6
    }
}

fn offset(index: usize) -> u32 {
    u32::try_from(index).unwrap_or(u32::MAX)
}

#[cfg(test)]
#[path = "geometry.test.rs"]
mod tests;
