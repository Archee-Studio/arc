use std::collections::BTreeMap;

pub(crate) use crate::ink::flat::{Box2, P2};
pub(crate) use crate::ink::paper::Drawing;
pub(crate) use crate::layout::rules::standard::Margins;

use crate::layout::plan::{BOM_GAP, Cell, Fold, NEAR, OUTER_PAD, STEP};
pub(crate) use crate::project::view::side::{Block, Span};

pub(crate) fn origins(cells: &[(i32, f64, f64)], gap: f64) -> (Vec<(i32, f64)>, f64) {
    let mut keys: Vec<i32> = cells.iter().map(|cell| cell.0).collect();
    keys.sort_unstable();
    keys.dedup();
    let mut out = Vec::new();
    let mut at = 0.0;
    for wanted in keys {
        let group = cells.iter().filter(|cell| cell.0 == wanted);
        let (low, high) = group.fold((f64::MAX, f64::MIN), |(low, high), &(_, a, b)| {
            (low.min(a), high.max(b))
        });
        out.push((wanted, at - low));
        at += high - low + gap;
    }
    (out, at - gap)
}

fn overlap(a: Box2, b: Box2) -> f64 {
    let dx = (a.high.x.min(b.high.x) - a.low.x.max(b.low.x)).max(0.0);
    let dy = (a.high.y.min(b.high.y) - a.low.y.max(b.low.y)).max(0.0);
    dx * dy
}

pub(crate) fn within(area: Box2, (wide, high): (f64, f64), margins: Margins) -> bool {
    area.low.x >= margins.left - 1e-6
        && area.low.y >= margins.bottom - 1e-6
        && area.high.x <= wide - margins.right + 1e-6
        && area.high.y <= high - margins.top + 1e-6
}

pub(crate) fn apart(blocks: &[Block]) -> bool {
    blocks.iter().enumerate().all(|(index, a)| {
        blocks
            .iter()
            .skip(index + 1)
            .all(|b| overlap(a.area, b.area) <= 1e-6)
    })
}

pub(crate) fn collide(areas: &[Box2], blocks: &[Block], by: P2) -> f64 {
    areas
        .iter()
        .map(|area| {
            let moved = Box2 {
                low: area.low.shift(by.x, by.y),
                high: area.high.shift(by.x, by.y),
            };
            blocks
                .iter()
                .map(|block| overlap(moved, block.area))
                .sum::<f64>()
        })
        .sum()
}

fn clear_pad(a: Box2, b: Box2, pad: f64) -> bool {
    a.high.x + pad <= b.low.x
        || b.high.x + pad <= a.low.x
        || a.high.y + pad <= b.low.y
        || b.high.y + pad <= a.low.y
}

fn pad_for(block: &Block) -> f64 {
    if block.span == Span::Bom {
        BOM_GAP
    } else {
        NEAR
    }
}

fn bom_collide(areas: &[Box2], blocks: &[Block], by: P2) -> f64 {
    areas
        .iter()
        .map(|area| {
            let moved = Box2 {
                low: area.low.shift(by.x, by.y),
                high: area.high.shift(by.x, by.y),
            };
            blocks
                .iter()
                .filter(|block| block.span == Span::Bom)
                .map(|block| {
                    let expanded = Box2 {
                        low: block.area.low.shift(-BOM_GAP, -BOM_GAP),
                        high: block.area.high.shift(BOM_GAP, BOM_GAP),
                    };
                    overlap(moved, expanded)
                })
                .sum::<f64>()
        })
        .sum()
}

pub(crate) fn spot(
    areas: &[Box2],
    blocks: &[Block],
    paper: (f64, f64),
    margins: Margins,
) -> (P2, bool, f64) {
    let (by, ok, loss, bom_ok) = spot_with(areas, blocks, paper, margins, OUTER_PAD);
    if ok && bom_ok {
        return (by, ok, loss);
    }
    let (by, ok, loss, _) = spot_with(areas, blocks, paper, margins, NEAR);
    (by, ok, loss)
}

