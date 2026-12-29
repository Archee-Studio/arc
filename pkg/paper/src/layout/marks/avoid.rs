mod compact;
mod cross;

pub(crate) use crate::layout::marks::avoid::compact::compact;
use crate::layout::marks::avoid::cross::{OutlineIndex, Scratch};

pub(crate) use crate::layout::check::clash::{Page, Plate, Rule};
pub(crate) use crate::ink::flat::{Box2, Ink, P2};
pub(crate) use crate::ink::norm::ROW_LEAST;
pub(crate) use crate::ink::paper::{ARROW, Dim, Item, TEXT, wide};
use crate::layout::marks::lane::Side;
use crate::layout::marks::place::{LOCAL, inside, only_side, outer_span};

type Move = (usize, P2, f64, f64);

const NEAR: f64 = ROW_LEAST - 0.01;
const OUTLINE_OVER: f64 = 10.0;
const HATCH_OVER: f64 = 60.0;
const AROUND: f64 = 0.4;
const LOCAL_ROWS: u32 = 4;
const FAR_SHARE: f64 = 0.35;
const FAR_FLOOR: f64 = 80.0;
const FAR_JUMP: f64 = 60.0;
const OPPOSITE_JUMP: f64 = 120.0;
const ESCAPE_JUMP: f64 = 15.0;
const ANCHOR_EPS_MM: f64 = 0.5;
const DIM_CROSS_OUTLINE: f64 = 40.0;
const EXT_CROSS_OUTLINE: f64 = 10.0;
const DIM_CROSS_HATCH: f64 = 15.0;
const EXT_CROSS_HATCH: f64 = 4.0;
const MIN_EXT_LEN: f64 = 1.0;
const LONG_EXT_TRAVEL: f64 = 40.0;
const LONG_EXT_CROSS: f64 = 35.0;
const LONG_EXT_CROSS_RATE: f64 = 0.5;

#[derive(Clone, Copy)]
enum Escape {
    SameSide,
    AnySide,
    Fallback,
}

const LINE_OUTLINE_GAP: f64 = 2.0;
const LINE_ON_OUTLINE: f64 = 16.0;
const LINE_OVERLAP_MIN: f64 = 1.0;

const PLACES: [f64; 11] = [
    0.5, 0.35, 0.65, 0.2, 0.8, 0.28, 0.72, 0.12, 0.88, 0.06, 0.94,
];
const SLIDES: [f64; 9] = [0.0, 0.5, -0.5, 0.25, -0.25, 0.75, -0.75, 1.0, -1.0];

pub(crate) fn choices(dim: &Dim, way: Option<(P2, f64, f64)>) -> Vec<Dim> {
    let (p, q) = dim.ends();
    let width = wide(&dim.label, TEXT);
    let room = (p.to(q) - width) / 2.0 - 3.5;
    let mut slides = vec![0.0];
    if room > 0.0 {
        slides.extend(SLIDES.iter().skip(1).map(|part| part * room));
        if dim.bare {
            let clear = (width / 2.0 + 1.5).min(room);
            slides.extend([clear, -clear, 0.01]);
            let least = 2.0f64.mul_add(ARROW, f64::midpoint(p.to(q), width));
            slides.extend([
                least + 1.0,
                -(least + 1.0),
                least + 5.0,
                -(least + 5.0),
                least + 10.0,
                -(least + 10.0),
            ]);
        }
    } else if dim.bare {
        if p.to(q) < width + 1.0 {
            slides.extend([-0.01, 4.0, -4.0, 9.0, -9.0, 15.0, -15.0]);
        } else {
            let least = 2.0f64.mul_add(ARROW, f64::midpoint(p.to(q), width));
            slides.extend([
                least + 1.0,
                -(least + 1.0),
                least + 5.0,
                -(least + 5.0),
                least + 10.0,
                -(least + 10.0),
            ]);
        }
    } else if p.to(q) < width + 1.0 {
        slides.push(-0.01);
    }
    let mut spots = vec![P2::default()];
    if let Some((way, now, long)) = way {
        spots.extend(
            PLACES
                .iter()
                .map(|part| P2::default().along(way, part.mul_add(long, -now))),
        );
    }
    spots
        .iter()
        .flat_map(|by| {
            slides.iter().map(|slide| {
                let go = |p: P2| p.shift(by.x, by.y);
                Dim {
                    a: go(dim.a),
                    b: go(dim.b),
                    line: go(dim.line),
                    slide: *slide,
                    ..dim.clone()
                }
            })
        })
        .collect()
}

