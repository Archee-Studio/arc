use std::cmp::Ordering;

use super::{EPS, Point, Segment, closest_pair_mid};

const LEAF_SIZE: usize = 4;
const INV_EPS: f64 = 1e-6;
const AREA_EPS: f64 = 1e-12;
const PRUNE_REL: f64 = 1.0 + 1e-14;
const PRUNE_ABS: f64 = 1e-12;

#[derive(Clone, Copy, Debug)]
struct Aabb {
    min_x: f64,
    max_x: f64,
    min_y: f64,
    max_y: f64,
}

impl Aabb {
    const EMPTY: Self = Self {
        min_x: 0.0,
        max_x: 0.0,
        min_y: 0.0,
        max_y: 0.0,
    };

    fn of_seg(s: Segment) -> Self {
        Self {
            min_x: s.a[0].min(s.b[0]),
            max_x: s.a[0].max(s.b[0]),
            min_y: s.a[1].min(s.b[1]),
            max_y: s.a[1].max(s.b[1]),
        }
    }

    fn min_dist_sq(self, other: Self) -> f64 {
        let dx = if self.max_x < other.min_x {
            other.min_x - self.max_x
        } else if other.max_x < self.min_x {
            self.min_x - other.max_x
        } else {
            0.0
        };
        let dy = if self.max_y < other.min_y {
            other.min_y - self.max_y
        } else if other.max_y < self.min_y {
            self.min_y - other.max_y
        } else {
            0.0
        };
        dx * dx + dy * dy
    }

    fn contains_point(self, point: Point) -> bool {
        point[0] >= self.min_x
            && point[0] <= self.max_x
            && point[1] >= self.min_y
            && point[1] <= self.max_y
    }
}

#[derive(Clone, Copy, Debug)]
struct BvhNode {
    bounds: Aabb,
    left: usize,
    right: usize,
    count: usize,
}

#[derive(Clone, Copy)]
enum SplitAxis {
    X,
    Y,
}

#[derive(Clone, Copy)]
enum Winding {
    Ccw,
    Cw,
    Degenerate,
}

enum RayCast {
    Crossings(usize),
    Ambiguous,
}

#[derive(Debug)]
pub(super) struct EdgeBvh {
    nodes: Vec<BvhNode>,
    perm: Vec<usize>,
    boxes: Vec<Aabb>,
    root_bounds: Aabb,
}

fn node_bounds_and_centroids(
    perm: &[usize],
    boxes: &[Aabb],
    start: usize,
    end: usize,
) -> (Aabb, Aabb) {
    let mut min_x = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    let mut cmin_x = f64::INFINITY;
    let mut cmax_x = f64::NEG_INFINITY;
    let mut cmin_y = f64::INFINITY;
    let mut cmax_y = f64::NEG_INFINITY;
    for k in start..end {
        let Some(&idx) = perm.get(k) else { continue };
        let Some(&b) = boxes.get(idx) else { continue };
        min_x = min_x.min(b.min_x);
        max_x = max_x.max(b.max_x);
        min_y = min_y.min(b.min_y);
        max_y = max_y.max(b.max_y);
        let cx = (b.min_x + b.max_x) * 0.5;
        let cy = (b.min_y + b.max_y) * 0.5;
        cmin_x = cmin_x.min(cx);
        cmax_x = cmax_x.max(cx);
        cmin_y = cmin_y.min(cy);
        cmax_y = cmax_y.max(cy);
    }
    (
        Aabb {
            min_x,
            max_x,
            min_y,
            max_y,
        },
        Aabb {
            min_x: cmin_x,
            max_x: cmax_x,
            min_y: cmin_y,
            max_y: cmax_y,
        },
    )
}

fn partition_boxes(
    perm: &mut [usize],
    boxes: &[Aabb],
    start: usize,
    end: usize,
    centroids: Aabb,
) -> usize {
    let axis = if (centroids.max_x - centroids.min_x) >= (centroids.max_y - centroids.min_y) {
        SplitAxis::X
    } else {
        SplitAxis::Y
    };
    let mid_c = match axis {
        SplitAxis::X => (centroids.min_x + centroids.max_x) * 0.5,
        SplitAxis::Y => (centroids.min_y + centroids.max_y) * 0.5,
    };
    let mut left = start;
    let mut right = end;
    while left < right {
        let Some(&idx) = perm.get(left) else { break };
        let Some(&b) = boxes.get(idx) else { break };
        let cv = match axis {
            SplitAxis::X => (b.min_x + b.max_x) * 0.5,
            SplitAxis::Y => (b.min_y + b.max_y) * 0.5,
        };
        if cv < mid_c {
            left += 1;
        } else {
            right -= 1;
            perm.swap(left, right);
        }
    }
    if left == start || left == end {
        start + (end - start) / 2
    } else {
        left
    }
}

