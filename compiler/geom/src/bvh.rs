use crate::boxes::BBox;

const LEAF_CAP: usize = 4;
const SAH_BINS: usize = 8;

#[derive(Debug, Clone, Copy)]
struct Node {
    bounds: BBox,
    first: u32,
    count: u32,
}

#[derive(Debug, Clone)]
pub(crate) struct Bvh {
    nodes: Vec<Node>,
    order: Vec<u32>,
}

#[derive(Clone, Copy)]
struct Bin {
    bounds: Option<BBox>,
    count: usize,
}

impl Bin {
    const EMPTY: Self = Self {
        bounds: None,
        count: 0,
    };

    fn add(&mut self, bb: BBox) {
        self.bounds = Some(match self.bounds {
            Some(cur) => cur.union(bb),
            None => bb,
        });
        self.count += 1;
    }
}

#[derive(Clone, Copy)]
enum Axis {
    X,
    Y,
}

#[inline]
fn half_perimeter(b: BBox) -> f64 {
    (b.max.x - b.min.x) + (b.max.y - b.min.y)
}

#[inline]
fn centroid_axis(b: BBox, axis: Axis) -> f64 {
    match axis {
        Axis::X => 0.5 * (b.min.x + b.max.x),
        Axis::Y => 0.5 * (b.min.y + b.max.y),
    }
}

impl Bvh {
    pub(crate) fn build(boxes: &[BBox]) -> Self {
        let n = boxes.len();
        if n == 0 {
            return Self {
                nodes: Vec::new(),
                order: Vec::new(),
            };
        }
        let mut order: Vec<u32> = (0..n).filter_map(|i| u32::try_from(i).ok()).collect();
        let count = order.len();
        let mut nodes = Vec::with_capacity(count.saturating_mul(2) / LEAF_CAP + 2);
        build_node(boxes, &mut order, 0, count, 0, &mut nodes);
        Self { nodes, order }
    }

    pub(crate) fn query(&self, query: BBox, mut visit: impl FnMut(usize) -> bool) -> bool {
        if self.nodes.is_empty() {
            return false;
        }
        let mut stack = [0_usize; 64];
        let mut sp = 1_usize;
        while sp > 0 {
            sp -= 1;
            let Some(&node_idx) = stack.get(sp) else {
                break;
            };
            let Some(node) = self.nodes.get(node_idx) else {
                continue;
            };
            if !node.bounds.intersects(query) {
                continue;
            }
            if node.count > 0 {
                let start = usize::try_from(node.first).unwrap_or(0);
                let end = start.saturating_add(usize::try_from(node.count).unwrap_or(0));
                for &item_idx in self.order.get(start..end).unwrap_or(&[]) {
                    if visit(usize::try_from(item_idx).unwrap_or(0)) {
                        return true;
                    }
                }
            } else {
                let right = usize::try_from(node.first).unwrap_or(0);
                if let Some(slot) = stack.get_mut(sp) {
                    *slot = right;
                    sp += 1;
                }
                if let Some(slot) = stack.get_mut(sp) {
                    *slot = node_idx + 1;
                    sp += 1;
                }
            }
        }
        false
    }
}

fn best_axis_sah(boxes: &[BBox], sub: &[u32], axis: Axis) -> Option<(f64, f64)> {
    let mut cmin = f64::INFINITY;
    let mut cmax = f64::NEG_INFINITY;
    for &idx in sub {
        if let Some(&bb) = boxes.get(usize::try_from(idx).unwrap_or(usize::MAX)) {
            let c = centroid_axis(bb, axis);
            cmin = cmin.min(c);
            cmax = cmax.max(c);
        }
    }
    let extent = cmax - cmin;
    if !extent.is_finite() || extent <= 1.0e-12 {
        return None;
    }
    let scale = f64::from(u32::try_from(SAH_BINS).unwrap_or(8)) / extent;
    let mut bins = [Bin::EMPTY; SAH_BINS];
    for &idx in sub {
        if let Some(&bb) = boxes.get(usize::try_from(idx).unwrap_or(usize::MAX)) {
            let c = centroid_axis(bb, axis);
            #[expect(
                clippy::as_conversions,
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "normalized centroid bin index clamped to [0, SAH_BINS - 1]"
            )]
            let b = (((c - cmin) * scale)
                .floor()
                .clamp(0.0, (SAH_BINS - 1) as f64)) as usize;
            if let Some(bin) = bins.get_mut(b) {
                bin.add(bb);
            }
        }
    }
    let mut left_area = [0.0_f64; SAH_BINS - 1];
    let mut left_count = [0_usize; SAH_BINS - 1];
    let mut cur_box: Option<BBox> = None;
    let mut cur_n = 0_usize;
    for i in 0..(SAH_BINS - 1) {
        if let Some(bin) = bins.get(i) {
            if let Some(bb) = bin.bounds {
                cur_box = Some(match cur_box {
                    Some(c) => c.union(bb),
                    None => bb,
                });
            }
            cur_n += bin.count;
        }
        if let Some(slot) = left_area.get_mut(i) {
            *slot = cur_box.map_or(0.0, half_perimeter);
        }
        if let Some(slot) = left_count.get_mut(i) {
            *slot = cur_n;
        }
    }
    let mut best_cost = f64::INFINITY;
    let mut best_split = 0.0_f64;
    let mut right_box: Option<BBox> = None;
    let mut right_n = 0_usize;
    for i in (0..(SAH_BINS - 1)).rev() {
        if let Some(bin) = bins.get(i + 1) {
            if let Some(bb) = bin.bounds {
                right_box = Some(match right_box {
                    Some(c) => c.union(bb),
                    None => bb,
                });
            }
            right_n += bin.count;
        }
        let ln = left_count.get(i).copied().unwrap_or(0);
        if ln == 0 || right_n == 0 {
            continue;
        }
        let la = left_area.get(i).copied().unwrap_or(0.0);
        let ra = right_box.map_or(0.0, half_perimeter);
        let cost = la * f64::from(u32::try_from(ln).unwrap_or(u32::MAX))
            + ra * f64::from(u32::try_from(right_n).unwrap_or(u32::MAX));
        if cost < best_cost {
            best_cost = cost;
            let bin_pos = f64::from(u32::try_from(i + 1).unwrap_or(1));
            best_split = cmin + bin_pos / scale;
        }
    }
    best_cost.is_finite().then_some((best_cost, best_split))
}

