use std::f64::consts::FRAC_PI_2;

pub(crate) use crate::ink::flat::{Box2, P2};
pub(crate) use crate::ink::paper::Dim;
use crate::layout::marks::Size;
use crate::layout::marks::lane::{Choice, Side, depth};

pub(crate) const LOCAL: f64 = 25.0;
const OUTER_SPAN: f64 = 0.55;
const ANCHOR_BIAS: f64 = 0.12;

#[derive(Clone, Copy)]
enum Axis {
    Horizontal,
    Vertical,
}

fn axis((a, b): (P2, P2)) -> Option<Axis> {
    if (a.y - b.y).abs() < 1e-6 {
        Some(Axis::Horizontal)
    } else if (a.x - b.x).abs() <= 1e-6 {
        Some(Axis::Vertical)
    } else {
        None
    }
}

fn gaps(around: Box2, area: Box2, axis: Axis) -> (f64, f64, Side, Side) {
    match axis {
        Axis::Horizontal => (
            around.low.y - area.low.y,
            area.high.y - around.high.y,
            Side::Below,
            Side::Above,
        ),
        Axis::Vertical => (
            around.low.x - area.low.x,
            area.high.x - around.high.x,
            Side::Before,
            Side::Beside,
        ),
    }
}

pub(crate) fn crosses(size: &Size, x: f64) -> bool {
    matches!(size, Size::Span { around, .. } if around.low.x < x && around.high.x > x)
}

pub(crate) fn within(own: Box2, area: Box2) -> Box2 {
    let held = |p: P2| {
        P2::new(
            p.x.clamp(area.low.x, area.high.x),
            p.y.clamp(area.low.y, area.high.y),
        )
    };
    Box2 {
        low: held(own.low),
        high: held(own.high),
    }
}

pub(crate) fn outer_span(ends: (P2, P2), area: Box2) -> bool {
    let Some(dir) = axis(ends) else {
        return false;
    };
    let (span, view_span) = match dir {
        Axis::Horizontal => ((ends.1.x - ends.0.x).abs(), area.high.x - area.low.x),
        Axis::Vertical => ((ends.1.y - ends.0.y).abs(), area.high.y - area.low.y),
    };
    view_span > 1e-6 && span > OUTER_SPAN * view_span
}

fn anchor_side(ends: (P2, P2), area: Box2) -> Option<(Side, Side)> {
    match axis(ends)? {
        Axis::Vertical => {
            let view_w = area.high.x - area.low.x;
            if view_w <= 1e-6 {
                return None;
            }
            let x_mid = f64::midpoint(ends.0.x, ends.1.x);
            let from_left = x_mid - area.low.x;
            let from_right = area.high.x - x_mid;
            let bias = ANCHOR_BIAS * view_w;
            if from_left > from_right + bias {
                Some((Side::Beside, Side::Before))
            } else if from_right > from_left + bias {
                Some((Side::Before, Side::Beside))
            } else {
                None
            }
        }
        Axis::Horizontal => {
            let view_h = area.high.y - area.low.y;
            if view_h <= 1e-6 {
                return None;
            }
            let y_mid = f64::midpoint(ends.0.y, ends.1.y);
            let from_bottom = y_mid - area.low.y;
            let from_top = area.high.y - y_mid;
            let bias = ANCHOR_BIAS * view_h;
            if from_bottom > from_top + bias {
                Some((Side::Above, Side::Below))
            } else if from_top > from_bottom + bias {
                Some((Side::Below, Side::Above))
            } else {
                None
            }
        }
    }
}

