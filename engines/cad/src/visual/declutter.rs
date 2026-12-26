use serde::Serialize;

use super::{box_overlap_dims, item_bounds, reserved_frame_boxes, sheet_inner_box};
use crate::check::audit_m6;
use crate::flat::{Box2, P2, Path2, Stroke};
use crate::paper::{Item, Sheet, turned};

const MAX_PASSES: usize = 8;
const BORDER_PAD_MM: f64 = 2.0;
const BALLOON_GAP_MM: f64 = 2.0;
const PART_SIGN: &str = "ARC_PART";

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct DeclutterReport {
    pub moved_dims: usize,
    pub moved_balloons: usize,
    pub clamped_to_bounds: usize,
    pub remaining_m6_hits: usize,
}

fn clamp_box_into(area: Box2, outer: Box2) -> (P2, bool) {
    let mut dx = 0.0;
    let mut dy = 0.0;
    if area.low.x < outer.low.x {
        dx = outer.low.x - area.low.x;
    } else if area.high.x > outer.high.x {
        dx = outer.high.x - area.high.x;
    }
    if area.low.y < outer.low.y {
        dy = outer.low.y - area.low.y;
    } else if area.high.y > outer.high.y {
        dy = outer.high.y - area.high.y;
    }
    let clamped = dx.abs() > 1e-6 || dy.abs() > 1e-6;
    (P2::new(dx, dy), clamped)
}

fn hits_reserved(area: Box2, reserved: &[(String, Box2)]) -> bool {
    reserved.iter().any(|(_, block)| {
        let (dx, dy) = box_overlap_dims(area, *block);
        dx > 0.25 && dy > 0.25
    })
}

fn shift_dim(item: &mut Item, delta: P2) {
    let Item::Dim(dim) = item else {
        return;
    };
    dim.line = dim.line.shift(delta.x, delta.y);
    if let Some(spot) = dim.spot.as_deref_mut() {
        spot.text = spot.text.map(|p| p.shift(delta.x, delta.y));
        spot.ends = spot
            .ends
            .map(|(a, b)| (a.shift(delta.x, delta.y), b.shift(delta.x, delta.y)));
    }
}

fn try_shift_dim(
    items: &mut [Item],
    idx: usize,
    raw_delta: P2,
    outer: Box2,
    reserved: &[(String, Box2)],
    clamped_out: &mut usize,
) -> bool {
    let Some(before) = items.get(idx).and_then(item_bounds) else {
        return false;
    };
    let shifted = Box2 {
        low: before.low.shift(raw_delta.x, raw_delta.y),
        high: before.high.shift(raw_delta.x, raw_delta.y),
    };
    let (corr, was_clamped) = clamp_box_into(shifted, outer);
    let final_delta = raw_delta.shift(corr.x, corr.y);
    if final_delta.to(P2::default()) < 0.05 {
        return false;
    }
    let final_box = Box2 {
        low: before.low.shift(final_delta.x, final_delta.y),
        high: before.high.shift(final_delta.x, final_delta.y),
    };
    if hits_reserved(final_box, reserved) {
        *clamped_out += 1;
        return false;
    }
    if was_clamped {
        *clamped_out += 1;
    }
    if let Some(item) = items.get_mut(idx) {
        shift_dim(item, final_delta);
        return true;
    }
    false
}

fn dim_info(item: &Item) -> Option<(P2, P2, P2)> {
    let Item::Dim(dim) = item else {
        return None;
    };
    let (a, b) = dim.ends();
    Some((a, b, a.way(b)))
}