impl EdgeBvh {
    pub(super) fn build(edges: &[Segment]) -> Self {
        let n = edges.len();
        let mut boxes = Vec::with_capacity(n);
        let mut perm = Vec::with_capacity(n);
        for (i, &edge) in edges.iter().enumerate() {
            boxes.push(Aabb::of_seg(edge));
            perm.push(i);
        }
        if n == 0 {
            return Self {
                nodes: Vec::new(),
                perm,
                boxes,
                root_bounds: Aabb::EMPTY,
            };
        }
        let placeholder = BvhNode {
            bounds: Aabb::EMPTY,
            left: 0,
            right: 0,
            count: 0,
        };
        let mut nodes = Vec::with_capacity(n * 2);
        nodes.push(placeholder);
        let mut stack = Vec::with_capacity(64);
        stack.push((0_usize, 0_usize, n));
        while let Some((ni, start, end)) = stack.pop() {
            let (bounds, centroids) = node_bounds_and_centroids(&perm, &boxes, start, end);
            let count = end - start;
            if count <= LEAF_SIZE {
                if let Some(slot) = nodes.get_mut(ni) {
                    *slot = BvhNode {
                        bounds,
                        left: start,
                        right: 0,
                        count,
                    };
                }
                continue;
            }
            let mid = partition_boxes(&mut perm, &boxes, start, end, centroids);
            let left_i = nodes.len();
            nodes.push(placeholder);
            let right_i = nodes.len();
            nodes.push(placeholder);
            if let Some(slot) = nodes.get_mut(ni) {
                *slot = BvhNode {
                    bounds,
                    left: left_i,
                    right: right_i,
                    count: 0,
                };
            }
            stack.push((right_i, mid, end));
            stack.push((left_i, start, mid));
        }
        let root_bounds = nodes.first().map_or(Aabb::EMPTY, |nd| nd.bounds);
        Self {
            nodes,
            perm,
            boxes,
            root_bounds,
        }
    }

    pub(super) fn bounds_contain(&self, point: Point) -> bool {
        !self.nodes.is_empty() && self.root_bounds.contains_point(point)
    }

    fn ray_x(&self, edges: &[Segment], point: Point, stack: &mut Vec<usize>) -> bool {
        let (px, py) = (point[0], point[1]);
        if self.nodes.is_empty()
            || px >= self.root_bounds.max_x
            || py >= self.root_bounds.max_y
            || py < self.root_bounds.min_y
        {
            return false;
        }
        stack.clear();
        stack.push(0);
        let mut inside = false;
        while let Some(ni) = stack.pop() {
            let Some(nd) = self.nodes.get(ni) else {
                continue;
            };
            if nd.bounds.max_x <= px || nd.bounds.max_y <= py || nd.bounds.min_y > py {
                continue;
            }
            if nd.count == 0 {
                stack.push(nd.right);
                stack.push(nd.left);
                continue;
            }
            for k in nd.left..(nd.left + nd.count) {
                let Some(&idx) = self.perm.get(k) else {
                    continue;
                };
                let Some(e) = edges.get(idx) else { continue };
                let (a, b) = (e.b, e.a);
                if (a[1] > py) != (b[1] > py) {
                    let x = (b[0] - a[0]) * (py - a[1]) / (b[1] - a[1]) + a[0];
                    if px < x {
                        inside = !inside;
                    }
                }
            }
        }
        inside
    }

    fn try_ray_y(&self, edges: &[Segment], point: Point, stack: &mut Vec<usize>) -> RayCast {
        let (px, py) = (point[0], point[1]);
        stack.clear();
        stack.push(0);
        let mut flips = 0_usize;
        while let Some(ni) = stack.pop() {
            let Some(nd) = self.nodes.get(ni) else {
                continue;
            };
            if nd.bounds.max_y <= py || nd.bounds.max_x < px - EPS || nd.bounds.min_x > px + EPS {
                continue;
            }
            if nd.count == 0 {
                stack.push(nd.right);
                stack.push(nd.left);
                continue;
            }
            for k in nd.left..(nd.left + nd.count) {
                let Some(&idx) = self.perm.get(k) else {
                    continue;
                };
                let Some(e) = edges.get(idx) else { continue };
                let (a, b) = (e.b, e.a);
                if (a[0] - px).abs() <= EPS || (b[0] - px).abs() <= EPS {
                    return RayCast::Ambiguous;
                }
                if (a[0] > px) != (b[0] > px) {
                    let y = (b[1] - a[1]) * (px - a[0]) / (b[0] - a[0]) + a[1];
                    if (y - py).abs() <= EPS {
                        return RayCast::Ambiguous;
                    }
                    if py < y {
                        flips ^= 1;
                    }
                }
            }
        }
        RayCast::Crossings(flips)
    }

