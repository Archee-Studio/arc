use crate::flat::{Box2, P2};

pub(super) const DEPTH_EPS: f64 = 0.5;
pub(super) const EPS: f64 = 1e-6;
pub(super) const PARALLEL_AXIS: f64 = 0.99;
const EDGE_LEAF: usize = 16;
const MASK_LEAF: usize = 8;
const BVH_MIN_EDGES: usize = 24;
const MAX_TREE_DEPTH: u32 = 24;
const NONE_NODE: u32 = u32::MAX;

#[derive(Clone, Copy)]
pub(super) struct Edge {
    pub(super) a: P2,
    pub(super) b: P2,
    pub(super) box2: Box2,
}

#[derive(Clone, Copy)]
struct EdgeNode {
    box2: Box2,
    left: u32,
    start: u32,
    count: u32,
}

pub(super) struct Mask {
    pub(super) depth: f64,
    pub(super) axis: Option<P2>,
    pub(super) box2: Box2,
    edge_start: u32,
    edge_count: u32,
    edge_root: u32,
}

#[derive(Clone, Copy)]
struct MaskNode {
    box2: Box2,
    max_depth: f64,
    left: u32,
    start: u32,
    count: u32,
}

pub(super) struct StopsBuf {
    inline: [f64; 16],
    len: usize,
    heap: Vec<f64>,
}

impl StopsBuf {
    pub(super) fn new() -> Self {
        let mut inline = [0.0; 16];
        if let Some(slot) = inline.get_mut(1) {
            *slot = 1.0;
        }
        Self {
            inline,
            len: 2,
            heap: Vec::new(),
        }
    }

    pub(super) fn push(&mut self, value: f64) {
        if self.heap.is_empty() {
            if let Some(slot) = self.inline.get_mut(self.len) {
                *slot = value;
                self.len += 1;
                return;
            }
            self.heap.extend_from_slice(&self.inline);
        }
        self.heap.push(value);
    }

    pub(super) fn len(&self) -> usize {
        if self.heap.is_empty() {
            self.len
        } else {
            self.heap.len()
        }
    }

    pub(super) fn as_mut_slice(&mut self) -> &mut [f64] {
        if self.heap.is_empty() {
            self.inline.get_mut(..self.len).unwrap_or(&mut [])
        } else {
            self.heap.as_mut_slice()
        }
    }
}

pub(super) struct ActiveBuf {
    inline: [usize; 16],
    len: usize,
    heap: Vec<usize>,
}

impl ActiveBuf {
    pub(super) const fn new() -> Self {
        Self {
            inline: [0; 16],
            len: 0,
            heap: Vec::new(),
        }
    }

    pub(super) fn push(&mut self, value: usize) {
        if self.heap.is_empty() {
            if let Some(slot) = self.inline.get_mut(self.len) {
                *slot = value;
                self.len += 1;
                return;
            }
            self.heap.extend_from_slice(&self.inline);
        }
        self.heap.push(value);
    }

    pub(super) fn as_slice(&self) -> &[usize] {
        if self.heap.is_empty() {
            self.inline.get(..self.len).unwrap_or(&[])
        } else {
            self.heap.as_slice()
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.as_slice().is_empty()
    }
}

pub(super) struct MaskSet {
    pub(super) masks: Vec<Mask>,
    mask_nodes: Vec<MaskNode>,
    mask_root: u32,
    edges: Vec<Edge>,
    edge_nodes: Vec<EdgeNode>,
}

impl MaskSet {
    pub(super) const fn empty() -> Self {
        Self {
            masks: Vec::new(),
            mask_nodes: Vec::new(),
            mask_root: NONE_NODE,
            edges: Vec::new(),
            edge_nodes: Vec::new(),
        }
    }

