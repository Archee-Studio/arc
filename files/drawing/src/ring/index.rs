use arc_cad::{P2, Path2};

use super::{Area, NEAR, along, far};

pub(super) const EMPTY: usize = usize::MAX;
const LEAF: usize = 16;

fn hash_pair(a: u64, b: u64) -> usize {
    let mut h = a.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ b.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    h ^= h >> 30;
    h = h.wrapping_mul(0x94d0_49bb_1331_11eb);
    h ^= h >> 31;
    usize::try_from(h).unwrap_or_else(|_| usize::try_from(h & u64::from(u32::MAX)).unwrap_or(0))
}

pub(super) fn cell_coord(value: f64, size: f64) -> Option<i64> {
    if !value.is_finite() || !size.is_finite() || size <= 0.0 {
        return None;
    }
    let scaled = (value / size).floor();
    if !scaled.is_finite() || scaled.abs() > 1e12 {
        return None;
    }
    let bits = scaled.to_bits();
    let neg = (bits >> 63) != 0;
    let exp_bits = (bits >> 52) & 0x7ff;
    if exp_bits < 1023 {
        return Some(0);
    }
    let exp = u32::try_from(exp_bits).ok()?;
    let shift = 1075_u32.checked_sub(exp)?;
    let mant = (bits & ((1_u64 << 52) - 1)) | (1_u64 << 52);
    let mag = i64::try_from(mant >> shift).ok()?;
    Some(if neg { -mag } else { mag })
}

pub(super) struct HashList {
    keys: Vec<(u64, u64)>,
    heads: Vec<usize>,
    pub(super) next: Vec<usize>,
    used: usize,
}

impl HashList {
    pub(super) fn with_capacity(cap: usize) -> Self {
        let size = cap.next_power_of_two().max(16);
        Self {
            keys: vec![(0, 0); size],
            heads: vec![EMPTY; size],
            next: Vec::new(),
            used: 0,
        }
    }

    fn grow(&mut self) {
        let size = self.heads.len().saturating_mul(2).max(16);
        let mask = size - 1;
        let old_keys = std::mem::replace(&mut self.keys, vec![(0, 0); size]);
        let old_heads = std::mem::replace(&mut self.heads, vec![EMPTY; size]);
        for (key, head) in old_keys.into_iter().zip(old_heads) {
            if head == EMPTY {
                continue;
            }
            let mut slot = hash_pair(key.0, key.1) & mask;
            while self.heads.get(slot).copied().unwrap_or(EMPTY) != EMPTY {
                slot = (slot + 1) & mask;
            }
            if let (Some(k), Some(h)) = (self.keys.get_mut(slot), self.heads.get_mut(slot)) {
                *k = key;
                *h = head;
            }
        }
    }

    pub(super) fn head(&self, key: (u64, u64)) -> usize {
        let mask = self.heads.len() - 1;
        let mut slot = hash_pair(key.0, key.1) & mask;
        loop {
            let head = self.heads.get(slot).copied().unwrap_or(EMPTY);
            if head == EMPTY {
                return EMPTY;
            }
            if self.keys.get(slot).copied() == Some(key) {
                return head;
            }
            slot = (slot + 1) & mask;
        }
    }

    pub(super) fn push(&mut self, key: (u64, u64), item: usize) {
        if self.used.saturating_mul(2) >= self.heads.len() {
            self.grow();
        }
        let mask = self.heads.len() - 1;
        let mut slot = hash_pair(key.0, key.1) & mask;
        loop {
            let head = self.heads.get(slot).copied().unwrap_or(EMPTY);
            if head == EMPTY {
                if self.next.len() <= item {
                    self.next.resize(item + 1, EMPTY);
                }
                if let (Some(k), Some(h)) = (self.keys.get_mut(slot), self.heads.get_mut(slot)) {
                    *k = key;
                    *h = item;
                    self.used += 1;
                }
                return;
            }
            if self.keys.get(slot).copied() == Some(key) {
                if self.next.len() <= item {
                    self.next.resize(item + 1, EMPTY);
                }
                if let (Some(n), Some(h)) = (self.next.get_mut(item), self.heads.get_mut(slot)) {
                    *n = head;
                    *h = item;
                }
                return;
            }
            slot = (slot + 1) & mask;
        }
    }
}

struct BvhNode {
    box_area: Area,
    left: usize,
    right: usize,
    count: usize,
    min_id: usize,
}

pub(super) struct PointBvh {
    pts: Vec<(P2, usize)>,
    nodes: Vec<BvhNode>,
}