pub(crate) fn usual_side(
    (a, b): (P2, P2),
    around: Box2,
    area: Box2,
    (before, beside): (usize, usize),
    (far, near): (f64, f64),
) -> (Side, Side) {
    if let Some(pair) = anchor_side((a, b), area) {
        return pair;
    }
    let nearer = |usual: f64, other: f64| usual > far && usual > other + near;
    if (a.y - b.y).abs() < 1e-6 {
        let lower = f64::midpoint(a.y, b.y) < f64::midpoint(area.low.y, area.high.y);
        if nearer(around.low.y - area.low.y, area.high.y - around.high.y) && !lower {
            (Side::Above, Side::Below)
        } else {
            (Side::Below, Side::Above)
        }
    } else if nearer(area.high.x - around.high.x, around.low.x - area.low.x)
        || (outer_span((a, b), area) && before < beside)
    {
        (Side::Before, Side::Beside)
    } else {
        (Side::Beside, Side::Before)
    }
}

pub(crate) fn outward(
    ends: (P2, P2),
    area: Box2,
    centres: (bool, bool),
) -> Option<crate::layout::rules::steer::Side> {
    pub(crate) use crate::layout::rules::steer::Side as SteerSide;
    let edge = |p: P2| match axis(ends) {
        Some(Axis::Horizontal) => (p.y - area.low.y).min(area.high.y - p.y),
        _ => (p.x - area.low.x).min(area.high.x - p.x),
    };
    let end_edge = |p: P2| match axis(ends) {
        Some(Axis::Vertical) => (p.y - area.low.y).min(area.high.y - p.y),
        _ => f64::INFINITY,
    };
    let reaches_end = end_edge(ends.0) <= 1.0 || end_edge(ends.1) <= 1.0;
    if !centres.0 && !centres.1 && edge(ends.0) > 1.0 && !reaches_end {
        return None;
    }
    match axis(ends)? {
        Axis::Horizontal => Some(SteerSide::Below),
        Axis::Vertical => Some(SteerSide::Right),
    }
}

pub(crate) fn linear_side(ends: (P2, P2), around: Box2, area: Box2, near: f64) -> Option<Side> {
    let view_w = area.high.x - area.low.x;
    let view_h = area.high.y - area.low.y;
    match axis(ends)? {
        Axis::Horizontal => {
            let span = (ends.1.x - ends.0.x).abs();
            let local_h = view_h > 1e-6 && (around.high.y - around.low.y) < 0.45 * view_h;
            if !local_h && view_w > 1e-6 && span > 0.70 * view_w {
                return None;
            }
            let cy = f64::midpoint(ends.0.y, ends.1.y);
            if view_h > 1e-6 {
                let rel = (cy - area.low.y) / view_h;
                if rel <= 0.40 {
                    return Some(Side::Below);
                }
                if rel >= 0.60 {
                    return Some(Side::Above);
                }
            }
            let below_gap = (around.low.y - area.low.y).max(0.0);
            let above_gap = (area.high.y - around.high.y).max(0.0);
            let mid_y = f64::midpoint(area.low.y, area.high.y);
            if cy < mid_y && below_gap < above_gap && above_gap > 2.0 * below_gap.max(near) {
                Some(Side::Below)
            } else if cy > mid_y && above_gap < below_gap && below_gap > 2.0 * above_gap.max(near) {
                Some(Side::Above)
            } else {
                None
            }
        }
        Axis::Vertical => {
            let span = (ends.1.y - ends.0.y).abs();
            let local_w = view_w > 1e-6 && (around.high.x - around.low.x) < 0.45 * view_w;
            if !local_w && view_h > 1e-6 && span > 0.70 * view_h {
                return None;
            }
            let cx = f64::midpoint(ends.0.x, ends.1.x);
            let left_gap = (around.low.x - area.low.x).max(0.0);
            let right_gap = (area.high.x - around.high.x).max(0.0);
            let mid_x = f64::midpoint(area.low.x, area.high.x);
            if cx < mid_x && left_gap < right_gap && right_gap > 2.0 * left_gap.max(near) {
                Some(Side::Before)
            } else if cx > mid_x && right_gap < left_gap && left_gap > 2.0 * right_gap.max(near) {
                Some(Side::Beside)
            } else {
                None
            }
        }
    }
}