    pub(super) fn push_mask(
        &mut self,
        depth: f64,
        axis: Option<P2>,
        box2: Box2,
        polys: &[Vec<P2>],
    ) {
        let start = self.edges.len();
        for poly in polys {
            for (a, b) in poly
                .iter()
                .copied()
                .zip(poly.iter().copied().cycle().skip(1))
            {
                self.edges.push(Edge {
                    a,
                    b,
                    box2: Box2 {
                        low: P2::new(a.x.min(b.x), a.y.min(b.y)),
                        high: P2::new(a.x.max(b.x), a.y.max(b.y)),
                    },
                });
            }
        }
        let count = self.edges.len() - start;
        let root = if count < BVH_MIN_EDGES {
            NONE_NODE
        } else if let Some(slice) = self.edges.get_mut(start..) {
            build_edge_bvh(slice, &mut self.edge_nodes, start, MAX_TREE_DEPTH)
        } else {
            NONE_NODE
        };
        let (Ok(edge_start), Ok(edge_count)) = (u32::try_from(start), u32::try_from(count)) else {
            return;
        };
        self.masks.push(Mask {
            depth,
            axis,
            box2,
            edge_start,
            edge_count,
            edge_root: root,
        });
    }

    pub(super) fn finalize(&mut self) {
        if self.masks.len() > MASK_LEAF {
            self.mask_nodes.reserve(self.masks.len() / 2);
            self.mask_root =
                build_mask_bvh(&mut self.masks, &mut self.mask_nodes, 0, MAX_TREE_DEPTH);
        }
    }

    pub(super) fn query_masks(
        &self,
        query: Box2,
        depth: f64,
        dir: Option<P2>,
        out: &mut ActiveBuf,
    ) {
        let d_lim = depth + DEPTH_EPS;
        if self.mask_root == NONE_NODE {
            for (mi, m) in self.masks.iter().enumerate() {
                if mask_accept(m, d_lim, query, dir) {
                    out.push(mi);
                }
            }
            return;
        }
        let mut stack = [0_u32; 32];
        let mut sp = 1_usize;
        if let Some(top) = stack.get_mut(0) {
            *top = self.mask_root;
        }
        while sp > 0 {
            sp -= 1;
            let Some(node) = stack
                .get(sp)
                .and_then(|&ni| self.mask_nodes.get(usize::try_from(ni).unwrap_or(0)))
            else {
                continue;
            };
            if node.max_depth <= d_lim || !node.box2.meets(query) {
                continue;
            }
            if node.count > 0 {
                self.push_leaf_masks(node.start, node.count, d_lim, query, dir, out);
            } else {
                push_pair(&mut stack, &mut sp, node.left, node.start);
            }
        }
    }

    fn push_leaf_masks(
        &self,
        start_u32: u32,
        count_u32: u32,
        d_lim: f64,
        query: Box2,
        dir: Option<P2>,
        out: &mut ActiveBuf,
    ) {
        let start = usize::try_from(start_u32).unwrap_or(0);
        let end = start.saturating_add(usize::try_from(count_u32).unwrap_or(0));
        for mi in start..end {
            if self
                .masks
                .get(mi)
                .is_some_and(|m| mask_accept(m, d_lim, query, dir))
            {
                out.push(mi);
            }
        }
    }

    pub(super) fn any_contains(&self, active: &[usize], p: P2) -> bool {
        active
            .iter()
            .any(|&mi| self.masks.get(mi).is_some_and(|m| self.in_mask(m, p)))
    }

    fn leaf_edges(&self, start_u32: u32, count_u32: u32) -> &[Edge] {
        let start = usize::try_from(start_u32).unwrap_or(0);
        let end = start.saturating_add(usize::try_from(count_u32).unwrap_or(0));
        self.edges.get(start..end).unwrap_or(&[])
    }

    fn in_mask(&self, mask: &Mask, p: P2) -> bool {
        if !box_holds(mask.box2, p) {
            return false;
        }
        if mask.edge_root == NONE_NODE {
            return self
                .leaf_edges(mask.edge_start, mask.edge_count)
                .iter()
                .filter(|e| edge_crosses(e, p))
                .count()
                % 2
                == 1;
        }
        let mut inside = false;
        let mut stack = [0_u32; 32];
        let mut sp = 1_usize;
        if let Some(top) = stack.get_mut(0) {
            *top = mask.edge_root;
        }
        while sp > 0 {
            sp -= 1;
            let Some(node) = stack
                .get(sp)
                .and_then(|&ni| self.edge_nodes.get(usize::try_from(ni).unwrap_or(0)))
            else {
                continue;
            };
            if node.box2.high.y <= p.y || node.box2.low.y > p.y || node.box2.high.x <= p.x {
                continue;
            }
            if node.count > 0 {
                let hits = self
                    .leaf_edges(node.start, node.count)
                    .iter()
                    .filter(|e| edge_crosses(e, p))
                    .count();
                if hits % 2 == 1 {
                    inside = !inside;
                }
            } else {
                push_pair(&mut stack, &mut sp, node.left, node.start);
            }
        }
        inside
    }