impl PointBvh {
    pub(super) fn new(points: &[P2]) -> Self {
        let pts: Vec<(P2, usize)> = points
            .iter()
            .copied()
            .enumerate()
            .map(|(i, p)| (p, i))
            .collect();
        let mut bvh = Self {
            pts,
            nodes: Vec::with_capacity(points.len().saturating_mul(2) / LEAF + 4),
        };
        if bvh.pts.is_empty() {
            return bvh;
        }
        let len = bvh.pts.len();
        bvh.nodes.push(BvhNode {
            box_area: Area {
                low: P2::default(),
                high: P2::default(),
            },
            left: 0,
            right: len,
            count: 0,
            min_id: EMPTY,
        });
        let mut stack = vec![(0_usize, 0_usize, len)];
        while let Some((idx, start, end)) = stack.pop() {
            let Some(slice) = bvh.pts.get_mut(start..end) else {
                continue;
            };
            let Some(first) = slice.first().map(|(p, _)| *p) else {
                continue;
            };
            let mut low = first;
            let mut high = first;
            let mut min_id = EMPTY;
            for (p, orig) in slice.iter() {
                low.x = low.x.min(p.x);
                low.y = low.y.min(p.y);
                high.x = high.x.max(p.x);
                high.y = high.y.max(p.y);
                if *orig < min_id {
                    min_id = *orig;
                }
            }
            let box_area = Area { low, high };
            let count = end - start;
            if count <= LEAF {
                if let Some(node) = bvh.nodes.get_mut(idx) {
                    node.box_area = box_area;
                    node.left = start;
                    node.right = 0;
                    node.count = count;
                    node.min_id = min_id;
                }
                continue;
            }
            let mid_rel = count / 2;
            let wide = high.x - low.x >= high.y - low.y;
            slice.select_nth_unstable_by(mid_rel, |a, b| {
                if wide {
                    a.0.x.total_cmp(&b.0.x)
                } else {
                    a.0.y.total_cmp(&b.0.y)
                }
            });
            let mid = start + mid_rel;
            let left_idx = bvh.nodes.len();
            bvh.nodes.push(BvhNode {
                box_area,
                left: 0,
                right: 0,
                count: 0,
                min_id: EMPTY,
            });
            let right_idx = bvh.nodes.len();
            bvh.nodes.push(BvhNode {
                box_area,
                left: 0,
                right: 0,
                count: 0,
                min_id: EMPTY,
            });
            if let Some(node) = bvh.nodes.get_mut(idx) {
                node.box_area = box_area;
                node.left = left_idx;
                node.right = right_idx;
                node.count = 0;
                node.min_id = min_id;
            }
            stack.push((right_idx, mid, end));
            stack.push((left_idx, start, mid));
        }
        bvh
    }

    pub(super) fn first_on_arc(
        &self,
        path: &Path2,
        center: P2,
        radius: f64,
        stack: &mut Vec<usize>,
    ) -> Option<P2> {
        if self.nodes.is_empty() {
            return None;
        }
        stack.clear();
        stack.push(0);
        let mut best_id = EMPTY;
        let mut best_pt = P2::default();
        while let Some(idx) = stack.pop() {
            let Some(node) = self.nodes.get(idx) else {
                continue;
            };
            if node.min_id >= best_id {
                continue;
            }
            let cx = center.x.clamp(node.box_area.low.x, node.box_area.high.x);
            let cy = center.y.clamp(node.box_area.low.y, node.box_area.high.y);
            let dx_min = center.x - cx;
            let dy_min = center.y - cy;
            if dx_min.mul_add(dx_min, dy_min * dy_min).sqrt() > radius + NEAR {
                continue;
            }
            let fx = (center.x - node.box_area.low.x)
                .abs()
                .max((center.x - node.box_area.high.x).abs());
            let fy = (center.y - node.box_area.low.y)
                .abs()
                .max((center.y - node.box_area.high.y).abs());
            if fx.mul_add(fx, fy * fy).sqrt() < radius - NEAR {
                continue;
            }
            if node.count > 0 {
                if let Some(slice) = self.pts.get(node.left..node.left + node.count) {
                    for (p, orig) in slice {
                        if *orig < best_id && far(path, *p) < NEAR {
                            best_id = *orig;
                            best_pt = *p;
                        }
                    }
                }
            } else {
                let left_min = self.nodes.get(node.left).map_or(EMPTY, |n| n.min_id);
                let right_min = self.nodes.get(node.right).map_or(EMPTY, |n| n.min_id);
                if left_min <= right_min {
                    stack.push(node.right);
                    stack.push(node.left);
                } else {
                    stack.push(node.left);
                    stack.push(node.right);
                }
            }
        }
        (best_id != EMPTY).then_some(best_pt)
    }

    pub(super) fn cuts_for(
        &self,
        path: &Path2,
        box_area: Area,
        room: f64,
        stack: &mut Vec<usize>,
        cuts: &mut Vec<f64>,
    ) {
        cuts.clear();
        if self.nodes.is_empty() {
            return;
        }
        stack.clear();
        stack.push(0);
        while let Some(idx) = stack.pop() {
            let Some(node) = self.nodes.get(idx) else {
                continue;
            };
            if !node.box_area.meets(box_area, NEAR) {
                continue;
            }
            if node.count > 0 {
                if let Some(slice) = self.pts.get(node.left..node.left + node.count) {
                    for (p, _) in slice {
                        if p.x >= box_area.low.x - NEAR
                            && p.x <= box_area.high.x + NEAR
                            && p.y >= box_area.low.y - NEAR
                            && p.y <= box_area.high.y + NEAR
                            && let Some(t) = along(path, *p)
                            && t > room
                            && t < 1.0 - room
                        {
                            cuts.push(t);
                        }
                    }
                }
            } else {
                stack.push(node.right);
                stack.push(node.left);
            }
        }
    }
}