fn travel_cost(dist: f64) -> f64 {
    let excess = (dist - LONG_EXT_TRAVEL).max(0.0);
    (excess / 20.0).mul_add(excess / 20.0 * 4.0, dist / 10.0 + excess * 0.5)
}

fn is_diameter(dim: &Dim) -> bool {
    dim.label.contains('\u{2300}')
}

fn max_ext(dim: &Dim) -> f64 {
    let (p, q) = dim.ends();
    dim.a.to(p).max(dim.b.to(q))
}

fn push_row(out: &mut Vec<(f64, Dim)>, dim: &Dim, line: P2, base: f64) {
    let moved = Dim {
        line,
        bare: false,
        ..dim.clone()
    };
    for found in choices(&moved, None) {
        let slid = if found.slide.abs() > 1e-9 { 0.3 } else { 0.0 };
        out.push((base + slid, found));
    }
    let (p, q) = moved.ends();
    let width = wide(&moved.label, TEXT);
    if p.to(q) >= width + 1.0 {
        let least = 2.0f64.mul_add(ARROW, f64::midpoint(p.to(q), width));
        for side in [1.0, -1.0] {
            for extra in [1.0, 5.0] {
                out.push((
                    base + 1.2 + extra / 10.0,
                    Dim {
                        slide: side * (least + extra),
                        ..moved.clone()
                    },
                ));
            }
        }
    }
}

fn rows(dim: &Dim, (area, pitch): (Box2, f64), escape: Escape) -> Vec<(f64, Dim)> {
    let way = P2::new(dim.turn.cos(), dim.turn.sin());
    let upright = way.x.abs() < 1e-6;
    if dim.spot.is_some() || (!upright && way.y.abs() > 1e-6) {
        return Vec::new();
    }
    let (low, high, now) = if upright {
        (area.low.x, area.high.x, dim.line.x)
    } else {
        (area.low.y, area.high.y, dim.line.y)
    };
    let beyond = now > f64::midpoint(low, high);
    let anchor = if upright {
        f64::midpoint(dim.a.x, dim.b.x)
    } else {
        f64::midpoint(dim.a.y, dim.b.y)
    };
    let ends = if upright {
        (P2::new(anchor, dim.a.y), P2::new(anchor, dim.b.y))
    } else {
        (P2::new(dim.a.x, anchor), P2::new(dim.b.x, anchor))
    };
    let around = Box2 {
        low: P2::new(dim.a.x.min(dim.b.x), dim.a.y.min(dim.b.y)),
        high: P2::new(dim.a.x.max(dim.b.x), dim.a.y.max(dim.b.y)),
    };
    let outer = outer_span(ends, area);
    let only = only_side(around, area, ends, ROW_LEAST);
    let compact_interior = !outer && anchor - low > LOCAL && high - anchor > LOCAL;
    let far_limit = (FAR_SHARE * (high - low)).max(FAR_FLOOR);
    let moved = if dim.bare { 6.0 } else { 0.0 };
    let at = |level: f64| {
        if upright {
            P2::new(level, dim.line.y)
        } else {
            P2::new(dim.line.x, level)
        }
    };
    let mut out = Vec::new();
    if compact_interior && !matches!(escape, Escape::Fallback) {
        for row in 0..LOCAL_ROWS {
            let deep = f64::from(row + 1) * pitch;
            for (far, level) in [(false, anchor - deep), (true, anchor + deep)] {
                if level <= low + 1.0 || level >= high - 1.0 {
                    continue;
                }
                let flip = if dim.bare || far == (now > anchor) {
                    0.0
                } else {
                    0.5
                };
                let travel = travel_cost((level - anchor).abs());
                let base = 0.2f64.mul_add(f64::from(row), flip + moved + travel);
                push_row(&mut out, dim, at(level), base);
            }
        }
    }
    for row in 0..16 {
        let deep = f64::from(row + 1) * pitch;
        for (far, level) in [(false, low - deep), (true, high + deep)] {
            let allowed = match only {
                Some(Side::Below | Side::Before) => !far,
                Some(Side::Above | Side::Beside) => far,
                None => true,
            };
            let edge_gap = if far { high - anchor } else { anchor - low };
            if matches!(escape, Escape::Fallback) && allowed {
                continue;
            }
            if !allowed && (matches!(escape, Escape::SameSide) || edge_gap > far_limit) {
                continue;
            }
            let flip = if far == beyond { 0.5 } else { 2.0 };
            let dist = (level - anchor).abs();
            let jump = if !allowed {
                if matches!(escape, Escape::Fallback) || dist < 1.5 * pitch {
                    ESCAPE_JUMP
                } else {
                    OPPOSITE_JUMP
                }
            } else if compact_interior && edge_gap > far_limit {
                FAR_JUMP
            } else {
                0.0
            };
            let travel = travel_cost(dist);
            let base = 0.2f64.mul_add(f64::from(row), flip + moved + travel + jump);
            push_row(&mut out, dim, at(level), base);
        }
    }
    out
}