    pub(super) fn visit_edges(&self, mask: &Mask, q: Box2, mut visit: impl FnMut(&Edge)) {
        self.visit_edges_if(mask, q, |_| true, &mut visit);
    }

    pub(super) fn visit_line_edges(
        &self,
        mask: &Mask,
        a: P2,
        b: P2,
        q: Box2,
        mut visit: impl FnMut(&Edge),
    ) {
        let nx = -(b.y - a.y);
        let ny = b.x - a.x;
        self.visit_edges_if(
            mask,
            q,
            |box2| !line_misses_box(a, nx, ny, box2),
            &mut visit,
        );
    }

    fn visit_leaf_edges(
        &self,
        start_u32: u32,
        count_u32: u32,
        q: Box2,
        visit: &mut impl FnMut(&Edge),
    ) {
        for e in self.leaf_edges(start_u32, count_u32) {
            if box_overlaps(e.box2, q) {
                visit(e);
            }
        }
    }

    fn visit_edges_if(
        &self,
        mask: &Mask,
        q: Box2,
        keep_node: impl Fn(Box2) -> bool,
        visit: &mut impl FnMut(&Edge),
    ) {
        if mask.edge_root == NONE_NODE {
            self.visit_leaf_edges(mask.edge_start, mask.edge_count, q, visit);
            return;
        }
        let mut stack = [0_u32; 32];
        let mut sp = 1_usize;
        if let Some(top) = stack.get_mut(0) {
            *top = mask.edge_root;
        }
        while sp > 0 {
            sp -= 1;
            let Some(node) = stack
                .get(sp)
                .and_then(|&ni| self.edge_nodes.get(usize::try_from(ni).unwrap_or(0)))
            else {
                continue;
            };
            if !box_overlaps(node.box2, q) || !keep_node(node.box2) {
                continue;
            }
            if node.count > 0 {
                self.visit_leaf_edges(node.start, node.count, q, visit);
            } else {
                push_pair(&mut stack, &mut sp, node.left, node.start);
            }
        }
    }
}

fn push_pair(stack: &mut [u32; 32], sp: &mut usize, left: u32, right: u32) {
    if *sp + 2 <= stack.len() {
        if let Some(s) = stack.get_mut(*sp) {
            *s = left;
        }
        if let Some(s) = stack.get_mut(*sp + 1) {
            *s = right;
        }
        *sp += 2;
    }
}

fn box_holds(b: Box2, p: P2) -> bool {
    p.x >= b.low.x && p.x <= b.high.x && p.y >= b.low.y && p.y <= b.high.y
}

fn box_overlaps(a: Box2, b: Box2) -> bool {
    a.high.x >= b.low.x && a.low.x <= b.high.x && a.high.y >= b.low.y && a.low.y <= b.high.y
}

fn mask_accept(m: &Mask, d_lim: f64, query: Box2, dir: Option<P2>) -> bool {
    m.depth > d_lim
        && m.box2.meets(query)
        && match (m.axis, dir) {
            (Some(ax), Some(d)) => ax.dot(d).abs() < PARALLEL_AXIS,
            _ => true,
        }
}

fn edge_crosses(e: &Edge, p: P2) -> bool {
    e.box2.high.x > p.x
        && (e.a.y > p.y) != (e.b.y > p.y)
        && p.x < (e.b.x - e.a.x).mul_add((p.y - e.a.y) / (e.b.y - e.a.y), e.a.x)
}

fn line_misses_box(a: P2, nx: f64, ny: f64, b: Box2) -> bool {
    let (w, h) = (b.high.x - b.low.x, b.high.y - b.low.y);
    let (lo_x, hi_x) = (EPS.mul_add(-w, b.low.x), EPS.mul_add(w, b.high.x));
    let (lo_y, hi_y) = (EPS.mul_add(-h, b.low.y), EPS.mul_add(h, b.high.y));
    let (px, qx) = if nx >= 0.0 {
        (hi_x, lo_x)
    } else {
        (lo_x, hi_x)
    };
    let (py, qy) = if ny >= 0.0 {
        (hi_y, lo_y)
    } else {
        (lo_y, hi_y)
    };
    let scale = (nx.abs() + ny.abs()) * (1.0 + a.x.abs() + a.y.abs() + px.abs() + py.abs());
    let slack = 1e-9 * scale;
    let max_d = (px - a.x).mul_add(nx, (py - a.y) * ny);
    let min_d = (qx - a.x).mul_add(nx, (qy - a.y) * ny);
    max_d < -slack || min_d > slack
}

fn partition_boxes<T>(items: &mut [T], box2: Box2, box_of: impl Fn(&T) -> Box2) -> usize {
    let wide = (box2.high.x - box2.low.x) >= (box2.high.y - box2.low.y);
    let mid_val = if wide {
        box2.low.x + box2.high.x
    } else {
        box2.low.y + box2.high.y
    };
    let (mut i, mut j) = (0_usize, items.len());
    while i < j {
        let c = items.get(i).map_or(0.0, |item| {
            let b = box_of(item);
            if wide {
                b.low.x + b.high.x
            } else {
                b.low.y + b.high.y
            }
        });
        if c < mid_val {
            i += 1;
        } else {
            j -= 1;
            items.swap(i, j);
        }
    }
    if i == 0 || i == items.len() {
        items.len() / 2
    } else {
        i
    }
}

fn build_edge_bvh(edges: &mut [Edge], nodes: &mut Vec<EdgeNode>, base: usize, left_d: u32) -> u32 {
    let count = edges.len();
    if count == 0 {
        return NONE_NODE;
    }
    let Some(box2) = Box2::around(edges.iter().flat_map(|e| [e.box2.low, e.box2.high])) else {
        return NONE_NODE;
    };
    let (Ok(node_idx), Ok(start_u32), Ok(count_u32)) = (
        u32::try_from(nodes.len()),
        u32::try_from(base),
        u32::try_from(count),
    ) else {
        return NONE_NODE;
    };
    nodes.push(EdgeNode {
        box2,
        left: 0,
        start: start_u32,
        count: count_u32,
    });
    if count <= EDGE_LEAF || left_d == 0 {
        return node_idx;
    }
    let split = partition_boxes(edges, box2, |e| e.box2);
    let (ls, rs) = edges.split_at_mut(split);
    let left = build_edge_bvh(ls, nodes, base, left_d - 1);
    let right = build_edge_bvh(rs, nodes, base + split, left_d - 1);
    if let Some(node) = nodes.get_mut(usize::try_from(node_idx).unwrap_or(0)) {
        node.left = left;
        node.start = right;
        node.count = 0;
    }
    node_idx
}

fn build_mask_bvh(masks: &mut [Mask], nodes: &mut Vec<MaskNode>, base: usize, left_d: u32) -> u32 {
    let count = masks.len();
    if count == 0 {
        return NONE_NODE;
    }
    let Some(box2) = Box2::around(masks.iter().flat_map(|m| [m.box2.low, m.box2.high])) else {
        return NONE_NODE;
    };
    let max_depth = masks
        .iter()
        .map(|m| m.depth)
        .fold(f64::NEG_INFINITY, f64::max);
    let (Ok(node_idx), Ok(start_u32), Ok(count_u32)) = (
        u32::try_from(nodes.len()),
        u32::try_from(base),
        u32::try_from(count),
    ) else {
        return NONE_NODE;
    };
    nodes.push(MaskNode {
        box2,
        max_depth,
        left: 0,
        start: start_u32,
        count: count_u32,
    });
    if count <= MASK_LEAF || left_d == 0 {
        return node_idx;
    }
    let split = partition_boxes(masks, box2, |m| m.box2);
    let (ls, rs) = masks.split_at_mut(split);
    let left = build_mask_bvh(ls, nodes, base, left_d - 1);
    let right = build_mask_bvh(rs, nodes, base + split, left_d - 1);
    if let Some(node) = nodes.get_mut(usize::try_from(node_idx).unwrap_or(0)) {
        node.left = left;
        node.start = right;
        node.count = 0;
    }
    node_idx
}
