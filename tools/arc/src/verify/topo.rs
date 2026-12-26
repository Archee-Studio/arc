mod spans;

use std::collections::BTreeMap;

use arc_design::{Design, Node, Value};
use arc_solid::{Body, Box3, Leaf, Shape, V3, leaves_disjoint};

use spans::post_cut_connected;

use crate::ask::note::{Note, base_path, node_map, placed};

const MIN_OFFSET: f64 = 0.02;
const MAX_OFFSET: f64 = 0.25;
const ZFIGHT_PAD: f64 = MAX_OFFSET + 0.05;
const MIN_OVERLAP_AREA: f64 = 5.0;
const NORMAL_DOT: f64 = 1.0 - 1e-3;
const TOUCH_GAP: f64 = 0.05;
const SEAM_EPS: f64 = 1e-3;
const SPAN_EPS: f64 = 1e-9;
const TURN_STEP_MIN: f64 = 0.5;
const EDGE_MIN: f64 = 1.0;
const BVH_MIN_LEAVES: usize = 16;
const CUT_BVH_MIN_LEAVES: usize = 8;
const FRACS: [f64; 7] = [0.02, 0.08, 0.25, 0.5, 0.75, 0.92, 0.98];

#[derive(Clone, Copy)]
struct FacePlane {
    normal: V3,
    offset: f64,
    u: V3,
    v: V3,
    u_min: f64,
    u_max: f64,
    v_min: f64,
    v_max: f64,
    outer_r: Option<f64>,
}

impl FacePlane {
    fn from_rect(
        normal: V3,
        center: V3,
        u: V3,
        v: V3,
        u_half: f64,
        v_half: f64,
        outer_r: Option<f64>,
    ) -> Self {
        let (um, vm) = (u.dot(center), v.dot(center));
        Self {
            normal,
            offset: normal.dot(center),
            u,
            v,
            u_min: um - u_half,
            u_max: um + u_half,
            v_min: vm - v_half,
            v_max: vm + v_half,
            outer_r,
        }
    }

    fn proj_span(&self, axis: V3) -> (f64, f64) {
        let (u0, u1) = (self.u * self.u_min, self.u * self.u_max);
        let (v0, v1) = (self.v * self.v_min, self.v * self.v_max);
        let (a, b, c, d) = (
            axis.dot(u0 + v0),
            axis.dot(u0 + v1),
            axis.dot(u1 + v0),
            axis.dot(u1 + v1),
        );
        (a.min(b).min(c.min(d)), a.max(b).max(c.max(d)))
    }

    fn overlap_area(&self, other: &Self) -> f64 {
        let (ou0, ou1) = other.proj_span(self.u);
        let (ov0, ov1) = other.proj_span(self.v);
        (self.u_max.min(ou1) - self.u_min.max(ou0)).max(0.0)
            * (self.v_max.min(ov1) - self.v_min.max(ov0)).max(0.0)
    }
}

#[derive(Clone, Copy)]
struct BvhNode {
    bounds: Box3,
    left: usize,
    right: usize,
    max_idx: usize,
    leaf: bool,
}

#[derive(Default)]
struct Bvh {
    nodes: Vec<BvhNode>,
    root: Option<usize>,
    loose: Vec<usize>,
}

fn box_finite(b: &Box3) -> bool {
    b.low.x.is_finite()
        && b.low.y.is_finite()
        && b.low.z.is_finite()
        && b.high.x.is_finite()
        && b.high.y.is_finite()
        && b.high.z.is_finite()
}

fn box_union(a: &Box3, b: &Box3) -> Box3 {
    let low = V3::new(
        a.low.x.min(b.low.x),
        a.low.y.min(b.low.y),
        a.low.z.min(b.low.z),
    );
    let high = V3::new(
        a.high.x.max(b.high.x),
        a.high.y.max(b.high.y),
        a.high.z.max(b.high.z),
    );
    Box3 { low, high }
}