fn spot_with(
    areas: &[Box2],
    blocks: &[Block],
    (wide, high): (f64, f64),
    margins: Margins,
    pad: f64,
) -> (P2, bool, f64, bool) {
    let Some(all) = areas.iter().copied().reduce(Box2::joined) else {
        return (P2::new(margins.left, margins.bottom), true, 0.0, true);
    };
    let low = P2::new(
        margins.left + pad - all.low.x,
        margins.bottom + pad - all.low.y,
    );
    let top = P2::new(
        wide - margins.right - pad - all.high.x,
        high - margins.top - pad - all.high.y,
    );
    let padded = top.x >= low.x && top.y >= low.y;
    let (low, top) = if padded {
        (low, top)
    } else {
        let loose_low = P2::new(margins.left - all.low.x, margins.bottom - all.low.y);
        let loose_top = P2::new(
            wide - margins.right - all.high.x,
            high - margins.top - all.high.y,
        );
        let clamp_axis = |lo: f64, hi: f64| {
            if hi >= lo {
                (lo, hi)
            } else {
                let mid = f64::midpoint(lo, hi);
                (mid, mid)
            }
        };
        let (x0, x1) = clamp_axis(loose_low.x, loose_top.x);
        let (y0, y1) = clamp_axis(loose_low.y, loose_top.y);
        (P2::new(x0, y0), P2::new(x1, y1))
    };
    let middle = P2::new(f64::midpoint(low.x, top.x), f64::midpoint(low.y, top.y));
    let steps = |from: f64, to: f64, center: f64| {
        let span = to - from;
        if !(from.is_finite() && to.is_finite() && span.is_finite()) || span <= 1e-9 {
            return vec![center];
        }
        let mut out = vec![center, from, to];
        let mut by = STEP;
        while by <= span / 2.0 {
            out.extend([center - by, center + by]);
            by += STEP;
        }
        out
    };
    let ups = steps(low.y, top.y, middle.y);
    let free_bom = |by: P2| {
        areas.iter().all(|area| {
            let area = Box2 {
                low: area.low.shift(by.x, by.y),
                high: area.high.shift(by.x, by.y),
            };
            blocks
                .iter()
                .all(|block| clear_pad(area, block.area, pad_for(block)))
        })
    };
    let free = |by: P2| {
        areas.iter().all(|area| {
            let area = Box2 {
                low: area.low.shift(by.x, by.y),
                high: area.high.shift(by.x, by.y),
            };
            blocks.iter().all(|block| clear_pad(area, block.area, NEAR))
        })
    };
    let mut best_bom: Option<(P2, f64)> = None;
    let mut best_free: Option<(P2, f64)> = None;
    let mut best_any: Option<(P2, f64, f64, f64)> = None;
    for x in steps(low.x, top.x, middle.x) {
        for &y in &ups {
            let by = P2::new(x, y);
            let dist = by.to(middle);
            if padded && free_bom(by) {
                if best_bom.is_none_or(|(_, best)| dist < best) {
                    best_bom = Some((by, dist));
                }
            } else if padded && best_bom.is_none() && free(by) {
                if best_free.is_none_or(|(_, best)| dist < best) {
                    best_free = Some((by, dist));
                }
            } else if best_bom.is_none() && best_free.is_none() {
                let bom_loss = bom_collide(areas, blocks, by);
                let loss = collide(areas, blocks, by);
                let better = best_any.is_none_or(|(_, best_bom_loss, best_loss, best_dist)| {
                    bom_loss < best_bom_loss - 1e-9
                        || ((bom_loss - best_bom_loss).abs() <= 1e-9
                            && (loss < best_loss - 1e-9
                                || ((loss - best_loss).abs() <= 1e-9 && dist < best_dist)))
                });
                if better {
                    best_any = Some((by, bom_loss, loss, dist));
                }
            }
        }
    }
    if let Some((by, _)) = best_bom {
        (by, true, 0.0, true)
    } else if let Some((by, _)) = best_free {
        (by, true, 0.0, false)
    } else {
        let (by, bom_loss, loss, _) = best_any.unwrap_or((middle, 0.0, 0.0, 0.0));
        (by, false, bom_loss + loss, false)
    }
}

const ROOM: f64 = 6.0;
const EASY: f64 = 14.0;

fn shifted(area: Box2, by: P2) -> Box2 {
    Box2 {
        low: area.low.shift(by.x, by.y),
        high: area.high.shift(by.x, by.y),
    }
}

pub(crate) fn corners(areas: &[Box2], blocks: &[Block], room: Box2, found: P2) -> Vec<P2> {
    let Some(all) = areas.iter().copied().reduce(Box2::joined) else {
        return vec![found];
    };
    let xs = [
        room.low.x + EASY - all.low.x,
        room.high.x - EASY - all.high.x,
    ];
    let ys = [
        room.high.y - EASY - all.high.y,
        room.low.y + EASY - all.low.y,
    ];
    let mut out: Vec<P2> = Vec::new();
    out.extend(
        ys.into_iter()
            .flat_map(|y| xs.map(|x| P2::new(x, y)))
            .filter(|by| {
                let own = shifted(all, *by);
                own.low.x >= room.low.x
                    && own.low.y >= room.low.y
                    && own.high.x <= room.high.x
                    && own.high.y <= room.high.y
                    && areas.iter().all(|area| {
                        let area = shifted(*area, *by);
                        blocks
                            .iter()
                            .all(|block| clear_pad(area, block.area, pad_for(block)))
                    })
            }),
    );
    out.push(found);
    out
}