fn spread_dims(sheet: &mut Sheet, outer: Box2, reserved: &[(String, Box2)]) -> (usize, usize) {
    let min_gap = (sheet.text * 2.0).max(5.0);
    let mut moved_flags = vec![false; sheet.items.len()];
    let mut clamped = 0_usize;

    for _pass in 0..MAX_PASSES {
        let mut any_move = false;
        let dims: Vec<(usize, P2, P2, P2)> = sheet
            .items
            .iter()
            .enumerate()
            .filter_map(|(idx, item)| {
                let (a, b, way) = dim_info(item)?;
                Some((idx, a, b, way))
            })
            .collect();

        for i in 0..dims.len() {
            let Some(&(idx_a, a1, b1, way)) = dims.get(i) else {
                continue;
            };
            let normal = way.left();
            let len_a = a1.to(b1);
            for &(idx_b, a2, b2, way_b) in dims.iter().skip(i + 1) {
                if way.dot(way_b).abs() < 1.0 - 1e-4 {
                    continue;
                }
                let rel = P2::new(a2.x - a1.x, a2.y - a1.y);
                let s = rel.dot(way);
                let t = P2::new(b2.x - a1.x, b2.y - a1.y).dot(way);
                let shared = s.max(t).min(len_a) - s.min(t).max(0.0);
                if shared <= 0.2 {
                    continue;
                }
                let signed_gap = rel.dot(normal);
                let gap = signed_gap.abs();
                if gap >= min_gap - 0.05 {
                    continue;
                }
                let push = min_gap - gap;
                let dir = if signed_gap >= 0.0 {
                    normal
                } else {
                    P2::new(-normal.x, -normal.y)
                };
                let delta = P2::new(dir.x * push, dir.y * push);
                if try_shift_dim(
                    &mut sheet.items,
                    idx_b,
                    delta,
                    outer,
                    reserved,
                    &mut clamped,
                ) {
                    if let Some(flag) = moved_flags.get_mut(idx_b) {
                        *flag = true;
                    }
                    any_move = true;
                } else {
                    let opp = P2::new(-dir.x * push, -dir.y * push);
                    if try_shift_dim(&mut sheet.items, idx_a, opp, outer, reserved, &mut clamped) {
                        if let Some(flag) = moved_flags.get_mut(idx_a) {
                            *flag = true;
                        }
                        any_move = true;
                    }
                }
            }
        }
        if !any_move {
            break;
        }
    }
    let moved_dims = moved_flags.into_iter().filter(|m| *m).count();
    (moved_dims, clamped)
}

#[derive(Clone, Copy)]
struct BalloonInfo {
    idx: usize,
    center: P2,
    radius: f64,
}

fn balloon_info(idx: usize, item: &Item) -> Option<BalloonInfo> {
    let Item::Sign(sign) = item else {
        return None;
    };
    if sign.name != PART_SIGN {
        return None;
    }
    for part in &sign.parts {
        if let Item::Stroke(Stroke {
            path:
                Path2::Arc {
                    center,
                    radius,
                    sweep,
                    ..
                },
            ..
        }) = turned(part, sign.turn, sign.at)
            && (sweep.abs() - std::f64::consts::TAU).abs() < 1e-2
        {
            return Some(BalloonInfo {
                idx,
                center,
                radius: radius.abs().max(2.0),
            });
        }
    }
    Some(BalloonInfo {
        idx,
        center: sign.at,
        radius: 4.0,
    })
}

fn shift_balloon(item: &mut Item, delta: P2) {
    let Item::Sign(sign) = item else {
        return;
    };
    sign.at = sign.at.shift(delta.x, delta.y);
    for lead in &mut sign.leads {
        if lead.points.len() >= 2
            && let Some(last) = lead.points.last_mut()
        {
            *last = last.shift(delta.x, delta.y);
        }
    }
}

fn try_shift_balloon(
    items: &mut [Item],
    info: BalloonInfo,
    raw_delta: P2,
    outer: Box2,
    reserved: &[(String, Box2)],
    clamped_out: &mut usize,
) -> bool {
    let target = info.center.shift(raw_delta.x, raw_delta.y);
    let r = info.radius;
    let cx = target
        .x
        .clamp(outer.low.x + r, (outer.high.x - r).max(outer.low.x + r));
    let cy = target
        .y
        .clamp(outer.low.y + r, (outer.high.y - r).max(outer.low.y + r));
    let was_clamped = (cx - target.x).abs() > 1e-6 || (cy - target.y).abs() > 1e-6;
    let final_delta = P2::new(cx - info.center.x, cy - info.center.y);
    if final_delta.to(P2::default()) < 0.05 {
        if was_clamped {
            *clamped_out += 1;
        }
        return false;
    }
    let after_box = Box2 {
        low: P2::new(cx - r, cy - r),
        high: P2::new(cx + r, cy + r),
    };
    if hits_reserved(after_box, reserved) {
        *clamped_out += 1;
        return false;
    }
    if was_clamped {
        *clamped_out += 1;
    }
    if let Some(item) = items.get_mut(info.idx) {
        shift_balloon(item, final_delta);
        return true;
    }
    false
}

