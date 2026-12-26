use super::super::Leaf;
use crate::vector::{Box3, V3};

const BVH_LEAF: usize = 8;
const MAX_STACK: usize = 48;

#[derive(Clone, Copy, Debug)]
struct LeafNode {
    bounds: Box3,
    first: u32,
    second: u32,
    count: u32,
}

#[derive(Debug)]
pub(super) struct LeafSet<'a> {
    bounds: Vec<Box3>,
    leaves: Vec<&'a Leaf>,
    nodes: Vec<LeafNode>,
}

fn axis_key(bounds: &Box3, axis: u8) -> f64 {
    match axis {
        0 => bounds.low.x + bounds.high.x,
        1 => bounds.low.y + bounds.high.y,
        _ => bounds.low.z + bounds.high.z,
    }
}

fn union_box(bounds: &[Box3]) -> Option<Box3> {
    let mut acc = *bounds.first()?;
    for b in bounds.iter().skip(1) {
        acc.low.x = acc.low.x.min(b.low.x);
        acc.low.y = acc.low.y.min(b.low.y);
        acc.low.z = acc.low.z.min(b.low.z);
        acc.high.x = acc.high.x.max(b.high.x);
        acc.high.y = acc.high.y.max(b.high.y);
        acc.high.z = acc.high.z.max(b.high.z);
    }
    Some(acc)
}

fn partition_range(
    leaves: &mut [&Leaf],
    bounds: &mut [Box3],
    lo: usize,
    hi: usize,
    axis: u8,
) -> usize {
    let mid = (hi - lo) / 2;
    let mut keys: Vec<f64> = bounds
        .get(lo..hi)
        .unwrap_or(&[])
        .iter()
        .map(|b| axis_key(b, axis))
        .collect();
    keys.select_nth_unstable_by(mid, f64::total_cmp);
    let pivot = keys.get(mid).copied().unwrap_or(0.0);
    let mut left_end = lo;
    for i in lo..hi {
        let Some(b) = bounds.get(i) else {
            continue;
        };
        if axis_key(b, axis) < pivot {
            leaves.swap(left_end, i);
            bounds.swap(left_end, i);
            left_end += 1;
        }
    }
    if left_end == lo || left_end == hi {
        lo + mid
    } else {
        left_end
    }
}

fn build_nodes(
    leaves: &mut [&Leaf],
    bounds: &mut [Box3],
    nodes: &mut Vec<LeafNode>,
    lo: usize,
    hi: usize,
) -> u32 {
    let idx = u32::try_from(nodes.len()).unwrap_or(u32::MAX);
    let Some(box3) = bounds.get(lo..hi).and_then(union_box) else {
        return idx;
    };
    let count = hi.saturating_sub(lo);
    let lo_u32 = u32::try_from(lo).unwrap_or(0);
    let count_u32 = u32::try_from(count).unwrap_or(0);
    nodes.push(LeafNode {
        bounds: box3,
        first: lo_u32,
        second: 0,
        count: count_u32,
    });
    if count <= BVH_LEAF {
        return idx;
    }
    let ex = box3.high.x - box3.low.x;
    let ey = box3.high.y - box3.low.y;
    let ez = box3.high.z - box3.low.z;
    let axis = if ex >= ey && ex >= ez {
        0
    } else if ey >= ez {
        1
    } else {
        2
    };
    let split = partition_range(leaves, bounds, lo, hi, axis);
    let left = build_nodes(leaves, bounds, nodes, lo, split);
    let right = build_nodes(leaves, bounds, nodes, split, hi);
    if let Some(slot) = nodes.get_mut(usize::try_from(idx).unwrap_or(usize::MAX)) {
        *slot = LeafNode {
            bounds: box3,
            first: left,
            second: right,
            count: 0,
        };
    }
    idx
}

impl<'a> LeafSet<'a> {
    pub(super) fn new(mut leaves: Vec<&'a Leaf>) -> Self {
        let mut bounds: Vec<Box3> = leaves.iter().map(|leaf| leaf.bounds).collect();
        let mut nodes = Vec::new();
        let len = leaves.len();
        if len > BVH_LEAF && u32::try_from(len).is_ok() {
            nodes.reserve(len);
            build_nodes(&mut leaves, &mut bounds, &mut nodes, 0, len);
        }
        Self {
            bounds,
            leaves,
            nodes,
        }
    }