fn build_node(
    boxes: &[BBox],
    order: &mut [u32],
    start: usize,
    end: usize,
    depth: usize,
    nodes: &mut Vec<Node>,
) -> usize {
    let slice = order.get(start..end).unwrap_or(&[]);
    let Some(bounds) = slice
        .iter()
        .filter_map(|&i| boxes.get(usize::try_from(i).unwrap_or(usize::MAX)).copied())
        .reduce(BBox::union)
    else {
        return 0;
    };
    let count = end.saturating_sub(start);
    let node_idx = nodes.len();
    if count <= LEAF_CAP || depth >= 60 {
        nodes.push(Node {
            bounds,
            first: u32::try_from(start).unwrap_or(0),
            count: u32::try_from(count).unwrap_or(0),
        });
        return node_idx;
    }
    let mut mid = 0_usize;
    if depth < 40 {
        let best_x = best_axis_sah(boxes, slice, Axis::X);
        let best_y = best_axis_sah(boxes, slice, Axis::Y);
        let chosen = match (best_x, best_y) {
            (Some((cx, sx)), Some((cy, sy))) => {
                if cx <= cy {
                    Some((Axis::X, sx))
                } else {
                    Some((Axis::Y, sy))
                }
            }
            (Some((_, sx)), None) => Some((Axis::X, sx)),
            (None, Some((_, sy))) => Some((Axis::Y, sy)),
            (None, None) => None,
        };
        if let (Some((axis, split_pos)), Some(sub)) = (chosen, order.get_mut(start..end)) {
            let mut i = 0_usize;
            let mut j = sub.len();
            while i < j {
                let go_left = sub.get(i).is_some_and(|&idx| {
                    boxes
                        .get(usize::try_from(idx).unwrap_or(usize::MAX))
                        .is_some_and(|&bb| centroid_axis(bb, axis) < split_pos)
                });
                if go_left {
                    i += 1;
                } else {
                    j -= 1;
                    sub.swap(i, j);
                }
            }
            mid = i;
        }
    }
    if mid == 0 || mid == count {
        let split_axis = if (bounds.max.x - bounds.min.x) >= (bounds.max.y - bounds.min.y) {
            Axis::X
        } else {
            Axis::Y
        };
        mid = count / 2;
        if let Some(sub) = order.get_mut(start..end) {
            sub.select_nth_unstable_by(mid, |&a, &b| {
                let ca = boxes
                    .get(usize::try_from(a).unwrap_or(usize::MAX))
                    .map_or(0.0, |&bb| centroid_axis(bb, split_axis));
                let cb = boxes
                    .get(usize::try_from(b).unwrap_or(usize::MAX))
                    .map_or(0.0, |&bb| centroid_axis(bb, split_axis));
                ca.total_cmp(&cb)
            });
        }
    }
    nodes.push(Node {
        bounds,
        first: 0,
        count: 0,
    });
    let _left = build_node(boxes, order, start, start + mid, depth + 1, nodes);
    let right = build_node(boxes, order, start + mid, end, depth + 1, nodes);
    if let Some(node) = nodes.get_mut(node_idx) {
        node.first = u32::try_from(right).unwrap_or(0);
    }
    node_idx
}