fn rail_direction(a: BalloonInfo, b: BalloonInfo) -> P2 {
    let dx = b.center.x - a.center.x;
    let dy = b.center.y - a.center.y;
    if dx.abs() < 1e-3 && dy.abs() < 1e-3 {
        return P2::new(1.0, 0.0);
    }
    if dx.abs() >= dy.abs() * 2.0 {
        P2::new(if dx >= 0.0 { 1.0 } else { -1.0 }, 0.0)
    } else if dy.abs() >= dx.abs() * 2.0 {
        P2::new(0.0, if dy >= 0.0 { 1.0 } else { -1.0 })
    } else {
        a.center.way(b.center)
    }
}

fn spread_balloons(sheet: &mut Sheet, outer: Box2, reserved: &[(String, Box2)]) -> (usize, usize) {
    let mut moved_flags = vec![false; sheet.items.len()];
    let mut clamped = 0_usize;

    for _pass in 0..MAX_PASSES {
        let mut any_move = false;
        let balloons: Vec<BalloonInfo> = sheet
            .items
            .iter()
            .enumerate()
            .filter_map(|(idx, item)| balloon_info(idx, item))
            .collect();

        for i in 0..balloons.len() {
            let Some(&ba) = balloons.get(i) else {
                continue;
            };
            for &bb in balloons.iter().skip(i + 1) {
                let min_dist = ba.radius + bb.radius + BALLOON_GAP_MM;
                let dist = ba.center.to(bb.center);
                if dist >= min_dist - 0.05 {
                    continue;
                }
                let dir = rail_direction(ba, bb);
                let half = (min_dist - dist) * 0.5 + 0.1;
                let delta_b = P2::new(dir.x * half, dir.y * half);
                let delta_a = P2::new(-dir.x * half, -dir.y * half);
                if try_shift_balloon(&mut sheet.items, bb, delta_b, outer, reserved, &mut clamped) {
                    if let Some(flag) = moved_flags.get_mut(bb.idx) {
                        *flag = true;
                    }
                    any_move = true;
                }
                if try_shift_balloon(&mut sheet.items, ba, delta_a, outer, reserved, &mut clamped) {
                    if let Some(flag) = moved_flags.get_mut(ba.idx) {
                        *flag = true;
                    }
                    any_move = true;
                }
            }
        }
        if !any_move {
            break;
        }
    }
    let moved_balloons = moved_flags.into_iter().filter(|m| *m).count();
    (moved_balloons, clamped)
}

pub fn declutter(sheet: &mut Sheet) -> DeclutterReport {
    let raw_outer = sheet_inner_box(sheet);
    let mid_x = f64::midpoint(raw_outer.low.x, raw_outer.high.x);
    let mid_y = f64::midpoint(raw_outer.low.y, raw_outer.high.y);
    let outer = Box2 {
        low: P2::new(
            (raw_outer.low.x + BORDER_PAD_MM).min(mid_x),
            (raw_outer.low.y + BORDER_PAD_MM).min(mid_y),
        ),
        high: P2::new(
            (raw_outer.high.x - BORDER_PAD_MM).max(mid_x),
            (raw_outer.high.y - BORDER_PAD_MM).max(mid_y),
        ),
    };
    let reserved = reserved_frame_boxes(sheet);
    let (moved_dims, clamped_dims) = spread_dims(sheet, outer, &reserved);
    let (moved_balloons, clamped_balloons) = spread_balloons(sheet, outer, &reserved);
    let remaining_m6_hits = audit_m6(sheet).total();
    DeclutterReport {
        moved_dims,
        moved_balloons,
        clamped_to_bounds: clamped_dims + clamped_balloons,
        remaining_m6_hits,
    }
}