    pub(super) fn any_match(
        &self,
        area: &Box3,
        gap: f64,
        mut check: impl FnMut(&'a Leaf) -> bool,
    ) -> bool {
        if self.nodes.is_empty() {
            return self
                .bounds
                .iter()
                .zip(&self.leaves)
                .any(|(b, &leaf)| b.meets(area, gap) && check(leaf));
        }
        let mut stack = [0_u32; MAX_STACK];
        let mut sp = 1_usize;
        while sp > 0 {
            sp -= 1;
            let Some(&raw) = stack.get(sp) else {
                continue;
            };
            let Some(&node) = self.nodes.get(usize::try_from(raw).unwrap_or(usize::MAX)) else {
                continue;
            };
            if !node.bounds.meets(area, gap) {
                continue;
            }
            if node.count > 0 {
                let start = usize::try_from(node.first).unwrap_or(0);
                let end = start.saturating_add(usize::try_from(node.count).unwrap_or(0));
                if let (Some(bs), Some(ls)) =
                    (self.bounds.get(start..end), self.leaves.get(start..end))
                {
                    for (b, &leaf) in bs.iter().zip(ls) {
                        if b.meets(area, gap) && check(leaf) {
                            return true;
                        }
                    }
                }
            } else if sp + 2 <= MAX_STACK {
                if let Some(s0) = stack.get_mut(sp) {
                    *s0 = node.first;
                }
                if let Some(s1) = stack.get_mut(sp + 1) {
                    *s1 = node.second;
                }
                sp += 2;
            } else {
                return self
                    .bounds
                    .iter()
                    .zip(&self.leaves)
                    .any(|(b, &leaf)| b.meets(area, gap) && check(leaf));
            }
        }
        false
    }

    pub(super) fn collect_into(
        &self,
        area: &Box3,
        gap: f64,
        out_b: &mut Vec<Box3>,
        out_l: &mut Vec<&'a Leaf>,
    ) {
        out_b.clear();
        out_l.clear();
        if self.nodes.is_empty() {
            for (b, &leaf) in self.bounds.iter().zip(&self.leaves) {
                if b.meets(area, gap) {
                    out_b.push(*b);
                    out_l.push(leaf);
                }
            }
            return;
        }
        let mut stack = [0_u32; MAX_STACK];
        let mut sp = 1_usize;
        while sp > 0 {
            sp -= 1;
            let Some(&raw) = stack.get(sp) else {
                continue;
            };
            let Some(&node) = self.nodes.get(usize::try_from(raw).unwrap_or(usize::MAX)) else {
                continue;
            };
            if !node.bounds.meets(area, gap) {
                continue;
            }
            if node.count > 0 {
                let start = usize::try_from(node.first).unwrap_or(0);
                let end = start.saturating_add(usize::try_from(node.count).unwrap_or(0));
                if let (Some(bs), Some(ls)) =
                    (self.bounds.get(start..end), self.leaves.get(start..end))
                {
                    for (b, &leaf) in bs.iter().zip(ls) {
                        if b.meets(area, gap) {
                            out_b.push(*b);
                            out_l.push(leaf);
                        }
                    }
                }
            } else if sp + 2 <= MAX_STACK {
                if let Some(s0) = stack.get_mut(sp) {
                    *s0 = node.first;
                }
                if let Some(s1) = stack.get_mut(sp + 1) {
                    *s1 = node.second;
                }
                sp += 2;
            } else {
                out_b.clear();
                out_l.clear();
                for (b, &leaf) in self.bounds.iter().zip(&self.leaves) {
                    if b.meets(area, gap) {
                        out_b.push(*b);
                        out_l.push(leaf);
                    }
                }
                return;
            }
        }
    }
}

pub(super) struct LocalGroup<'a> {
    pub(super) sb: Vec<Box3>,
    pub(super) sl: Vec<&'a Leaf>,
    pub(super) cb: Vec<Box3>,
    pub(super) cl: Vec<&'a Leaf>,
}

impl LocalGroup<'_> {
    pub(super) fn new() -> Self {
        Self {
            sb: Vec::new(),
            sl: Vec::new(),
            cb: Vec::new(),
            cl: Vec::new(),
        }
    }
}

#[inline]
fn box_holds_any(b: &Box3, pts: [V3; 4], mask: u8) -> bool {
    let lo_x = b.low.x - 1e-9;
    let hi_x = b.high.x + 1e-9;
    let lo_y = b.low.y - 1e-9;
    let hi_y = b.high.y + 1e-9;
    let lo_z = b.low.z - 1e-9;
    let hi_z = b.high.z + 1e-9;
    for (i, p) in pts.into_iter().enumerate() {
        if (mask & (1_u8 << i)) != 0
            && p.x >= lo_x
            && p.x <= hi_x
            && p.y >= lo_y
            && p.y <= hi_y
            && p.z >= lo_z
            && p.z <= hi_z
        {
            return true;
        }
    }
    false
}

#[inline]
pub(super) fn held_local(group: &LocalGroup<'_>, p: V3) -> bool {
    let in_solid = group
        .sb
        .iter()
        .zip(&group.sl)
        .any(|(b, leaf)| b.holds(p, 1e-9) && leaf.contains(p));
    if !in_solid {
        return false;
    }
    !group
        .cb
        .iter()
        .zip(&group.cl)
        .any(|(b, leaf)| b.holds(p, 1e-9) && leaf.contains(p))
}

#[inline]
pub(super) fn held_local_batch4(group: &LocalGroup<'_>, pts: [V3; 4]) -> [bool; 4] {
    let mut hit = 0_u8;
    for (b, leaf) in group.sb.iter().zip(&group.sl) {
        if !box_holds_any(b, pts, !hit & 0b1111) {
            continue;
        }
        let m = leaf.contains_batch4(pts);
        hit |=
            u8::from(m[0]) | (u8::from(m[1]) << 1) | (u8::from(m[2]) << 2) | (u8::from(m[3]) << 3);
        if hit == 0b1111 {
            break;
        }
    }
    if hit == 0 {
        return [false; 4];
    }
    for (b, leaf) in group.cb.iter().zip(&group.cl) {
        if !box_holds_any(b, pts, hit) {
            continue;
        }
        let m = leaf.contains_batch4(pts);
        let clear =
            u8::from(m[0]) | (u8::from(m[1]) << 1) | (u8::from(m[2]) << 2) | (u8::from(m[3]) << 3);
        hit &= !clear;
        if hit == 0 {
            break;
        }
    }
    [
        (hit & 1) != 0,
        (hit & 2) != 0,
        (hit & 4) != 0,
        (hit & 8) != 0,
    ]
}