fn box_mid(b: &Box3) -> V3 {
    V3::new(
        (b.low.x + b.high.x) * 0.5,
        (b.low.y + b.high.y) * 0.5,
        (b.low.z + b.high.z) * 0.5,
    )
}

fn build_rec(
    nodes: &mut Vec<BvhNode>,
    order: &mut [usize],
    items: &[&Leaf],
) -> Option<(usize, usize)> {
    let count = order.len();
    let first_idx = *order.first()?;
    let first_box = items.get(first_idx)?.bounds;
    if count == 1 {
        let id = nodes.len();
        nodes.push(BvhNode {
            bounds: first_box,
            left: first_idx,
            right: 0,
            max_idx: first_idx,
            leaf: true,
        });
        return Some((id, first_idx));
    }
    let mut merged = first_box;
    let mut lo = box_mid(&first_box);
    let mut hi = lo;
    for &idx in order.iter().skip(1) {
        let Some(leaf) = items.get(idx) else {
            continue;
        };
        merged = box_union(&merged, &leaf.bounds);
        let m = box_mid(&leaf.bounds);
        lo = V3::new(lo.x.min(m.x), lo.y.min(m.y), lo.z.min(m.z));
        hi = V3::new(hi.x.max(m.x), hi.y.max(m.y), hi.z.max(m.z));
    }
    let (ex, ey, ez) = (hi.x - lo.x, hi.y - lo.y, hi.z - lo.z);
    let (axis, pivot) = if ex >= ey && ex >= ez {
        (0u8, (lo.x + hi.x) * 0.5)
    } else if ey >= ez {
        (1u8, (lo.y + hi.y) * 0.5)
    } else {
        (2u8, (lo.z + hi.z) * 0.5)
    };
    let mut split = 0usize;
    for scan in 0..count {
        let c = order
            .get(scan)
            .and_then(|&idx| items.get(idx))
            .map_or(0.0, |leaf| {
                let m = box_mid(&leaf.bounds);
                match axis {
                    0 => m.x,
                    1 => m.y,
                    _ => m.z,
                }
            });
        if c < pivot {
            order.swap(split, scan);
            split += 1;
        }
    }
    if split == 0 || split == count {
        split = count / 2;
    }
    let id = nodes.len();
    nodes.push(BvhNode {
        bounds: merged,
        left: 0,
        right: 0,
        max_idx: 0,
        leaf: false,
    });
    let (lslice, rslice) = order.split_at_mut_checked(split)?;
    let (left, max_l) = build_rec(nodes, lslice, items)?;
    let (right, max_r) = build_rec(nodes, rslice, items)?;
    let max_idx = max_l.max(max_r);
    if let Some(node) = nodes.get_mut(id) {
        node.left = left;
        node.right = right;
        node.max_idx = max_idx;
    }
    Some((id, max_idx))
}

impl Bvh {
    fn build(items: &[&Leaf]) -> Self {
        let mut nodes = Vec::with_capacity(items.len().saturating_mul(2));
        let mut order = Vec::with_capacity(items.len());
        let mut loose = Vec::new();
        for (idx, leaf) in items.iter().enumerate() {
            if box_finite(&leaf.bounds) {
                order.push(idx);
            } else {
                loose.push(idx);
            }
        }
        let root = build_rec(&mut nodes, &mut order, items).map(|(id, _)| id);
        Self { nodes, root, loose }
    }

    fn query(
        &self,
        q: &Box3,
        gap: f64,
        min_excl: Option<usize>,
        stack: &mut Vec<usize>,
        out: &mut Vec<usize>,
    ) {
        stack.clear();
        out.clear();
        let Some(root_idx) = self.root else {
            return;
        };
        stack.push(root_idx);
        while let Some(id) = stack.pop() {
            let Some(node) = self.nodes.get(id) else {
                continue;
            };
            if min_excl.is_some_and(|m| node.max_idx <= m) || !node.bounds.meets(q, gap) {
                continue;
            }
            if node.leaf {
                out.push(node.left);
            } else {
                stack.push(node.left);
                stack.push(node.right);
            }
        }
    }
}