const FARTHER: [f64; 9] = [1.0, 3.0, 6.0, 10.0, 15.0, 22.0, 30.0, 42.0, 56.0];

pub(crate) fn shifts(dim: &Dim, room: (Box2, f64)) -> Vec<(f64, Dim)> {
    let moved = |by: f64| {
        let mut own = dim.clone();
        if let Some(spot) = &mut own.spot {
            let words = dim.words();
            let way = P2::new(words.turn.cos(), words.turn.sin());
            let middle = words.at.along(way.left(), words.height / 2.0);
            spot.text = Some(middle.along(way, by));
        } else {
            own.slide = by;
        }
        own
    };
    if dim.bare && dim.spot.is_some() {
        return Vec::new();
    }
    if dim.spot.is_some() {
        let each = (1..=20_u32).flat_map(|step| [2.0, -2.0].map(|by| by * f64::from(step)));
        return each.map(|by| (by.abs(), moved(by))).collect();
    }
    let mut out: Vec<(f64, Dim)> = choices(dim, None)
        .into_iter()
        .map(|own| (own.slide.abs() / 4.0, own))
        .collect();
    let (p, q) = dim.ends();
    let width = wide(&dim.label, TEXT);
    let least = if p.to(q) < width + 1.0 {
        0.0
    } else {
        2.0f64.mul_add(ARROW, f64::midpoint(p.to(q), width))
    };
    let slot_dim = !dim.bare
        && dim.turn.sin().abs() < 1e-6
        && crate::layout::marks::place::slot::is_slot_fit(&dim.label);
    let far = FARTHER
        .into_iter()
        .filter(move |by| !slot_dim || *by <= 10.0)
        .flat_map(|by| [by, -by]);
    out.extend(far.map(|by| (by.abs() / 2.0, moved(by + least * by.signum()))));
    out.extend(
        rows(dim, room, Escape::AnySide)
            .into_iter()
            .map(|(far, own)| (4.0 * far, own)),
    );
    out
}

pub(crate) fn tight(dim: &Dim, dims: &[Dim]) -> f64 {
    let way = P2::new(dim.turn.cos(), dim.turn.sin());
    let reach = |dim: &Dim| {
        let (p, q) = dim.ends();
        let words = Plate::new(&dim.words()).reach(way);
        let ends = (p.dot(way), q.dot(way));
        (
            ends.0.min(ends.1).min(words.0),
            ends.0.max(ends.1).max(words.1),
        )
    };
    let own = reach(dim);
    let near = dims.iter().filter(|other| {
        let level = (other.turn - dim.turn).sin().abs() < 1e-6;
        let gap = (other.line.dot(way.left()) - dim.line.dot(way.left())).abs();
        let theirs = reach(other);
        level && gap < NEAR && own.0 < theirs.1 - 0.2 && theirs.0 < own.1 - 0.2
    });
    near.fold(0.0, |sum, _| sum + 9.0)
}