pub(crate) fn only_side(around: Box2, area: Box2, ends: (P2, P2), near: f64) -> Option<Side> {
    if outer_span(ends, area) {
        return None;
    }
    let (low_gap, high_gap, low_side, high_side) = gaps(around, area, axis(ends)?);
    let closer = if low_gap <= high_gap {
        low_side
    } else {
        high_side
    };
    let least = low_gap.min(high_gap);
    let most = low_gap.max(high_gap);
    (least > LOCAL || (most > LOCAL && most > 2.0 * least.max(near))).then_some(closer)
}

pub(crate) fn choices(
    ends: (P2, P2),
    around: Box2,
    area: Box2,
    row: f64,
    label: &str,
    value: f64,
) -> Vec<Choice> {
    if outer_span(ends, area) {
        return Vec::new();
    }
    let Some(dir) = axis(ends) else {
        return Vec::new();
    };
    let (low_gap, high_gap, low_side, high_side) = gaps(around, area, dir);
    if !crate::layout::marks::place::slot::is_slot_fit(label) && low_gap.min(high_gap) <= LOCAL {
        return Vec::new();
    }
    let (a, b) = ends;
    let (low, high, bound_low, bound_high, turn) = match dir {
        Axis::Horizontal => (a.x.min(b.x), a.x.max(b.x), area.low.y, area.high.y, 0.0),
        Axis::Vertical => (
            a.y.min(b.y),
            a.y.max(b.y),
            area.low.x,
            area.high.x,
            FRAC_PI_2,
        ),
    };
    let spot = |along: f64, deep: f64| match dir {
        Axis::Horizontal => P2::new(along, deep),
        Axis::Vertical => P2::new(deep, along),
    };
    let mut out = Vec::new();
    for side in [low_side, high_side] {
        for index in 0..4 {
            let far = depth(index, row);
            let (from, line) = match side {
                Side::Above => (around.high.y, around.high.y + far),
                Side::Below => (around.low.y, around.low.y - far),
                Side::Before => (around.low.x, around.low.x - far),
                Side::Beside => (around.high.x, around.high.x + far),
            };
            if line <= bound_low + 1.0 || line >= bound_high - 1.0 {
                continue;
            }
            out.push(Choice {
                side,
                index,
                dim: Dim {
                    a: spot(low, from),
                    b: spot(high, from),
                    line: spot(low, line),
                    turn,
                    label: label.to_owned(),
                    value,
                    bare: false,
                    slide: 0.0,
                    spot: None,
                    layer: None,
                },
            });
        }
    }
    out
}

pub(crate) fn inside(dim: &Dim, area: Box2) -> bool {
    dim.line.x >= area.low.x
        && dim.line.x <= area.high.x
        && dim.line.y >= area.low.y
        && dim.line.y <= area.high.y
}

pub(crate) fn lane_for(axis: (P2, P2), side: Option<crate::layout::rules::steer::Side>) -> Option<Side> {
    pub(crate) use crate::layout::rules::steer::Side as SteerSide;
    let flat = (axis.0.y - axis.1.y).abs() < 1e-6;
    match (flat, side?) {
        (true, SteerSide::Above) => Some(Side::Above),
        (true, SteerSide::Below) => Some(Side::Below),
        (false, SteerSide::Left) => Some(Side::Before),
        (false, SteerSide::Right) => Some(Side::Beside),
        _ => None,
    }
}

pub(crate) fn slide_for(dim: &mut Dim, side: Option<crate::layout::rules::steer::Side>) {
    pub(crate) use crate::layout::rules::steer::Side as SteerSide;
    let Some(side) = side else { return };
    let (p, q) = dim.ends();
    let flat = dim.turn.sin().abs() < 1e-6;
    let dir = match (flat, side) {
        (true, SteerSide::Left) => -1.0,
        (true, SteerSide::Right) => 1.0,
        (false, SteerSide::Below) => -1.0,
        (false, SteerSide::Above) => 1.0,
        _ => return,
    };
    let width = crate::ink::paper::wide(&dim.label, crate::ink::paper::TEXT);
    dim.slide = if p.to(q) < width + 1.0 {
        if dir < 0.0 { -0.01 } else { 0.0 }
    } else {
        dir * (2.0f64.mul_add(crate::ink::paper::ARROW, f64::midpoint(p.to(q), width)) + 1.0)
    };
}