fn gap(a: Box2, b: Box2) -> f64 {
    let dx = (b.low.x - a.high.x).max(a.low.x - b.high.x);
    let dy = (b.low.y - a.high.y).max(a.low.y - b.high.y);
    dx.max(dy)
}

pub(crate) fn float(area: Box2, taken: &[Box2], room: Box2) -> Option<P2> {
    let (low, high) = (
        P2::new(
            room.low.x + ROOM - area.low.x,
            room.low.y + ROOM - area.low.y,
        ),
        P2::new(
            room.high.x - ROOM - area.high.x,
            room.high.y - ROOM - area.high.y,
        ),
    );
    let mut best: Option<(P2, f64)> = None;
    let mut y = high.y;
    while y >= low.y {
        let mut x = high.x;
        while x >= low.x {
            let by = P2::new(x, y);
            let own = shifted(area, by);
            let near = taken
                .iter()
                .map(|other| gap(own, *other))
                .fold(EASY, f64::min);
            if near >= ROOM && best.is_none_or(|(_, known)| near > known + 1e-9) {
                best = Some((by, near));
            }
            x -= STEP;
        }
        y -= STEP;
    }
    best.map(|(by, _)| by)
}

fn drawing<'d, 'n>(out: &'d mut BTreeMap<&'n str, Drawing>, name: &'n str) -> &'d mut Drawing {
    out.entry(name).or_insert_with(|| Drawing {
        part: name.to_owned(),
        paths: Vec::new(),
        axes: Vec::new(),
        faces: Vec::new(),
        layer: None,
        cast: false,
    })
}

pub(crate) fn drawings(cell: &Cell, by: P2) -> Vec<Drawing> {
    let mut out: BTreeMap<&str, Drawing> = BTreeMap::new();
    for (name, path) in &cell.parts {
        drawing(&mut out, name).paths.push(path.moved(1.0, 0.0, by));
    }
    for (name, path) in &cell.axes {
        drawing(&mut out, name).axes.push(path.moved(1.0, 0.0, by));
    }
    for (name, at) in &cell.faces {
        drawing(&mut out, name).faces.push(at.shift(by.x, by.y));
    }
    out.into_values().collect()
}

fn moved(area: Box2, by: P2) -> Box2 {
    Box2 {
        low: area.low.shift(by.x, by.y),
        high: area.high.shift(by.x, by.y),
    }
}

pub(crate) fn folded(
    cells: &[Cell],
    places: &mut [P2],
    (wide, high, gap): (f64, f64, f64),
) -> (f64, f64) {
    let along = |cell: &Cell| match cell.fold {
        Some(Fold::Along(host, way)) => Some((host, way)),
        _ => None,
    };
    let mut taken: Vec<Box2> = Vec::new();
    for (cell, by) in cells.iter().zip(places.iter()) {
        if along(cell).is_none() {
            taken.push(moved(cell.area, *by));
        }
    }
    if taken.len() == cells.len() {
        return (wide, high);
    }
    for (index, cell) in cells.iter().enumerate() {
        let Some((host, way)) = along(cell) else {
            continue;
        };
        let Some(from) = places.get(host).copied() else {
            continue;
        };
        let free = |by: P2| {
            let own = moved(cell.area, by);
            let own = Box2 {
                low: own.low.shift(-gap, -gap),
                high: own.high.shift(gap, gap),
            };
            taken.iter().all(|other| overlap(own, *other) <= 1e-6)
        };
        let far = 2.0 * (wide + high + cell.area.high.x - cell.area.low.x);
        let mut run = 0.0;
        while run < far && !free(from.along(way, run)) {
            run += 1.0;
        }
        let by = from.along(way, run);
        taken.push(moved(cell.area, by));
        if let Some(place) = places.get_mut(index) {
            *place = by;
        }
    }
    let Some(all) = taken.into_iter().reduce(Box2::joined) else {
        return (wide, high);
    };
    for place in places.iter_mut() {
        *place = place.shift(-all.low.x, -all.low.y);
    }
    (all.high.x - all.low.x, all.high.y - all.low.y)
}
