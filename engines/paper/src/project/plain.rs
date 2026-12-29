use std::collections::BTreeMap;
use std::f64::consts::PI;

use arc_kernel::geom::{TopoId, Vec3};
use arc_kernel::mesh::TriMesh;

use crate::plain::PlainError;

const NORMAL_EPS: f64 = 1e-12;
const SILHOUETTE_EPS: f64 = 1e-9;
const DEPTH_EPS: f64 = 1e-7;
const BARY_EPS: f64 = 1e-6;
const SEG_LEN_EPS: f64 = 1e-7;
const QUANT_STEP: f64 = 1e6;
const CREASE_ANGLE_RAD: f64 = PI / 6.0;
const CREASE_DOT_TOL: f64 = 1e-3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ViewDir {
    Front,
    Top,
    Left,
    Right,
    Iso,
}

impl ViewDir {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Front => "FRONT",
            Self::Top => "TOP",
            Self::Left => "LEFT",
            Self::Right => "RIGHT",
            Self::Iso => "ISO",
        }
    }

    #[must_use]
    pub const fn id_slug(self) -> &'static str {
        match self {
            Self::Front => "front",
            Self::Top => "top",
            Self::Left => "left",
            Self::Right => "right",
            Self::Iso => "iso",
        }
    }

    pub(crate) fn basis(self) -> (Vec3, Vec3, Vec3) {
        match self {
            Self::Front => (Vec3::UNIT_X, Vec3::UNIT_Z, -Vec3::UNIT_Y),
            Self::Top => (Vec3::UNIT_X, Vec3::UNIT_Y, Vec3::UNIT_Z),
            Self::Left => (-Vec3::UNIT_Y, Vec3::UNIT_Z, -Vec3::UNIT_X),
            Self::Right => (Vec3::UNIT_Y, Vec3::UNIT_Z, Vec3::UNIT_X),
            Self::Iso => {
                let s2 = 0.5_f64.sqrt();
                let s3 = (1.0_f64 / 3.0_f64).sqrt();
                let s6 = (1.0_f64 / 6.0_f64).sqrt();
                let right = Vec3::new(s2, s2, 0.0);
                let towards = Vec3::new(s3, -s3, s3);
                let up = Vec3::new(-s6, s6, 2.0 * s6);
                (right, up, towards)
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Seg2D {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
    pub topo_id: TopoId,
    pub hidden: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProjectedView {
    pub view: ViewDir,
    pub segments: Vec<Seg2D>,
    pub min_x: f64,
    pub min_y: f64,
    pub max_x: f64,
    pub max_y: f64,
}

impl Default for ProjectedView {
    fn default() -> Self {
        Self {
            view: ViewDir::Front,
            segments: Vec::new(),
            min_x: 0.0,
            min_y: 0.0,
            max_x: 0.0,
            max_y: 0.0,
        }
    }
}

impl ProjectedView {
    #[must_use]
    pub fn width(&self) -> f64 {
        (self.max_x - self.min_x).max(0.0)
    }

    #[must_use]
    pub fn height(&self) -> f64 {
        (self.max_y - self.min_y).max(0.0)
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.segments.is_empty()
    }
}

#[derive(Debug, Clone, Copy)]
struct TriProj {
    a: (f64, f64, f64),
    b: (f64, f64, f64),
    c: (f64, f64, f64),
    min_x: f64,
    max_x: f64,
    min_y: f64,
    max_y: f64,
    normal: Vec3,
    facing: f64,
    topo_id: TopoId,
}

#[derive(Debug, Clone, Copy)]
struct EdgeRef {
    tri_idx: usize,
    topo_id: TopoId,
    p0: (f64, f64, f64),
    p1: (f64, f64, f64),
}

#[derive(Debug, Clone)]
struct EdgeRec {
    first: EdgeRef,
    second: Option<EdgeRef>,
    count: usize,
}

#[must_use]
pub fn project_mesh(mesh: &TriMesh, view: ViewDir) -> ProjectedView {
    try_project_mesh(mesh, view).unwrap_or(ProjectedView {
        view,
        segments: Vec::new(),
        min_x: 0.0,
        min_y: 0.0,
        max_x: 0.0,
        max_y: 0.0,
    })
}

pub fn try_project_mesh(mesh: &TriMesh, view: ViewDir) -> Result<ProjectedView, PlainError> {
    mesh.validate_buffers()?;
    if mesh.indices.is_empty() {
        return Ok(ProjectedView {
            view,
            segments: Vec::new(),
            min_x: 0.0,
            min_y: 0.0,
            max_x: 0.0,
            max_y: 0.0,
        });
    }

    let (right, up, towards) = view.basis();
    let project_pt = |p: Vec3| -> (f64, f64, f64) { (p.dot(right), p.dot(up), p.dot(towards)) };

    let mut tris = Vec::with_capacity(mesh.indices.len());
    let mut edges: BTreeMap<(u32, u32), EdgeRec> = BTreeMap::new();

    for ti in 0..mesh.indices.len() {
        let Some(&idx) = mesh.indices.get(ti) else {
            continue;
        };
        let ([va, vb, vc], topo_id) = mesh.triangle(ti)?;
        let n_raw = (vb - va).cross(vc - va);
        let n_len = n_raw.norm();
        if !n_len.is_finite() || n_len <= NORMAL_EPS {
            continue;
        }
        let normal = n_raw.scale(1.0 / n_len);
        let facing = normal.dot(towards);

        let pa = project_pt(va);
        let pb = project_pt(vb);
        let pc = project_pt(vc);
        let tri_proj_idx = tris.len();
        tris.push(TriProj {
            a: pa,
            b: pb,
            c: pc,
            min_x: pa.0.min(pb.0).min(pc.0),
            max_x: pa.0.max(pb.0).max(pc.0),
            min_y: pa.1.min(pb.1).min(pc.1),
            max_y: pa.1.max(pb.1).max(pc.1),
            normal,
            facing,
            topo_id,
        });

        let pairs = [
            (idx[0], idx[1], pa, pb),
            (idx[1], idx[2], pb, pc),
            (idx[2], idx[0], pc, pa),
        ];
        for (i0, i1, q0, q1) in pairs {
            let (key, p0, p1) = if i0 <= i1 {
                ((i0, i1), q0, q1)
            } else {
                ((i1, i0), q1, q0)
            };
            let eref = EdgeRef {
                tri_idx: tri_proj_idx,
                topo_id,
                p0,
                p1,
            };
            edges
                .entry(key)
                .and_modify(|rec| {
                    if rec.second.is_none() {
                        rec.second = Some(eref);
                    }
                    rec.count += 1;
                })
                .or_insert(EdgeRec {
                    first: eref,
                    second: None,
                    count: 1,
                });
        }
    }

    let crease_cos = CREASE_ANGLE_RAD.cos() - CREASE_DOT_TOL;
    let mut raw_segs = Vec::new();

    for rec in edges.values() {
        let Some(t0) = tris.get(rec.first.tri_idx) else {
            continue;
        };
        let (is_feature, second_idx, chosen_topo) = match rec.second {
            None => (true, None, rec.first.topo_id),
            Some(sec) => {
                if rec.count != 2 {
                    (true, Some(sec.tri_idx), rec.first.topo_id.min(sec.topo_id))
                } else if let Some(t1) = tris.get(sec.tri_idx) {
                    let is_silhouette = (t0.facing > SILHOUETTE_EPS && t1.facing <= SILHOUETTE_EPS)
                        || (t1.facing > SILHOUETTE_EPS && t0.facing <= SILHOUETTE_EPS);
                    let is_topo_seam = t0.topo_id != t1.topo_id;
                    let is_crease = t0.normal.dot(t1.normal) < crease_cos;
                    let topo = if t0.facing >= t1.facing {
                        t0.topo_id
                    } else {
                        t1.topo_id
                    };
                    (
                        is_silhouette || is_topo_seam || is_crease,
                        Some(sec.tri_idx),
                        topo,
                    )
                } else {
                    (true, None, rec.first.topo_id)
                }
            }
        };

        if !is_feature {
            continue;
        }

        let p0 = rec.first.p0;
        let p1 = rec.first.p1;
        let dx = p1.0 - p0.0;
        let dy = p1.1 - p0.1;
        if dx.hypot(dy) <= SEG_LEN_EPS {
            continue;
        }

        let hidden = is_edge_hidden(p0, p1, rec.first.tri_idx, second_idx, &tris);
        raw_segs.push(canonical_seg(p0.0, p0.1, p1.0, p1.1, chosen_topo, hidden));
    }

    let segments = deduplicate_and_merge(raw_segs);
    let (min_x, min_y, max_x, max_y) = compute_bounds(&segments);

    Ok(ProjectedView {
        view,
        segments,
        min_x,
        min_y,
        max_x,
        max_y,
    })
}

fn is_edge_hidden(
    p0: (f64, f64, f64),
    p1: (f64, f64, f64),
    skip_a: usize,
    skip_b: Option<usize>,
    tris: &[TriProj],
) -> bool {
    for t in [0.25_f64, 0.5_f64, 0.75_f64] {
        let sx = p0.0 + (p1.0 - p0.0) * t;
        let sy = p0.1 + (p1.1 - p0.1) * t;
        let sd = p0.2 + (p1.2 - p0.2) * t;
        if !point_occluded(sx, sy, sd, skip_a, skip_b, tris) {
            return false;
        }
    }
    true
}

fn point_occluded(
    px: f64,
    py: f64,
    pd: f64,
    skip_a: usize,
    skip_b: Option<usize>,
    tris: &[TriProj],
) -> bool {
    for (ti, tri) in tris.iter().enumerate() {
        if ti == skip_a || skip_b == Some(ti) || tri.facing <= SILHOUETTE_EPS {
            continue;
        }
        if px < tri.min_x - BARY_EPS
            || px > tri.max_x + BARY_EPS
            || py < tri.min_y - BARY_EPS
            || py > tri.max_y + BARY_EPS
        {
            continue;
        }
        let denom =
            (tri.b.1 - tri.c.1) * (tri.a.0 - tri.c.0) + (tri.c.0 - tri.b.0) * (tri.a.1 - tri.c.1);
        if denom.abs() <= NORMAL_EPS {
            continue;
        }
        let inv = 1.0 / denom;
        let w0 =
            ((tri.b.1 - tri.c.1) * (px - tri.c.0) + (tri.c.0 - tri.b.0) * (py - tri.c.1)) * inv;
        let w1 =
            ((tri.c.1 - tri.a.1) * (px - tri.c.0) + (tri.a.0 - tri.c.0) * (py - tri.c.1)) * inv;
        let w2 = 1.0 - w0 - w1;
        if w0 >= -BARY_EPS && w1 >= -BARY_EPS && w2 >= -BARY_EPS {
            let tri_d = w0 * tri.a.2 + w1 * tri.b.2 + w2 * tri.c.2;
            if tri_d > pd + DEPTH_EPS {
                return true;
            }
        }
    }
    false
}

fn clean_zero(v: f64) -> f64 {
    if v == 0.0 { 0.0 } else { v }
}

fn quant(v: f64) -> f64 {
    clean_zero((v * QUANT_STEP).round() / QUANT_STEP)
}

fn f64_order_key(v: f64) -> u64 {
    let bits = clean_zero(v).to_bits();
    if (bits & (1_u64 << 63)) != 0 {
        !bits
    } else {
        bits ^ (1_u64 << 63)
    }
}

fn canonical_seg(x0: f64, y0: f64, x1: f64, y1: f64, topo_id: TopoId, hidden: bool) -> Seg2D {
    let qx0 = quant(x0);
    let qy0 = quant(y0);
    let qx1 = quant(x1);
    let qy1 = quant(y1);
    let swap = (f64_order_key(qx1), f64_order_key(qy1)) < (f64_order_key(qx0), f64_order_key(qy0));
    if swap {
        Seg2D {
            x0: qx1,
            y0: qy1,
            x1: qx0,
            y1: qy0,
            topo_id,
            hidden,
        }
    } else {
        Seg2D {
            x0: qx0,
            y0: qy0,
            x1: qx1,
            y1: qy1,
            topo_id,
            hidden,
        }
    }
}

fn seg_key(s: &Seg2D) -> (u64, u64, u64, u64) {
    (
        f64_order_key(s.x0),
        f64_order_key(s.y0),
        f64_order_key(s.x1),
        f64_order_key(s.y1),
    )
}

fn deduplicate_and_merge(raw: Vec<Seg2D>) -> Vec<Seg2D> {
    let mut exact: BTreeMap<(u64, u64, u64, u64), Seg2D> = BTreeMap::new();
    for seg in raw {
        let key = seg_key(&seg);
        exact
            .entry(key)
            .and_modify(|prev| {
                if !seg.hidden && prev.hidden {
                    *prev = seg;
                } else if seg.hidden == prev.hidden && seg.topo_id < prev.topo_id {
                    prev.topo_id = seg.topo_id;
                }
            })
            .or_insert(seg);
    }

    type LineKey = (bool, TopoId, u64, u64, u64);
    struct LineBucket {
        ux: f64,
        uy: f64,
        offset: f64,
        intervals: Vec<(f64, f64)>,
    }

    let mut by_line: BTreeMap<LineKey, LineBucket> = BTreeMap::new();
    for seg in exact.into_values() {
        let dx = seg.x1 - seg.x0;
        let dy = seg.y1 - seg.y0;
        let len = dx.hypot(dy);
        if len <= SEG_LEN_EPS {
            continue;
        }
        let mut ux = clean_zero(dx / len);
        let mut uy = clean_zero(dy / len);
        if ux < -SILHOUETTE_EPS || (ux.abs() <= SILHOUETTE_EPS && uy < 0.0) {
            ux = clean_zero(-ux);
            uy = clean_zero(-uy);
        }
        let offset = quant(-seg.x0 * uy + seg.y0 * ux);
        let line_key = (
            seg.hidden,
            seg.topo_id,
            f64_order_key(quant(ux)),
            f64_order_key(quant(uy)),
            f64_order_key(offset),
        );
        let t0 = seg.x0 * ux + seg.y0 * uy;
        let t1 = seg.x1 * ux + seg.y1 * uy;
        let bucket = by_line.entry(line_key).or_insert(LineBucket {
            ux,
            uy,
            offset,
            intervals: Vec::new(),
        });
        bucket.intervals.push((t0.min(t1), t0.max(t1)));
    }

    let mut out = Vec::new();
    for ((hidden, topo_id, _uxk, _uyk, _offk), mut bucket) in by_line {
        bucket
            .intervals
            .sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.total_cmp(&b.1)));
        let Some(&(mut cur_lo, mut cur_hi)) = bucket.intervals.first() else {
            continue;
        };
        let ux = bucket.ux;
        let uy = bucket.uy;
        let nx = -uy;
        let ny = ux;
        let off = bucket.offset;

        for &(lo, hi) in bucket.intervals.iter().skip(1) {
            if lo <= cur_hi + SEG_LEN_EPS {
                if hi > cur_hi {
                    cur_hi = hi;
                }
            } else {
                let x0 = off * nx + cur_lo * ux;
                let y0 = off * ny + cur_lo * uy;
                let x1 = off * nx + cur_hi * ux;
                let y1 = off * ny + cur_hi * uy;
                out.push(canonical_seg(x0, y0, x1, y1, topo_id, hidden));
                cur_lo = lo;
                cur_hi = hi;
            }
        }
        let x0 = off * nx + cur_lo * ux;
        let y0 = off * ny + cur_lo * uy;
        let x1 = off * nx + cur_hi * ux;
        let y1 = off * ny + cur_hi * uy;
        out.push(canonical_seg(x0, y0, x1, y1, topo_id, hidden));
    }

    out.sort_by(|a, b| {
        a.hidden
            .cmp(&b.hidden)
            .then_with(|| a.topo_id.cmp(&b.topo_id))
            .then_with(|| seg_key(a).cmp(&seg_key(b)))
    });
    out
}

fn compute_bounds(segments: &[Seg2D]) -> (f64, f64, f64, f64) {
    let Some(first) = segments.first() else {
        return (0.0, 0.0, 0.0, 0.0);
    };
    let mut min_x = first.x0.min(first.x1);
    let mut max_x = first.x0.max(first.x1);
    let mut min_y = first.y0.min(first.y1);
    let mut max_y = first.y0.max(first.y1);
    for seg in segments.iter().skip(1) {
        min_x = min_x.min(seg.x0).min(seg.x1);
        max_x = max_x.max(seg.x0).max(seg.x1);
        min_y = min_y.min(seg.y0).min(seg.y1);
        max_y = max_y.max(seg.y0).max(seg.y1);
    }
    (min_x, min_y, max_x, max_y)
}