fn is_exempt_leaf(nodes: &BTreeMap<&str, &Node>, leaf: &Leaf) -> bool {
    let Some(node) = nodes.get(base_path(&leaf.path)) else {
        return false;
    };
    node.hint("cad", "machined").and_then(Value::flag) == Some(true)
        || node.hint("cad", "overlap").is_some()
}

fn push_faces(leaf: &Leaf, out: &mut Vec<FacePlane>) {
    match &leaf.shape {
        Shape::Extrude { outline, length } => {
            if !length.is_finite() || *length <= 0.0 {
                return;
            }
            let ((y0, z0), (y1, z1)) = outline.bounds();
            let (hy, hz) = ((y1 - y0) * 0.5, (z1 - z0) * 0.5);
            let (ym, zm) = ((y0 + y1) * 0.5, (z0 + z1) * 0.5);
            if hy * hz > 0.25 {
                let c0 = leaf.pose.apply(V3::new(0.0, ym, zm));
                let c1 = leaf.pose.apply(V3::new(*length, ym, zm));
                let (py, pz) = (leaf.pose.y, leaf.pose.z);
                out.push(FacePlane::from_rect(-leaf.pose.x, c0, py, pz, hy, hz, None));
                out.push(FacePlane::from_rect(leaf.pose.x, c1, py, pz, hy, hz, None));
            }
            let mut area = 0.0;
            for e in outline.edges() {
                area += e.a.0 * e.b.1 - e.b.0 * e.a.1;
            }
            let sign = if area >= 0.0 { 1.0 } else { -1.0 };
            for e in outline.edges() {
                if e.bulge.abs() > 1e-4 {
                    continue;
                }
                let (dy, dz) = (e.b.0 - e.a.0, e.b.1 - e.a.1);
                let elen = dy.hypot(dz);
                if elen < EDGE_MIN {
                    continue;
                }
                let normal = leaf
                    .pose
                    .turn(V3::new(0.0, sign * dz / elen, -sign * dy / elen))
                    .unit();
                let u = leaf.pose.turn(V3::new(0.0, dy / elen, dz / elen)).unit();
                let v = leaf.pose.x.unit();
                let mid = leaf.pose.apply(V3::new(
                    *length * 0.5,
                    (e.a.0 + e.b.0) * 0.5,
                    (e.a.1 + e.b.1) * 0.5,
                ));
                out.push(FacePlane::from_rect(
                    normal,
                    mid,
                    u,
                    v,
                    elen * 0.5,
                    *length * 0.5,
                    None,
                ));
            }
        }
        Shape::Turn { outline, sweep } => {
            if *sweep <= 0.0 {
                return;
            }
            let ((lo, _), (hi, outer_r)) = outline.bounds();
            if !lo.is_finite() || !hi.is_finite() || hi <= lo || outer_r <= 0.5 {
                return;
            }
            let (c0, c1) = (leaf.pose.apply(V3::X * lo), leaf.pose.apply(V3::X * hi));
            let (py, pz) = (leaf.pose.y, leaf.pose.z);
            out.push(FacePlane::from_rect(
                -leaf.pose.x,
                c0,
                py,
                pz,
                outer_r,
                outer_r,
                Some(outer_r),
            ));
            out.push(FacePlane::from_rect(
                leaf.pose.x,
                c1,
                py,
                pz,
                outer_r,
                outer_r,
                Some(outer_r),
            ));
        }
    }
}

fn first_zfight_delta(faces_a: &[FacePlane], faces_b: &[FacePlane]) -> Option<f64> {
    for fa in faces_a {
        for fb in faces_b {
            if fa.normal.dot(fb.normal) <= NORMAL_DOT {
                continue;
            }
            if let (Some(ra), Some(rb)) = (fa.outer_r, fb.outer_r)
                && (ra - rb).abs() > TURN_STEP_MIN
            {
                continue;
            }
            let delta = (fa.offset - fb.offset).abs();
            if delta > MIN_OFFSET && delta <= MAX_OFFSET && fa.overlap_area(fb) > MIN_OVERLAP_AREA {
                return Some(delta);
            }
        }
    }
    None
}

