use std::f64::consts::TAU;

use super::{EPS, Segment, Side};

const LEAF_SIZE: usize = 4;

#[derive(Clone, Copy, Debug)]
struct ZNode {
    min_z: f64,
    max_z: f64,
    max_r: f64,
    left: usize,
    right: usize,
    count: usize,
}

struct ZBvh {
    nodes: Vec<ZNode>,
    perm: Vec<usize>,
}

fn edge_radius_at(edge: Segment, z: f64) -> f64 {
    let span = edge.b[0] - edge.a[0];
    if span.abs() <= EPS {
        edge.a[1].max(edge.b[1])
    } else {
        let t = (z - edge.a[0]) / span;
        (edge.a[1] + t * (edge.b[1] - edge.a[1])).max(edge.a[1].min(edge.b[1]))
    }
}

fn push_children_by_radius(nodes: &[ZNode], node: &ZNode, thresh: f64, stack: &mut Vec<usize>) {
    let (Some(lc), Some(rc)) = (nodes.get(node.left), nodes.get(node.right)) else {
        return;
    };
    let (first, second) = if lc.max_r >= rc.max_r {
        ((node.right, rc.max_r), (node.left, lc.max_r))
    } else {
        ((node.left, lc.max_r), (node.right, rc.max_r))
    };
    if first.1 > thresh {
        stack.push(first.0);
    }
    if second.1 > thresh {
        stack.push(second.0);
    }
}

fn z_node_bounds(
    perm: &[usize],
    edges: &[Segment],
    start: usize,
    end: usize,
) -> (f64, f64, f64, f64, f64) {
    let mut min_z = f64::INFINITY;
    let mut max_z = f64::NEG_INFINITY;
    let mut max_r = f64::NEG_INFINITY;
    let mut cmin = f64::INFINITY;
    let mut cmax = f64::NEG_INFINITY;
    for k in start..end {
        let Some(&idx) = perm.get(k) else { continue };
        let Some(&e) = edges.get(idx) else { continue };
        let lo = e.a[0].min(e.b[0]);
        let hi = e.a[0].max(e.b[0]);
        min_z = min_z.min(lo);
        max_z = max_z.max(hi);
        max_r = max_r.max(e.a[1].max(e.b[1]));
        let cz = (lo + hi) * 0.5;
        cmin = cmin.min(cz);
        cmax = cmax.max(cz);
    }
    (min_z, max_z, max_r, cmin, cmax)
}

