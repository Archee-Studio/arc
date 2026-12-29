pub(crate) use crate::layout::check::clash::{Page, Plate, Rule};
pub(crate) use crate::ink::flat::{Box2, Ink, P2};
pub(crate) use crate::ink::norm::{ROW, ROW_LEAST};
pub(crate) use crate::ink::paper::{Dim, Item};
use crate::layout::marks::avoid::{OutlineIndex, RestCtx, Scratch, cost_bounded, tight};

const MAX_GAP: f64 = 13.5;
const OVERLAP_EPS: f64 = 0.2;
const DEPTH_EPS: f64 = 0.5;
const COST_EPS: f64 = 1e-9;
const CLEAR_EPS: f64 = 1e-6;

#[derive(Clone, Copy)]
struct Entry {
    idx: usize,
    depth: f64,
    lo: f64,
    hi: f64,
}

fn side_info(dim: &Dim, area: Box2) -> Option<(usize, f64, f64, f64)> {
    if dim.bare || dim.spot.is_some() {
        return None;
    }
    let upright = dim.turn.cos().abs() < 1e-6;
    if !upright && dim.turn.sin().abs() > 1e-6 {
        return None;
    }
    let (at, low, high) = if upright {
        (dim.line.x, area.low.x, area.high.x)
    } else {
        (dim.line.y, area.low.y, area.high.y)
    };
    let base = usize::from(upright) * 2;
    if at < low {
        Some((base, low, -1.0, low - at))
    } else if at > high {
        Some((base + 1, high, 1.0, at - high))
    } else {
        None
    }
}

fn measured_span(dim: &Dim) -> (f64, f64) {
    let way = P2::new(dim.turn.cos(), dim.turn.sin());
    let (p, q) = dim.ends();
    let (a, b) = (p.dot(way), q.dot(way));
    (a.min(b), a.max(b))
}

fn moved_line(dim: &Dim, side: usize, edge: f64, out: f64, depth: f64) -> P2 {
    let level = out.mul_add(depth, edge);
    if side >= 2 {
        P2::new(level, dim.line.y)
    } else {
        P2::new(dim.line.x, level)
    }
}

fn collect_rest(items: &[Item], others: &[Item], skip: usize) -> Vec<Dim> {
    items
        .iter()
        .enumerate()
        .filter(|(idx, _)| *idx != skip)
        .map(|(_, item)| item)
        .chain(others)
        .filter_map(|item| match item {
            Item::Dim(dim) => Some(dim.clone()),
            _ => None,
        })
        .collect()
}

fn free_at(
    cand: &Dim,
    now_cost: f64,
    page: &Page,
    index: &OutlineIndex,
    rest: &RestCtx<'_>,
    scratch: &mut Scratch,
) -> bool {
    let cand_cost = cost_bounded(cand, page, index, rest, scratch, now_cost + COST_EPS);
    if cand_cost > now_cost + COST_EPS {
        return false;
    }
    if cand_cost < CLEAR_EPS {
        return true;
    }
    let plate = Plate::new(&cand.words());
    if page.cost(&plate) > CLEAR_EPS || rest.page.cost(&plate) > CLEAR_EPS {
        return false;
    }
    if let Some((a, b)) = cand.lines().into_iter().next() {
        let bar = [Rule {
            a,
            b,
            ink: Ink::Dim,
        }];
        if page.rules_cost(&bar, CLEAR_EPS) > CLEAR_EPS
            || rest.page.rules_cost(&bar, CLEAR_EPS) > CLEAR_EPS
        {
            return false;
        }
    }
    tight(cand, rest.dims) <= CLEAR_EPS
}

pub(crate) fn compact(items: &mut [Item], others: &[Item], (area, pitch): (Box2, f64)) {
    let target = pitch.clamp(ROW_LEAST, ROW);
    let mut page = Page::default();
    for item in others {
        page.add(item);
    }
    page.guard_sections(others);
    let index = OutlineIndex::build(&page.rules);
    let mut scratch = Scratch::new();
    for side in 0..4 {
        let mut edge = 0.0;
        let mut out = 1.0;
        let mut entries = Vec::new();
        for (idx, item) in items.iter().enumerate() {
            let Item::Dim(dim) = item else { continue };
            let Some((found, at, dir, depth)) = side_info(dim, area) else {
                continue;
            };
            if found != side {
                continue;
            }
            edge = at;
            out = dir;
            let (lo, hi) = measured_span(dim);
            entries.push(Entry { idx, depth, lo, hi });
        }
        if entries.is_empty() {
            continue;
        }
        entries.sort_by(|a, b| a.depth.total_cmp(&b.depth));
        for pos in 0..entries.len() {
            let Some(cur) = entries.get(pos).copied() else {
                continue;
            };
            let mut base_depth = 0.0_f64;
            for prev in entries.iter().take(pos) {
                let overlaps = cur.lo < prev.hi - OVERLAP_EPS && prev.lo < cur.hi - OVERLAP_EPS;
                if prev.depth < cur.depth - DEPTH_EPS && overlaps {
                    base_depth = base_depth.max(prev.depth);
                }
            }
            let gap = cur.depth - base_depth;
            if gap <= MAX_GAP {
                continue;
            }
            let new_depth = base_depth + target;
            if new_depth >= cur.depth - DEPTH_EPS {
                continue;
            }
            let Some(Item::Dim(dim)) = items.get(cur.idx).cloned() else {
                continue;
            };
            let cand = Dim {
                line: moved_line(&dim, side, edge, out, new_depth),
                ..dim.clone()
            };
            let rest_dims = collect_rest(items, others, cur.idx);
            let rest = RestCtx::build(&rest_dims);
            let now_cost = cost_bounded(&dim, &page, &index, &rest, &mut scratch, f64::INFINITY);
            if free_at(&cand, now_cost, &page, &index, &rest, &mut scratch) {
                if let Some(slot) = items.get_mut(cur.idx) {
                    *slot = Item::Dim(cand);
                }
                if let Some(entry) = entries.get_mut(pos) {
                    entry.depth = new_depth;
                }
            }
        }
    }
}