    pub(super) fn inside(&self, edges: &[Segment], point: Point, stack: &mut Vec<usize>) -> bool {
        if !self.bounds_contain(point) {
            return false;
        }
        let width = self.root_bounds.max_x - self.root_bounds.min_x;
        let height = self.root_bounds.max_y - self.root_bounds.min_y;
        if width > height
            && let RayCast::Crossings(flips) = self.try_ray_y(edges, point, stack)
        {
            return flips != 0;
        }
        self.ray_x(edges, point, stack)
    }

    fn segment_clear(
        &self,
        edges: &[Segment],
        skip_i: usize,
        skip_j: usize,
        a: Point,
        b: Point,
        stack: &mut Vec<usize>,
    ) -> bool {
        let q = Aabb {
            min_x: a[0].min(b[0]) - EPS,
            max_x: a[0].max(b[0]) + EPS,
            min_y: a[1].min(b[1]) - EPS,
            max_y: a[1].max(b[1]) + EPS,
        };
        stack.clear();
        stack.push(0);
        while let Some(ni) = stack.pop() {
            let Some(nd) = self.nodes.get(ni) else {
                continue;
            };
            if nd.bounds.max_x < q.min_x
                || nd.bounds.min_x > q.max_x
                || nd.bounds.max_y < q.min_y
                || nd.bounds.min_y > q.max_y
            {
                continue;
            }
            if nd.count == 0 {
                stack.push(nd.right);
                stack.push(nd.left);
                continue;
            }
            for k in nd.left..(nd.left + nd.count) {
                let Some(&idx) = self.perm.get(k) else {
                    continue;
                };
                if idx == skip_i || idx == skip_j {
                    continue;
                }
                let Some(&s) = edges.get(idx) else { continue };
                if seg_blocks(s, a, b) {
                    return false;
                }
            }
        }
        true
    }
}

fn seg_blocks(s: Segment, a: Point, b: Point) -> bool {
    let o1 = super::orientation(a, b, s.a);
    let o2 = super::orientation(a, b, s.b);
    if (o1 > 0.0 && o2 > 0.0) || (o1 < 0.0 && o2 < 0.0) {
        return false;
    }
    let o3 = super::orientation(s.a, s.b, a);
    let o4 = super::orientation(s.a, s.b, b);
    !((o3 > 0.0 && o4 > 0.0) || (o3 < 0.0 && o4 < 0.0))
}

fn fast_inside(
    bvh: &EdgeBvh,
    edges: &[Segment],
    lo: usize,
    hi: usize,
    mid: Point,
    winding: Winding,
    stack: &mut Vec<usize>,
) -> bool {
    let ccw_sign = match winding {
        Winding::Ccw => 1.0,
        Winding::Cw => -1.0,
        Winding::Degenerate => return bvh.inside(edges, mid, stack),
    };
    if let Some(&e) = edges.get(lo) {
        let (edx, edy) = (e.b[0] - e.a[0], e.b[1] - e.a[1]);
        let len2 = edx.mul_add(edx, edy * edy);
        if len2 > 0.0 {
            let t = ((mid[0] - e.a[0]) * edx + (mid[1] - e.a[1]) * edy) / len2;
            if t > INV_EPS && t < 1.0 - INV_EPS {
                let foot = [e.a[0] + t * edx, e.a[1] + t * edy];
                let (vx, vy) = (mid[0] - foot[0], mid[1] - foot[1]);
                let vlen = vx.hypot(vy);
                let elen = len2.sqrt();
                if vlen > EPS {
                    let (nx, ny) = (-edy * ccw_sign, edx * ccw_sign);
                    let s = (vx * nx + vy * ny) / (vlen * elen);
                    if s.abs() > INV_EPS && bvh.segment_clear(edges, lo, hi, foot, mid, stack) {
                        return s > 0.0;
                    }
                }
            }
        }
    }
    bvh.inside(edges, mid, stack)
}