fn line_outline_cost(dim: &Dim, index: &OutlineIndex, scratch: &mut Scratch) -> f64 {
    if !dim.bare {
        return 0.0;
    }
    let (p, q) = dim.ends();
    let len = p.to(q);
    if len < LINE_OVERLAP_MIN {
        return 0.0;
    }
    let way = p.way(q);
    let norm = way.left();
    let ref_n = p.dot(norm);
    let ref_t = p.dot(way);
    let mut worst = 0.0_f64;
    let query = Box2::spanned(p, q).padded(LINE_OUTLINE_GAP);
    index.query_box(query, scratch, |rule| {
        if rule.ink != Ink::Outline || rule.a.to(rule.b) < LINE_OVERLAP_MIN {
            return false;
        }
        let rway = rule.a.way(rule.b);
        if way.x.mul_add(rway.y, -(way.y * rway.x)).abs() > 0.02 {
            return false;
        }
        let gap = (rule.a.dot(norm) - ref_n)
            .abs()
            .min((rule.b.dot(norm) - ref_n).abs());
        if gap >= LINE_OUTLINE_GAP {
            return false;
        }
        let t0 = rule.a.dot(way) - ref_t;
        let t1 = rule.b.dot(way) - ref_t;
        if t0.max(t1).min(len) - t0.min(t1).max(0.0) > LINE_OVERLAP_MIN {
            worst = worst.max(LINE_ON_OUTLINE.mul_add(1.0 - gap / LINE_OUTLINE_GAP, 4.0));
        }
        false
    });
    worst
}

fn crossing_cost(
    dim: &Dim,
    index: &OutlineIndex,
    scratch: &mut Scratch,
    mut acc: f64,
    limit: f64,
) -> f64 {
    let (p, q) = dim.ends();
    let dim_len = p.to(q);
    if dim_len >= LINE_OVERLAP_MIN {
        let eps = (ANCHOR_EPS_MM / dim_len).min(0.49);
        index.crossings_dda(p, q, eps, eps, scratch, |ink| {
            acc += match ink {
                Ink::Outline => DIM_CROSS_OUTLINE,
                Ink::Hatch => DIM_CROSS_HATCH,
                _ => 0.0,
            };
            acc >= limit
        });
        if acc >= limit {
            return acc;
        }
    }
    if !dim.bare {
        for (anchor, tip) in [(dim.a, p), (dim.b, q)] {
            let ext_len = anchor.to(tip);
            if ext_len <= MIN_EXT_LEN {
                continue;
            }
            if ext_len > LONG_EXT_CROSS {
                acc += (ext_len - LONG_EXT_CROSS) * LONG_EXT_CROSS_RATE;
                if acc >= limit {
                    return acc;
                }
            }
            let eps = (ANCHOR_EPS_MM / ext_len).min(0.49);
            index.crossings_dda(anchor, tip, eps, eps, scratch, |ink| {
                acc += match ink {
                    Ink::Outline => EXT_CROSS_OUTLINE,
                    Ink::Hatch => EXT_CROSS_HATCH,
                    _ => 0.0,
                };
                acc >= limit
            });
            if acc >= limit {
                return acc;
            }
        }
    }
    acc
}

struct RestCtx<'a> {
    dims: &'a [Dim],
    page: Page,
}

impl<'a> RestCtx<'a> {
    fn build(dims: &'a [Dim]) -> Self {
        let mut page = Page::default();
        for other in dims {
            page.plates.push(Plate::new(&other.words()));
            for (a, b) in other.lines() {
                page.rules.push(Rule {
                    a,
                    b,
                    ink: Ink::Dim,
                });
            }
        }
        Self { dims, page }
    }
}

fn cost_bounded(
    dim: &Dim,
    page: &Page,
    index: &OutlineIndex,
    rest: &RestCtx<'_>,
    scratch: &mut Scratch,
    limit: f64,
) -> f64 {
    let plate = Plate::new(&dim.words());
    let mut own = page.cost(&plate);
    if own >= limit {
        return own;
    }
    own += tight(dim, rest.dims);
    if own >= limit {
        return own;
    }
    own += line_outline_cost(dim, index, scratch);
    if own >= limit {
        return own;
    }
    own = crossing_cost(dim, index, scratch, own, limit);
    if own >= limit {
        return own;
    }
    let plate_box = plate.bounds().padded(OutlineIndex::plate_pad(AROUND));
    index.query_box(plate_box, scratch, |rule| {
        if matches!(rule.ink, Ink::Outline | Ink::Hatch) && plate.span(rule, -AROUND).is_some() {
            own += match rule.ink {
                Ink::Outline => OUTLINE_OVER,
                Ink::Hatch => HATCH_OVER,
                _ => 0.0,
            };
        }
        own >= limit
    });
    if own >= limit {
        return own;
    }
    let mine: Vec<Rule> = dim
        .lines()
        .into_iter()
        .map(|(a, b)| Rule {
            a,
            b,
            ink: Ink::Dim,
        })
        .collect();
    own += rest.page.rules_cost(&mine, limit - own);
    if own >= limit {
        return own;
    }
    own + rest.page.cost(&plate)
}