pub(crate) fn walk_path(path: &crate::ink::flat::Path2, out: &mut Vec<P2>) {
    let mut s = 0.0;
    let length = path.length();
    if !length.is_finite() || length < 0.0 {
        return;
    }
    while s <= length {
        out.push(path.at(s / length.max(1e-9)));
        let next = s + 1.0;
        if !next.is_finite() || next <= s {
            break;
        }
        s = next;
    }
}

pub(crate) fn walk_words(words: &crate::ink::paper::Words, out: &mut Vec<P2>) {
    let way = P2::new(words.turn.cos(), words.turn.sin());
    let half = crate::ink::paper::wide(&words.text, words.height) / 2.0;
    for up in [0.0, words.height * 0.5, words.height] {
        let middle = words.at.along(way.left(), up);
        walk_path(
            &crate::ink::flat::Path2::Line(middle.along(way, -half), middle.along(way, half)),
            out,
        );
    }
}

pub(crate) fn append_item_obstacles(item: &crate::ink::paper::Item, out: &mut Vec<P2>) {
    match item {
        crate::ink::paper::Item::Angle(angle) => {
            for part in angle.parts() {
                match part {
                    crate::ink::paper::Item::Stroke(stroke) => walk_path(&stroke.path, out),
                    crate::ink::paper::Item::Words(words) => walk_words(&words, out),
                    _ => {}
                }
            }
        }
        crate::ink::paper::Item::Dim(dim) => {
            for (a, b) in dim.lines() {
                walk_path(&crate::ink::flat::Path2::Line(a, b), out);
            }
            walk_words(&dim.words(), out);
        }
        _ => {}
    }
}

fn outer_side(dim: &Dim, area: Box2) -> Option<(usize, f64, f64)> {
    let upright = dim.turn.cos().abs() < 1e-6;
    if dim.bare || dim.spot.is_some() || (!upright && dim.turn.sin().abs() > 1e-6) {
        return None;
    }
    if upright {
        if dim.line.x < area.low.x {
            Some((2, area.low.x, area.low.x - dim.line.x))
        } else {
            (dim.line.x > area.high.x).then_some((3, area.high.x, dim.line.x - area.high.x))
        }
    } else if dim.line.y < area.low.y {
        Some((0, area.low.y, area.low.y - dim.line.y))
    } else {
        (dim.line.y > area.high.y).then_some((1, area.high.y, dim.line.y - area.high.y))
    }
}