fn is_better_hit(best: Option<(f64, usize, usize)>, d: f64, lo: usize, hi: usize) -> bool {
    match best {
        None => true,
        Some((b, bi, bj)) => match d.total_cmp(&b) {
            Ordering::Less => true,
            Ordering::Equal => (lo, hi) < (bi, bj),
            Ordering::Greater => false,
        },
    }
}

fn prune_limit_sq(best: Option<(f64, usize, usize)>) -> f64 {
    match best {
        Some((b, ..)) => {
            let lim = b * PRUNE_REL + PRUNE_ABS;
            lim * lim
        }
        None => f64::INFINITY,
    }
}

fn consider_pair(
    bvh: &EdgeBvh,
    edges: &[Segment],
    winding: Winding,
    pair: (usize, usize),
    best: &mut Option<(f64, usize, usize)>,
    qstack: &mut Vec<usize>,
) {
    let (lo, hi) = pair;
    let (Some(&ea), Some(&eb)) = (edges.get(lo), edges.get(hi)) else {
        return;
    };
    let (d, mid) = closest_pair_mid(ea, eb);
    if !is_better_hit(*best, d, lo, hi) {
        return;
    }
    if d > EPS && !fast_inside(bvh, edges, lo, hi, mid, winding, qstack) {
        return;
    }
    *best = Some((d, lo, hi));
}

pub(super) fn thinnest_wall_edges(edges: &[Segment]) -> Option<(f64, usize, usize)> {
    let n = edges.len();
    if n < 4 {
        return None;
    }
    let area2: f64 = edges
        .iter()
        .map(|e| e.a[0].mul_add(e.b[1], -(e.b[0] * e.a[1])))
        .sum();
    let winding = if area2.abs() <= AREA_EPS {
        Winding::Degenerate
    } else if area2 >= 0.0 {
        Winding::Ccw
    } else {
        Winding::Cw
    };
    let bvh = EdgeBvh::build(edges);
    let mut qstack = Vec::with_capacity(64);
    let mut best: Option<(f64, usize, usize)> = None;
    for i in 0..n {
        for step in 2_usize..4 {
            let j = (i + step) % n;
            let pair = if i < j { (i, j) } else { (j, i) };
            if pair.1 == pair.0 + 1 || (pair.0 == 0 && pair.1 == n - 1) {
                continue;
            }
            consider_pair(&bvh, edges, winding, pair, &mut best, &mut qstack);
        }
    }
    let mut stk: Vec<(usize, f64)> = Vec::with_capacity(64);
    for i in 0..n {
        if let Some((bd, bi, _)) = best
            && bd <= 0.0
            && i > bi
        {
            break;
        }
        let Some(&bi_box) = bvh.boxes.get(i) else {
            continue;
        };
        let Some(root) = bvh.nodes.first() else {
            break;
        };
        let mut lim_sq = prune_limit_sq(best);
        let root_d2 = bi_box.min_dist_sq(root.bounds);
        if root_d2 > lim_sq {
            continue;
        }
        stk.clear();
        stk.push((0, root_d2));
        while let Some((ni, nd2)) = stk.pop() {
            if nd2 > lim_sq {
                continue;
            }
            let Some(nd) = bvh.nodes.get(ni) else {
                continue;
            };
            if nd.count > 0 {
                for k in nd.left..(nd.left + nd.count) {
                    let Some(&j) = bvh.perm.get(k) else { continue };
                    if j <= i || j == i + 1 || (i == 0 && j == n - 1) {
                        continue;
                    }
                    let Some(&bj_box) = bvh.boxes.get(j) else {
                        continue;
                    };
                    if bi_box.min_dist_sq(bj_box) > lim_sq {
                        continue;
                    }
                    consider_pair(&bvh, edges, winding, (i, j), &mut best, &mut qstack);
                    lim_sq = prune_limit_sq(best);
                }
                continue;
            }
            let (Some(lc), Some(rc)) = (bvh.nodes.get(nd.left), bvh.nodes.get(nd.right)) else {
                continue;
            };
            let ld2 = bi_box.min_dist_sq(lc.bounds);
            let rd2 = bi_box.min_dist_sq(rc.bounds);
            let (first, second) = if ld2 <= rd2 {
                ((nd.right, rd2), (nd.left, ld2))
            } else {
                ((nd.left, ld2), (nd.right, rd2))
            };
            if first.1 <= lim_sq {
                stk.push(first);
            }
            if second.1 <= lim_sq {
                stk.push(second);
            }
        }
    }
    best
}
