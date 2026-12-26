use std::cmp::Ordering;
use std::collections::HashMap;

use super::{Frame, Size, outer_span};
use crate::flat::{Box2, P2};
use crate::limit::limits;
use crate::paper::{Dim, Item, STACK, TEXT, wide};

pub(super) fn thread_label(label: &str) -> bool {
    let rest = match label.split_once("x ") {
        Some((n, rest)) if !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) => rest,
        _ => label,
    };
    let body = rest.strip_prefix("Tr").or_else(|| rest.strip_prefix('M'));
    body.is_some_and(|s| s.as_bytes().first().is_some_and(u8::is_ascii_digit))
}

pub(super) fn in_hatch(p: P2, others: &[Item]) -> bool {
    let mut inside = false;
    for item in others {
        let Item::Hatch(hatch) = item else { continue };
        for ring in &hatch.loops {
            for ((a, _), (b, _)) in ring.iter().zip(ring.iter().cycle().skip(1)) {
                if (a.y > p.y) != (b.y > p.y)
                    && (p.y - a.y).mul_add((b.x - a.x) / (b.y - a.y), a.x) > p.x
                {
                    inside = !inside;
                }
            }
        }
    }
    inside
}

pub(super) fn spill(label: &str, size: f64) -> f64 {
    if size < wide(label, TEXT) + 1.0 {
        wide(label, TEXT) + 8.0
    } else {
        0.0
    }
}

pub(super) fn met(one: (P2, P2), two: (P2, P2)) -> bool {
    let way = one.0.way(one.1);
    let place = |p: P2| P2::new(p.x - one.0.x, p.y - one.0.y);
    let off = |p: P2| place(p).dot(way.left()).abs();
    let (s, t) = (place(two.0).dot(way), place(two.1).dot(way));
    off(two.0).max(off(two.1)) < 0.05 && s.min(t) < one.0.to(one.1) + 0.05 && s.max(t) > -0.05
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Axis {
    Level,
    Upright,
}

#[derive(Clone, Copy)]
struct RoundScore {
    rank: u8,
    length: f64,
    dist: f64,
}

impl RoundScore {
    fn cmp(self, other: Self) -> Ordering {
        self.rank
            .cmp(&other.rank)
            .then(self.length.total_cmp(&other.length))
            .then(other.dist.total_cmp(&self.dist))
    }
}

const NEAR_DUP_OVERLAP: f64 = 0.85;
const NEAR_DUP_DIFF: f64 = 0.05;
const TINY_DELTA_MM: f64 = 6.0;
const LARGE_ASM_MM: f64 = 200.0;
const DELTA_MATCH_MM: f64 = 0.15;
const END_MATCH_MM: f64 = 0.5;
const EDGE_NEAR: f64 = 6.0;
const SLOT_STACK_PERP_MM: f64 = 45.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum ViewSide {
    Below,
    Above,
    Before,
    Beside,
}

#[derive(Clone, Copy)]
struct SpanInfo {
    idx: usize,
    axis: Axis,
    side: ViewSide,
    lo: f64,
    hi: f64,
    value: f64,
    protected: bool,
}

fn norm_round_label(label: &str) -> String {
    label
        .trim()
        .replace(',', ".")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn is_fit_token(token: &str) -> bool {
    if token.is_empty() || token.starts_with('M') {
        return false;
    }
    if let Some((hole, pin)) = token.split_once('/') {
        !pin.contains('/') && limits(10.0, hole).is_some() && limits(10.0, pin).is_some()
    } else {
        limits(10.0, token).is_some()
    }
}

fn is_protected_label(label: &str) -> bool {
    let trimmed = label.trim();
    if trimmed.contains('\u{b1}') || trimmed.contains(STACK) || trimmed.contains('\u{2300}') {
        return true;
    }
    if thread_label(trimmed) {
        return true;
    }
    if trimmed
        .strip_prefix('R')
        .is_some_and(|rest| rest.as_bytes().first().is_some_and(u8::is_ascii_digit))
    {
        return true;
    }
    trimmed.split_whitespace().skip(1).any(is_fit_token)
}

fn view_side(dim: &Dim, axis: Axis, area: Box2) -> ViewSide {
    match axis {
        Axis::Upright => {
            if dim.line.x < f64::midpoint(area.low.x, area.high.x) {
                ViewSide::Before
            } else {
                ViewSide::Beside
            }
        }
        Axis::Level => {
            if dim.line.y < f64::midpoint(area.low.y, area.high.y) {
                ViewSide::Below
            } else {
                ViewSide::Above
            }
        }
    }
}

fn round_on_edge(around: Box2, area: Box2, way: P2) -> bool {
    let ends = if way.x.abs() > way.y.abs() {
        [around.low.x - area.low.x, area.high.x - around.high.x]
    } else {
        [around.low.y - area.low.y, area.high.y - around.high.y]
    };
    ends.into_iter().any(|off| off < EDGE_NEAR)
}

pub(super) fn dedup_rounds<'a>(
    sizes: Vec<&'a Size>,
    frame: &Frame,
    area: Box2,
    others: &[Item],
) -> Vec<&'a Size> {
    let view_mid = area.low.mix(area.high, 0.5);
    let mut best_auto: HashMap<String, (usize, RoundScore)> = HashMap::new();
    let mut explicit: HashMap<String, bool> = HashMap::new();
    let mut keep = vec![true; sizes.len()];
    let mut round_keys: Vec<Option<String>> = vec![None; sizes.len()];

    for (idx, size) in sizes.iter().enumerate() {
        let Size::Round {
            from,
            to,
            r,
            label,
            at,
            own,
            ..
        } = size
        else {
            continue;
        };
        let (a, b) = (frame.flat(*from), frame.flat(*to));
        let long = a.to(b);
        if long < 1e-6 {
            continue;
        }
        let key = norm_round_label(label);
        if let Some(slot) = round_keys.get_mut(idx) {
            *slot = Some(key.clone());
        }
        if at.is_some() {
            explicit.insert(key, true);
            continue;
        }
        let r_paper = r * frame.scale;
        let way = a.way(b);
        let side = way.left();
        let mid = a.mix(b, 0.5);
        let ends = (mid.along(side, -r_paper), mid.along(side, r_paper));
        let outer = outer_span(ends, area);
        let hatched = in_hatch(mid, others);
        let around = Box2::around([
            a.along(side, -r_paper),
            a.along(side, r_paper),
            b.along(side, -r_paper),
            b.along(side, r_paper),
        ]);
        let on_edge = around.is_some_and(|box2| round_on_edge(box2, area, way));
        let inner = *own && !on_edge && (way.x.abs() < 1e-6 || way.y.abs() < 1e-6);
        let narrow = 2.0 * r_paper <= 14.0;
        let fits_in_place = !thread_label(label)
            && !hatched
            && !outer
            && (inner || (!narrow && 2.0 * r_paper > wide(label, TEXT) + 1.0));
        let dist = mid.to(view_mid);
        let rank = (u8::from(fits_in_place) << 3)
            | (u8::from(!outer) << 2)
            | (u8::from(*own) << 1)
            | u8::from(!hatched);
        let score = RoundScore {
            rank,
            length: long,
            dist,
        };
        if let Some(&(prev_idx, prev_score)) = best_auto.get(&key) {
            if score.cmp(prev_score) == Ordering::Greater {
                if let Some(flag) = keep.get_mut(prev_idx) {
                    *flag = false;
                }
                best_auto.insert(key, (idx, score));
            } else if let Some(flag) = keep.get_mut(idx) {
                *flag = false;
            }
        } else {
            best_auto.insert(key, (idx, score));
        }
    }

    for (idx, key_opt) in round_keys.into_iter().enumerate() {
        let Some(key) = key_opt else { continue };
        let Some(Size::Round { at: None, .. }) = sizes.get(idx) else {
            continue;
        };
        if explicit.contains_key(&key)
            && let Some(flag) = keep.get_mut(idx)
        {
            *flag = false;
        }
    }

    sizes
        .into_iter()
        .zip(keep)
        .filter_map(|(size, kept)| kept.then_some(size))
        .collect()
}