struct Dsu {
    parent: Vec<usize>,
    rank: Vec<u8>,
}

impl Dsu {
    fn new(n: usize) -> Self {
        Self {
            parent: (0..n).collect(),
            rank: vec![0; n],
        }
    }

    fn find(&mut self, mut x: usize) -> usize {
        while let Some(&p) = self.parent.get(x) {
            if p == x {
                break;
            }
            let gp = self.parent.get(p).copied().unwrap_or(p);
            if let Some(slot) = self.parent.get_mut(x) {
                *slot = gp;
            }
            x = gp;
        }
        x
    }

    fn union(&mut self, a: usize, b: usize) {
        let (ra, rb) = (self.find(a), self.find(b));
        if ra == rb {
            return;
        }
        let (ka, kb) = (
            self.rank.get(ra).copied().unwrap_or(0),
            self.rank.get(rb).copied().unwrap_or(0),
        );
        if ka < kb {
            if let Some(slot) = self.parent.get_mut(ra) {
                *slot = rb;
            }
        } else {
            if let Some(slot) = self.parent.get_mut(rb) {
                *slot = ra;
            }
            if ka == kb
                && let Some(slot) = self.rank.get_mut(ra)
            {
                *slot = slot.saturating_add(1);
            }
        }
    }
}

fn face_slice<'a>(pool: &'a [FacePlane], ranges: &[(usize, usize)], idx: usize) -> &'a [FacePlane] {
    ranges
        .get(idx)
        .and_then(|&(s, e)| pool.get(s..e))
        .unwrap_or(&[])
}

