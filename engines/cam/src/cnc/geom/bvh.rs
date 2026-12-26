use crate::geom::Point2;

use super::{distance_sq_to_segment, segments_cross};

#[derive(Clone, Copy)]
pub(super) struct EdgeBox {
    pub(super) a: Point2,
    pub(super) b: Point2,
    pub(super) min_x: f64,
    pub(super) max_x: f64,
    pub(super) min_y: f64,
    pub(super) max_y: f64,
    pub(super) idx: usize,
}

impl EdgeBox {
    pub(super) fn from_ring(ring: &[Point2]) -> Vec<Self> {
        let count = ring.len();
        let mut edges = Vec::with_capacity(count);
        for (idx, &a) in ring.iter().enumerate() {
            let Some(&b) = ring.get((idx + 1) % count) else {
                continue;
            };
            edges.push(Self {
                a,
                b,
                min_x: a.x.min(b.x),
                max_x: a.x.max(b.x),
                min_y: a.y.min(b.y),
                max_y: a.y.max(b.y),
                idx,
            });
        }
        edges
    }

    fn overlaps(&self, min_x: f64, max_x: f64, min_y: f64, max_y: f64) -> bool {
        !(self.max_x < min_x || self.min_x > max_x || self.max_y < min_y || self.min_y > max_y)
    }

    fn box_dist_sq(&self, p: Point2) -> f64 {
        let dx = (self.min_x - p.x).max(0.0).max(p.x - self.max_x);
        let dy = (self.min_y - p.y).max(0.0).max(p.y - self.max_y);
        dx * dx + dy * dy
    }
}

struct BvhNode {
    min_x: f64,
    max_x: f64,
    min_y: f64,
    max_y: f64,
    left: usize,
    right: usize,
    start: usize,
    len: usize,
}

impl BvhNode {
    fn overlaps(&self, min_x: f64, max_x: f64, min_y: f64, max_y: f64) -> bool {
        !(self.max_x < min_x || self.min_x > max_x || self.max_y < min_y || self.min_y > max_y)
    }

    fn box_dist_sq(&self, p: Point2) -> f64 {
        let dx = (self.min_x - p.x).max(0.0).max(p.x - self.max_x);
        let dy = (self.min_y - p.y).max(0.0).max(p.y - self.max_y);
        dx * dx + dy * dy
    }
}

pub(super) struct EdgeBvh {
    pub(super) edges: Vec<EdgeBox>,
    nodes: Vec<BvhNode>,
}

const BVH_LEAF: usize = 8;

impl EdgeBvh {
    pub(super) fn build(mut edges: Vec<EdgeBox>) -> Self {
        let mut nodes = Vec::with_capacity(edges.len().saturating_mul(2));
        let len = edges.len();
        if len > 0 {
            Self::build_node(&mut edges, &mut nodes, 0, len);
        }
        Self { edges, nodes }
    }

    fn build_node(
        edges: &mut [EdgeBox],
        nodes: &mut Vec<BvhNode>,
        start: usize,
        len: usize,
    ) -> usize {
        let (min_x, max_x, min_y, max_y) =
            edges
                .get(start..start + len)
                .map_or((0.0, 0.0, 0.0, 0.0), |slice| {
                    slice.iter().fold(
                        (
                            f64::INFINITY,
                            f64::NEG_INFINITY,
                            f64::INFINITY,
                            f64::NEG_INFINITY,
                        ),
                        |(lx, hx, ly, hy), e| {
                            (
                                lx.min(e.min_x),
                                hx.max(e.max_x),
                                ly.min(e.min_y),
                                hy.max(e.max_y),
                            )
                        },
                    )
                });
        let me = nodes.len();
        nodes.push(BvhNode {
            min_x,
            max_x,
            min_y,
            max_y,
            left: 0,
            right: 0,
            start,
            len,
        });
        if len <= BVH_LEAF {
            return me;
        }
        let split_x = (max_x - min_x) >= (max_y - min_y);
        let mid = len / 2;
        if let Some(slice) = edges.get_mut(start..start + len) {
            slice.select_nth_unstable_by(mid, |a, b| {
                let ca = if split_x {
                    a.min_x + a.max_x
                } else {
                    a.min_y + a.max_y
                };
                let cb = if split_x {
                    b.min_x + b.max_x
                } else {
                    b.min_y + b.max_y
                };
                ca.total_cmp(&cb)
            });
        }
        let left = Self::build_node(edges, nodes, start, mid);
        let right = Self::build_node(edges, nodes, start + mid, len - mid);
        if let Some(node) = nodes.get_mut(me) {
            node.left = left;
            node.right = right;
            node.len = 0;
        }
        me
    }

    pub(super) fn hits_any(&self, query: &EdgeBox, skip_adj: Option<usize>) -> bool {
        let Some(root) = self.nodes.first() else {
            return false;
        };
        if !root.overlaps(query.min_x, query.max_x, query.min_y, query.max_y) {
            return false;
        }
        let mut stack = [0usize; 64];
        let mut sp = 1usize;
        while sp > 0 {
            sp -= 1;
            let Some(&node_idx) = stack.get(sp) else {
                break;
            };
            let Some(node) = self.nodes.get(node_idx) else {
                continue;
            };
            if node.len > 0 {
                let Some(slice) = self.edges.get(node.start..node.start + node.len) else {
                    continue;
                };
                for e in slice {
                    if !e.overlaps(query.min_x, query.max_x, query.min_y, query.max_y) {
                        continue;
                    }
                    if let Some(count) = skip_adj
                        && (e.idx <= query.idx
                            || (query.idx + 1) % count == e.idx
                            || (e.idx + 1) % count == query.idx)
                    {
                        continue;
                    }
                    if segments_cross(query.a, query.b, e.a, e.b) {
                        return true;
                    }
                }
            } else {
                for child in [node.left, node.right] {
                    if let Some(cn) = self.nodes.get(child)
                        && cn.overlaps(query.min_x, query.max_x, query.min_y, query.max_y)
                        && let Some(slot) = stack.get_mut(sp)
                    {
                        *slot = child;
                        sp += 1;
                    }
                }
            }
        }
        false
    }

    pub(super) fn closer_than(&self, point: Point2, limit_sq: f64) -> bool {
        let Some(root) = self.nodes.first() else {
            return false;
        };
        if root.box_dist_sq(point) >= limit_sq {
            return false;
        }
        let mut stack = [0usize; 64];
        let mut sp = 1usize;
        while sp > 0 {
            sp -= 1;
            let Some(&node_idx) = stack.get(sp) else {
                break;
            };
            let Some(node) = self.nodes.get(node_idx) else {
                continue;
            };
            if node.len > 0 {
                let Some(slice) = self.edges.get(node.start..node.start + node.len) else {
                    continue;
                };
                for e in slice {
                    if e.box_dist_sq(point) >= limit_sq {
                        continue;
                    }
                    if distance_sq_to_segment(point, e.a, e.b) < limit_sq {
                        return true;
                    }
                }
            } else {
                for child in [node.left, node.right] {
                    if let Some(cn) = self.nodes.get(child)
                        && cn.box_dist_sq(point) < limit_sq
                        && let Some(slot) = stack.get_mut(sp)
                    {
                        *slot = child;
                        sp += 1;
                    }
                }
            }
        }
        false
    }
}