fn partition_z(
    perm: &mut [usize],
    edges: &[Segment],
    start: usize,
    end: usize,
    mid_c: f64,
) -> usize {
    let mut left = start;
    let mut right = end;
    while left < right {
        let Some(&idx) = perm.get(left) else { break };
        let Some(&e) = edges.get(idx) else { break };
        if (e.a[0] + e.b[0]) * 0.5 < mid_c {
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

impl ZBvh {
    fn build(edges: &[Segment]) -> Self {
        let n = edges.len();
        let mut perm: Vec<usize> = (0..n).collect();
        if n == 0 {
            return Self {
                nodes: Vec::new(),
                perm,
            };
        }
        let empty = ZNode {
            min_z: 0.0,
            max_z: 0.0,
            max_r: 0.0,
            left: 0,
            right: 0,
            count: 0,
        };
        let mut nodes = Vec::with_capacity(n * 2);
        nodes.push(empty);
        let mut stack = Vec::with_capacity(64);
        stack.push((0_usize, 0_usize, n));
        while let Some((ni, start, end)) = stack.pop() {
            let (min_z, max_z, max_r, cmin, cmax) = z_node_bounds(&perm, edges, start, end);
            let count = end - start;
            if count <= LEAF_SIZE {
                if let Some(slot) = nodes.get_mut(ni) {
                    *slot = ZNode {
                        min_z,
                        max_z,
                        max_r,
                        left: start,
                        right: 0,
                        count,
                    };
                }
                continue;
            }
            let mid = partition_z(&mut perm, edges, start, end, (cmin + cmax) * 0.5);
            let left_i = nodes.len();
            nodes.push(empty);
            let right_i = nodes.len();
            nodes.push(empty);
            if let Some(slot) = nodes.get_mut(ni) {
                *slot = ZNode {
                    min_z,
                    max_z,
                    max_r,
                    left: left_i,
                    right: right_i,
                    count: 0,
                };
            }
            stack.push((right_i, mid, end));
            stack.push((left_i, start, mid));
        }
        Self { nodes, perm }
    }

    fn is_outer(&self, edges: &[Segment], z: f64, r: f64, stack: &mut Vec<usize>) -> bool {
        let thresh = r + EPS * 0.5;
        stack.clear();
        stack.push(0);
        while let Some(ni) = stack.pop() {
            let Some(nd) = self.nodes.get(ni) else {
                continue;
            };
            if nd.max_r <= thresh || nd.max_z < z - EPS || nd.min_z > z + EPS {
                continue;
            }
            if nd.count == 0 {
                push_children_by_radius(&self.nodes, nd, thresh, stack);
                continue;
            }
            for k in nd.left..(nd.left + nd.count) {
                let Some(&idx) = self.perm.get(k) else {
                    continue;
                };
                let Some(&ee) = edges.get(idx) else { continue };
                let (lo, hi) = (ee.a[0].min(ee.b[0]), ee.a[0].max(ee.b[0]));
                if z >= lo - EPS && z <= hi + EPS && r < edge_radius_at(ee, z) - EPS {
                    return false;
                }
            }
        }
        true
    }

    fn has_higher_beyond(
        &self,
        edges: &[Segment],
        z: f64,
        r: f64,
        side: Side,
        stack: &mut Vec<usize>,
    ) -> bool {
        let thresh = r + EPS;
        stack.clear();
        stack.push(0);
        while let Some(ni) = stack.pop() {
            let Some(nd) = self.nodes.get(ni) else {
                continue;
            };
            let span_ok = match side {
                Side::Above => nd.max_z > z + EPS,
                Side::Below => nd.min_z < z - EPS,
            };
            if nd.max_r <= thresh || !span_ok {
                continue;
            }
            if nd.count == 0 {
                push_children_by_radius(&self.nodes, nd, thresh, stack);
                continue;
            }
            for k in nd.left..(nd.left + nd.count) {
                let Some(&idx) = self.perm.get(k) else {
                    continue;
                };
                let Some(&ee) = edges.get(idx) else { continue };
                let (lo, hi) = (ee.a[0].min(ee.b[0]), ee.a[0].max(ee.b[0]));
                let overlaps = match side {
                    Side::Above => hi > z + EPS,
                    Side::Below => lo < z - EPS,
                };
                if !overlaps {
                    continue;
                }
                let clipped = if z >= lo - EPS && z <= hi + EPS {
                    edge_radius_at(ee, z)
                } else {
                    ee.a[1]
                };
                let endpoint = match side {
                    Side::Above => {
                        if ee.a[0] > ee.b[0] {
                            ee.a[1]
                        } else {
                            ee.b[1]
                        }
                    }
                    Side::Below => {
                        if ee.a[0] < ee.b[0] {
                            ee.a[1]
                        } else {
                            ee.b[1]
                        }
                    }
                };
                if clipped.max(endpoint) > thresh {
                    return true;
                }
            }
        }
        false
    }
}

pub(super) fn hidden_faces_edges(edges: &[Segment]) -> Vec<(usize, f64)> {
    let mut hidden = Vec::new();
    if edges.is_empty() {
        return hidden;
    }
    let zbvh = ZBvh::build(edges);
    let mut stack = Vec::with_capacity(64);
    for (index, &edge) in edges.iter().enumerate() {
        let mid = edge.midpoint();
        let (z, r) = (mid[0], mid[1]);
        if r <= EPS {
            continue;
        }
        if !zbvh.is_outer(edges, z, r, &mut stack) {
            continue;
        }
        if !zbvh.has_higher_beyond(edges, z, r, Side::Above, &mut stack) {
            continue;
        }
        if !zbvh.has_higher_beyond(edges, z, r, Side::Below, &mut stack) {
            continue;
        }
        hidden.push((index, TAU * r * edge.length()));
    }
    hidden
}