fn check_body(design: &Design, body: &Body, nodes: &BTreeMap<&str, &Node>, out: &mut Vec<Note>) {
    let adds: Vec<&Leaf> = body.leaves.iter().filter(|l| !l.cut).collect();
    if adds.len() < 2 {
        return;
    }
    let skip_islands = nodes.get(base_path(&body.path)).is_some_and(|node| {
        node.hint("cad", "overlap").is_some()
            || node.hint("cad", "whole").and_then(Value::flag) == Some(true)
    });
    let mut face_pool = Vec::with_capacity(adds.len().saturating_mul(6));
    let mut face_ranges = Vec::with_capacity(adds.len());
    for leaf in &adds {
        let start = face_pool.len();
        if !is_exempt_leaf(nodes, leaf) {
            push_faces(leaf, &mut face_pool);
        }
        face_ranges.push((start, face_pool.len()));
    }
    let cuts: Vec<&Leaf> = if skip_islands {
        Vec::new()
    } else {
        body.leaves.iter().filter(|l| l.cut).collect()
    };
    let cut_bvh = (!skip_islands && cuts.len() > CUT_BVH_MIN_LEAVES).then(|| Bvh::build(&cuts));
    let add_bvh = (adds.len() > BVH_MIN_LEAVES).then(|| Bvh::build(&adds));
    let mut dsu = Dsu::new(if skip_islands { 0 } else { adds.len() });
    let mut zfight_hits: Vec<(usize, usize, f64)> = Vec::new();
    let (mut stack, mut cands, mut blocking) = (
        Vec::with_capacity(64),
        Vec::with_capacity(64),
        Vec::with_capacity(32),
    );

    let mut visit_pair = |i: usize, j: usize, a: &Leaf, b: &Leaf, stack: &mut Vec<usize>| {
        let (fa, fb) = (
            face_slice(&face_pool, &face_ranges, i),
            face_slice(&face_pool, &face_ranges, j),
        );
        if !fa.is_empty()
            && !fb.is_empty()
            && a.bounds.meets(&b.bounds, ZFIGHT_PAD)
            && let Some(delta) = first_zfight_delta(fa, fb)
        {
            zfight_hits.push((i, j, delta));
        }
        if !skip_islands
            && dsu.find(i) != dsu.find(j)
            && a.bounds.meets(&b.bounds, TOUCH_GAP)
            && !leaves_disjoint(a, b, TOUCH_GAP)
            && let Some(ov) = a.bounds.overlap(&b.bounds, TOUCH_GAP)
        {
            blocking.clear();
            if let Some(bvh) = &cut_bvh {
                bvh.query(&ov, TOUCH_GAP, None, stack, &mut blocking);
                for &ci in &bvh.loose {
                    if cuts.get(ci).is_some_and(|c| c.bounds.meets(&ov, TOUCH_GAP)) {
                        blocking.push(ci);
                    }
                }
            } else {
                for (ci, c) in cuts.iter().enumerate() {
                    if c.bounds.meets(&ov, TOUCH_GAP) {
                        blocking.push(ci);
                    }
                }
            }
            if post_cut_connected(a, b, &cuts, &blocking, &ov) {
                dsu.union(i, j);
            }
        }
    };

    if let Some(bvh) = &add_bvh {
        for (i, a) in adds.iter().enumerate() {
            if box_finite(&a.bounds) {
                bvh.query(&a.bounds, ZFIGHT_PAD, Some(i), &mut stack, &mut cands);
                for &j in &cands {
                    if let Some(b) = adds.get(j) {
                        visit_pair(i, j, a, b, &mut stack);
                    }
                }
                for &j in &bvh.loose {
                    if j > i
                        && let Some(b) = adds.get(j)
                    {
                        visit_pair(i, j, a, b, &mut stack);
                    }
                }
            } else {
                for (j, b) in adds.iter().enumerate().skip(i + 1) {
                    visit_pair(i, j, a, b, &mut stack);
                }
            }
        }
        zfight_hits.sort_by_key(|&(i, j, _)| (i, j));
    } else {
        for (i, a) in adds.iter().enumerate() {
            for (j, b) in adds.iter().enumerate().skip(i + 1) {
                visit_pair(i, j, a, b, &mut stack);
            }
        }
    }

    for (i, j, delta) in zfight_hits {
        if let (Some(a), Some(b)) = (adds.get(i), adds.get(j)) {
            out.push(placed(
                design,
                &b.path,
                format!(
                    "near-coplanar faces between `{}` and `{}` differ by {delta:.3} mm",
                    a.path, b.path
                ),
                "align both faces flush or increase the intentional step above 0.25 mm",
            ));
        }
    }
    if skip_islands {
        return;
    }
    let root0 = dsu.find(0);
    let mut seen_roots = vec![false; adds.len()];
    if let Some(slot) = seen_roots.get_mut(root0) {
        *slot = true;
    }
    let (mut island_count, mut stray_idx) = (1usize, None);
    for i in 1..adds.len() {
        let r = dsu.find(i);
        if let Some(slot) = seen_roots.get_mut(r)
            && !*slot
        {
            *slot = true;
            island_count += 1;
            if stray_idx.is_none() {
                stray_idx = Some(i);
            }
        }
    }
    if let Some(idx) = stray_idx {
        let fallback = adds.first().map_or(body.path.as_str(), |l| l.path.as_str());
        let stray = adds.get(idx).map_or(fallback, |l| l.path.as_str());
        out.push(placed(
            design,
            stray,
            format!(
                "`{}` splits into {island_count} disconnected solid islands",
                body.path
            ),
            "check join offsets or cuts that separate solid parts of this body",
        ));
    }
}

pub(crate) fn check(design: &Design, bodies: &[Body]) -> Vec<Note> {
    let nodes = node_map(&design.root);
    let mut out = Vec::new();
    for body in bodies {
        check_body(design, body, &nodes, &mut out);
    }
    out
}

#[cfg(test)]
#[path = "topo.test.rs"]
mod tests;