pub(crate) fn align_chains(
    items: &mut [crate::ink::paper::Item],
    others: &[crate::ink::paper::Item],
    area: Box2,
) {
    use crate::ink::paper::Item;
    use crate::layout::check::clash::{Page, Plate};
    const SAME: f64 = 0.05;
    let joined = |a: (f64, f64), b: (f64, f64)| (a.0 - b.1).abs() < SAME || (b.0 - a.1).abs() < SAME;
    let over = |a: (f64, f64), b: (f64, f64)| a.0 < b.1 - SAME && b.0 < a.1 - SAME;
    let mut page = Page::default();
    others.iter().for_each(|item| page.add(item));
    page.guard_sections(others);
    for wanted in 0..4 {
        let upright = wanted >= 2;
        let out: f64 = if wanted % 2 == 0 { -1.0 } else { 1.0 };
        let mut bars: Vec<(usize, f64, f64, (f64, f64))> = items
            .iter()
            .enumerate()
            .filter_map(|(idx, item)| {
                let Item::Dim(dim) = item else { return None };
                let (side, edge, dist) = outer_side(dim, area)?;
                if side != wanted {
                    return None;
                }
                let way = P2::new(dim.turn.cos(), dim.turn.sin());
                let (p, q) = dim.ends();
                let (s, t) = (p.dot(way), q.dot(way));
                Some((idx, edge, dist, (s.min(t), s.max(t))))
            })
            .collect();
        for _ in 0..bars.len() {
            let mut moved_any = false;
            for i in 0..bars.len() {
                let Some(&(idx, edge, dist, span)) = bars.get(i) else {
                    continue;
                };
                let target = bars
                    .iter()
                    .filter(|&&(other_idx, _, other_dist, other_span)| {
                        other_idx != idx && other_dist > dist + 0.5 && joined(span, other_span)
                    })
                    .map(|&(_, _, other_dist, _)| other_dist)
                    .min_by(f64::total_cmp);
                let Some(target) = target else {
                    continue;
                };
                let blocked = bars.iter().enumerate().any(|(j, &(_, _, other_dist, other_span))| {
                    j != i
                        && over(span, other_span)
                        && other_dist > dist + 0.5
                        && other_dist <= target + 0.5
                });
                if blocked {
                    continue;
                }
                let Some(Item::Dim(dim)) = items.get(idx).cloned() else {
                    continue;
                };
                let level = out.mul_add(target, edge);
                let line = if upright {
                    P2::new(level, dim.line.y)
                } else {
                    P2::new(dim.line.x, level)
                };
                let cand = Dim {
                    line,
                    ..dim.clone()
                };
                let before = page.cost(&Plate::new(&dim.words()));
                let after = page.cost(&Plate::new(&cand.words()));
                if after > before + 1e-3 {
                    continue;
                }
                if let Some(slot) = items.get_mut(idx) {
                    *slot = Item::Dim(cand);
                }
                if let Some(entry) = bars.get_mut(i) {
                    entry.2 = target;
                }
                moved_any = true;
            }
            if !moved_any {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ink::paper::Item;
    use crate::layout::rules::steer::Side as SteerSide;

    #[test]
    fn outward_steers_vertical_span_touching_top_boundary() {
        let area = Box2 {
            low: P2::new(0.0, 0.0),
            high: P2::new(200.0, 363.0),
        };
        let top_stub = (P2::new(100.0, 335.0), P2::new(100.0, 363.0));
        let interior = (P2::new(100.0, 120.0), P2::new(100.0, 200.0));
        assert_eq!(outward(top_stub, area, (false, false)), Some(SteerSide::Right));
        assert_eq!(outward(interior, area, (false, false)), None);
    }

    #[test]
    fn align_chains_lifts_top_stub_onto_outer_height_line() {
        let area = Box2 {
            low: P2::new(0.0, 0.0),
            high: P2::new(200.0, 363.0),
        };
        let dim = |a: P2, b: P2, x: f64, label: &str| {
            Item::Dim(Dim {
                a,
                b,
                line: P2::new(x, a.y),
                turn: FRAC_PI_2,
                label: label.to_owned(),
                value: (b.y - a.y).abs(),
                bare: false,
                slide: 0.0,
                spot: None,
                layer: None,
            })
        };
        let mut items = vec![
            dim(P2::new(100.0, 335.0), P2::new(100.0, 363.0), 207.0, "56"),
            dim(P2::new(180.0, 150.0), P2::new(180.0, 275.0), 207.0, "250"),
            dim(P2::new(180.0, 0.0), P2::new(180.0, 335.0), 214.0, "670"),
        ];
        align_chains(&mut items, &[], area);
        let xs: Vec<f64> = items
            .iter()
            .filter_map(|item| match item {
                Item::Dim(d) => Some(d.line.x),
                _ => None,
            })
            .collect();
        assert_eq!(xs, vec![214.0, 207.0, 214.0]);
    }
}