fn hits_hatch_or_outline(
    dim: &Dim,
    page: &Page,
    index: &OutlineIndex,
    scratch: &mut Scratch,
) -> bool {
    let plate = Plate::new(&dim.words());
    if page.plate_hatched(&plate) {
        return true;
    }
    let plate_box = plate.bounds().padded(OutlineIndex::plate_pad(AROUND));
    index.query_box(plate_box, scratch, |rule| {
        matches!(rule.ink, Ink::Outline | Ink::Hatch) && plate.span(rule, -AROUND).is_some()
    })
}

pub(crate) fn cost(dim: &Dim, page: &Page, dims: &[Dim]) -> f64 {
    let index = OutlineIndex::build(&page.rules);
    let rest = RestCtx::build(dims);
    let mut scratch = Scratch::new();
    cost_bounded(dim, page, &index, &rest, &mut scratch, f64::INFINITY)
}

pub(crate) fn avoid(
    items: &mut [Item],
    moves: &[Move],
    others: &[Item],
    (area, pitch): (Box2, f64),
    outer: bool,
) {
    let mut page = Page::default();
    for item in others {
        page.add(item);
    }
    page.guard_sections(others);
    let index = OutlineIndex::build(&page.rules);
    let mut scratch = Scratch::new();
    let list = |items: &[Item], skip: usize| -> Vec<Dim> {
        items
            .iter()
            .enumerate()
            .filter(|(index, _)| *index != skip)
            .map(|(_, item)| item)
            .chain(others)
            .filter_map(|item| match item {
                Item::Dim(dim) => Some(dim.clone()),
                _ => None,
            })
            .collect()
    };
    for _ in 0..2 {
        for index_pos in 0..items.len() {
            let Some(Item::Dim(dim)) = items.get(index_pos).cloned() else {
                continue;
            };
            let rest_dims = list(items, index_pos);
            let rest = RestCtx::build(&rest_dims);
            let now = cost_bounded(&dim, &page, &index, &rest, &mut scratch, f64::INFINITY);
            if now < 1.0 {
                continue;
            }
            let way = moves
                .iter()
                .find(|(known, ..)| *known == index_pos)
                .map(|(_, way, at, long)| (*way, *at, *long));
            let kept = |cand: &Dim| !outer || inside(&dim, area) || !inside(cand, area);
            let near = choices(&dim, way).into_iter().map(|dim| (0.0, dim));
            let mut best_cost = now;
            let mut best_dim: Option<Dim> = None;
            for (base, cand) in near.chain(rows(&dim, (area, pitch), Escape::SameSide)) {
                if base >= best_cost - 1e-9 || !kept(&cand) {
                    continue;
                }
                let found = base
                    + cost_bounded(&cand, &page, &index, &rest, &mut scratch, best_cost - base);
                if found < best_cost - 1e-9 {
                    best_cost = found;
                    best_dim = Some(cand);
                }
            }
            let current = best_dim.as_ref().unwrap_or(&dim);
            let mode = if hits_hatch_or_outline(current, &page, &index, &mut scratch) {
                Some(Escape::Fallback)
            } else if is_diameter(current) && max_ext(current) > 3.0 * pitch {
                Some(Escape::AnySide)
            } else {
                None
            };
            if let Some(mode) = mode {
                for (base, cand) in rows(&dim, (area, pitch), mode) {
                    if matches!(mode, Escape::AnySide) && max_ext(&cand) >= 1.5 * pitch {
                        continue;
                    }
                    if base >= best_cost - 1e-9 || !kept(&cand) {
                        continue;
                    }
                    let found = base
                        + cost_bounded(&cand, &page, &index, &rest, &mut scratch, best_cost - base);
                    if found < best_cost - 1e-9 {
                        best_cost = found;
                        best_dim = Some(cand);
                    }
                }
            }
            if let Some(better) = best_dim
                && let Some(slot) = items.get_mut(index_pos)
            {
                *slot = Item::Dim(better);
            }
        }
    }
    compact(items, others, (area, pitch));
}