fn near_duplicate(a: &SpanInfo, b: &SpanInfo) -> bool {
    if a.axis != b.axis {
        return false;
    }
    let len_a = a.hi - a.lo;
    let len_b = b.hi - b.lo;
    let max_len = len_a.max(len_b);
    let max_val = a.value.max(b.value);
    if max_len <= 1e-6 || max_val <= 1e-6 {
        return false;
    }
    let ov = (a.hi.min(b.hi) - a.lo.max(b.lo)).max(0.0);
    ov / max_len >= NEAR_DUP_OVERLAP && (a.value - b.value).abs() / max_val < NEAR_DUP_DIFF
}

fn matches_residual(delta: &SpanInfo, a: &SpanInfo, b: &SpanInfo) -> bool {
    let diff = (a.value - b.value).abs();
    if (diff - delta.value).abs() > DELTA_MATCH_MM {
        return false;
    }
    let (outer, inner) = if a.hi - a.lo >= b.hi - b.lo {
        (a, b)
    } else {
        (b, a)
    };
    let low_gap =
        (delta.lo - outer.lo).abs() <= END_MATCH_MM && (delta.hi - inner.lo).abs() <= END_MATCH_MM;
    let high_gap =
        (delta.lo - inner.hi).abs() <= END_MATCH_MM && (delta.hi - outer.hi).abs() <= END_MATCH_MM;
    low_gap || high_gap
}

pub(super) fn trim_spans(items: &mut Vec<Item>, stated: &mut Vec<bool>, area: Box2, scale: f64) {
    let mut spans: Vec<SpanInfo> = Vec::new();
    for (idx, item) in items.iter().enumerate() {
        let Item::Dim(dim) = item else { continue };
        if dim.bare || dim.spot.is_some() {
            continue;
        }
        let axis = if dim.turn.cos().abs() < 1e-6 {
            Axis::Upright
        } else if dim.turn.sin().abs() < 1e-6 {
            Axis::Level
        } else {
            continue;
        };
        let way = P2::new(dim.turn.cos(), dim.turn.sin());
        let (p, q) = dim.ends();
        let (a, b) = (p.dot(way), q.dot(way));
        let is_stated = stated.get(idx).copied().unwrap_or(false);
        spans.push(SpanInfo {
            idx,
            axis,
            side: view_side(dim, axis, area),
            lo: a.min(b),
            hi: a.max(b),
            value: dim.value,
            protected: is_stated || is_protected_label(&dim.label),
        });
    }
    if spans.len() < 2 {
        return;
    }

    let mut drop_flags = vec![false; items.len()];
    dedup_slot_spans(items, stated, &mut drop_flags);
    let mut near_pairs: Vec<(usize, usize)> = Vec::new();

    for i in 0..spans.len() {
        for j in (i + 1)..spans.len() {
            let (Some(&a), Some(&b)) = (spans.get(i), spans.get(j)) else {
                continue;
            };
            if !near_duplicate(&a, &b) {
                continue;
            }
            near_pairs.push((i, j));
            if a.side != b.side || (a.protected && b.protected) {
                continue;
            }
            let victim = if a.protected {
                b.idx
            } else if b.protected || a.value < b.value {
                a.idx
            } else {
                b.idx
            };
            if let Some(flag) = drop_flags.get_mut(victim) {
                *flag = true;
            }
        }
    }

    let inv_scale = if scale > 1e-9 { 1.0 / scale } else { 1.0 };
    for delta in &spans {
        if delta.protected || delta.value >= TINY_DELTA_MM {
            continue;
        }
        let view_span = match delta.axis {
            Axis::Upright => (area.high.y - area.low.y) * inv_scale,
            Axis::Level => (area.high.x - area.low.x) * inv_scale,
        };
        if view_span <= LARGE_ASM_MM {
            continue;
        }
        let is_residual = near_pairs.iter().any(|&(i, j)| {
            let (Some(a), Some(b)) = (spans.get(i), spans.get(j)) else {
                return false;
            };
            a.axis == delta.axis && matches_residual(delta, a, b)
        });
        if is_residual && let Some(flag) = drop_flags.get_mut(delta.idx) {
            *flag = true;
        }
    }

    let mut pos = 0_usize;
    items.retain(|_| {
        let keep = !drop_flags.get(pos).copied().unwrap_or(false);
        pos += 1;
        keep
    });
    let mut spos = 0_usize;
    stated.retain(|_| {
        let keep = !drop_flags.get(spos).copied().unwrap_or(false);
        spos += 1;
        keep
    });
}

struct SlotSpan {
    idx: usize,
    axis: Axis,
    key: String,
    lo: f64,
    hi: f64,
    perp: f64,
}

fn slot_span_info(dim: &Dim, idx: usize) -> Option<SlotSpan> {
    if dim.spot.is_some() || !super::slot::is_slot_fit(&dim.label) {
        return None;
    }
    let axis = if dim.turn.cos().abs() < 1e-6 {
        Axis::Upright
    } else if dim.turn.sin().abs() < 1e-6 {
        Axis::Level
    } else {
        return None;
    };
    let way = P2::new(dim.turn.cos(), dim.turn.sin());
    let norm = way.left();
    let (p, q) = dim.ends();
    let (a, b) = (p.dot(way), q.dot(way));
    let perp = f64::midpoint(dim.a.dot(norm), dim.b.dot(norm));
    Some(SlotSpan {
        idx,
        axis,
        key: norm_round_label(&dim.label),
        lo: a.min(b),
        hi: a.max(b),
        perp,
    })
}

fn dedup_slot_spans(items: &[Item], stated: &[bool], drop_flags: &mut [bool]) {
    let slots: Vec<SlotSpan> = items
        .iter()
        .enumerate()
        .filter_map(|(idx, item)| match item {
            Item::Dim(dim) => slot_span_info(dim, idx),
            _ => None,
        })
        .collect();
    for i in 0..slots.len() {
        let Some(a) = slots.get(i) else {
            continue;
        };
        if drop_flags.get(a.idx).copied().unwrap_or(false) {
            continue;
        }
        let st_a = stated.get(a.idx).copied().unwrap_or(false);
        for b in slots.iter().skip(i + 1) {
            let st_b = stated.get(b.idx).copied().unwrap_or(false);
            if drop_flags.get(b.idx).copied().unwrap_or(false)
                || a.axis != b.axis
                || a.key != b.key
                || (st_a && st_b)
                || (a.perp - b.perp).abs() > SLOT_STACK_PERP_MM
            {
                continue;
            }
            let max_len = (a.hi - a.lo).max(b.hi - b.lo);
            if max_len <= 1e-6 {
                continue;
            }
            let ov = (a.hi.min(b.hi) - a.lo.max(b.lo)).max(0.0);
            if ov / max_len < NEAR_DUP_OVERLAP {
                continue;
            }
            let victim = if st_b && !st_a { a.idx } else { b.idx };
            if let Some(flag) = drop_flags.get_mut(victim) {
                *flag = true;
            }
            if victim == a.idx {
                break;
            }
        }
    }
}

#[cfg(test)]
#[path = "trim.test.rs"]
mod tests;
