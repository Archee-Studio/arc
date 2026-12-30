pub(crate) use crate::layout::check::clash::{Page, Plate};
pub(crate) use crate::ink::flat::{Box2, P2};
pub(crate) use crate::ink::paper::{Dim, Item};
use crate::layout::marks::avoid::{choices, cost};

const SAME: f64 = 0.05;

#[derive(Clone)]
struct Bar {
    item: usize,
    dim: Dim,
    ends: (f64, f64),
    reach: (f64, f64),
    lane: usize,
}

fn over(a: (f64, f64), b: (f64, f64)) -> bool {
    a.0 < b.1 - SAME && b.0 < a.1 - SAME
}

fn ordered(a: f64, b: f64) -> (f64, f64) {
    (a.min(b), a.max(b))
}

fn met(a: &Bar, b: &Bar) -> bool {
    over(a.ends, b.ends) || over(a.reach, b.reach)
}

fn joined(a: &Bar, b: &Bar) -> bool {
    (a.ends.0 - b.ends.1).abs() < SAME || (b.ends.0 - a.ends.1).abs() < SAME
}

fn lanes(bars: &mut [Bar]) {
    let long = |bar: &Bar| bar.ends.1 - bar.ends.0;
    bars.sort_by(|a, b| long(a).total_cmp(&long(b)));
    for index in 0..bars.len() {
        let (done, rest) = bars.split_at_mut(index);
        if let Some(bar) = rest.first_mut() {
            let under = done.iter().filter(|known| met(known, bar));
            bar.lane = under.map(|known| known.lane + 1).max().unwrap_or(0);
        }
    }
    for _ in 0..bars.len() {
        let lift = (0..bars.len()).find_map(|index| {
            let bar = bars.get(index)?;
            let upper = bars.iter().filter(|b| joined(bar, b) && b.lane > bar.lane);
            let lane = upper.map(|other| other.lane).min()?;
            let mut rest = bars.iter().enumerate().filter(|(other, _)| *other != index);
            let free = rest
                .all(|(_, other)| !met(bar, other) || other.lane < bar.lane || other.lane > lane);
            free.then_some((index, lane))
        });
        let Some((index, lane)) = lift else { return };
        if let Some(bar) = bars.get_mut(index) {
            bar.lane = lane;
        }
    }
}

fn side(dim: &Dim, area: Box2) -> Option<(usize, f64)> {
    let upright = dim.turn.cos().abs() < 1e-6;
    if dim.bare || dim.spot.is_some() || (!upright && dim.turn.sin().abs() > 1e-6) {
        return None;
    }
    let (at, low, high) = if upright {
        (dim.line.x, area.low.x, area.high.x)
    } else {
        (dim.line.y, area.low.y, area.high.y)
    };
    let base = usize::from(upright) * 2;
    if at < low {
        Some((base, low))
    } else {
        (at > high).then_some((base + 1, high))
    }
}

const INVERSION_COST: f64 = 80.0;

fn inversions(dims: &[Dim], area: Box2) -> usize {
    let mut count = 0_usize;
    let grouped: Vec<(usize, f64, (f64, f64))> = dims
        .iter()
        .filter_map(|dim| {
            let (which, edge) = side(dim, area)?;
            let upright = which >= 2;
            let at = if upright { dim.line.x } else { dim.line.y };
            let dist = (at - edge).abs();
            let way = P2::new(dim.turn.cos(), dim.turn.sin());
            let (p, q) = dim.ends();
            let span = ordered(p.dot(way), q.dot(way));
            Some((which, dist, span))
        })
        .collect();
    for (i, &(sa, da, ea)) in grouped.iter().enumerate() {
        let la = ea.1 - ea.0;
        for &(sb, db, eb) in grouped.iter().skip(i + 1) {
            if sa != sb || !over(ea, eb) {
                continue;
            }
            let lb = eb.1 - eb.0;
            if (la + 0.5 < lb && da > db + 0.5) || (lb + 0.5 < la && db > da + 0.5) {
                count += 1;
            }
        }
    }
    count
}

fn total(dims: &[Dim], page: &Page, area: Box2) -> f64 {
    let each = dims.iter().enumerate().map(|(index, dim)| {
        let rest = dims.iter().enumerate().filter(|(other, _)| *other != index);
        let rest: Vec<Dim> = rest.map(|(_, dim)| dim.clone()).collect();
        cost(dim, page, &rest)
    });
    let inv = u32::try_from(inversions(dims, area)).unwrap_or(u32::MAX);
    f64::from(inv).mul_add(INVERSION_COST, each.sum())
}

pub(crate) fn tidy(items: &mut [Item], others: &[Item], (area, row): (Box2, f64)) {
    let mut page = Page::default();
    others.iter().for_each(|item| page.add(item));
    page.guard_sections(others);
    for wanted in 0..4 {
        let mut bars = Vec::new();
        let mut edge = 0.0;
        for (item, dim) in items.iter().enumerate() {
            let Item::Dim(dim) = dim else { continue };
            let Some((_, at)) = side(dim, area).filter(|(side, _)| *side == wanted) else {
                continue;
            };
            edge = at;
            let way = P2::new(dim.turn.cos(), dim.turn.sin());
            let (p, q) = dim.ends();
            let ends = ordered(p.dot(way), q.dot(way));
            let words = Plate::new(&dim.words()).reach(way);
            bars.push(Bar {
                item,
                dim: dim.clone(),
                ends,
                reach: (ends.0.min(words.0), ends.1.max(words.1)),
                lane: 0,
            });
        }
        if bars.is_empty() {
            continue;
        }
        lanes(&mut bars);
        let out: f64 = if wanted % 2 == 0 { -1.0 } else { 1.0 };
        let own = |index: usize| bars.iter().any(|bar| bar.item == index);
        let rest = |items: &[Item]| -> Vec<Dim> {
            let rest = items.iter().enumerate().filter(|(index, _)| !own(*index));
            rest.filter_map(|(_, item)| match item {
                Item::Dim(dim) => Some(dim.clone()),
                _ => None,
            })
            .collect()
        };
        let rest = rest(items);
        let count = rest.len();
        let mut old = rest.clone();
        old.extend(bars.iter().map(|bar| bar.dim.clone()));
        let mut new = rest;
        for bar in &bars {
            let deep = (0..bar.lane).fold(row, |sum, _| sum + row);
            let level = out.mul_add(deep, edge);
            let line = if wanted > 1 {
                P2::new(level, bar.dim.line.y)
            } else {
                P2::new(bar.dim.line.x, level)
            };
            let moved = Dim {
                line,
                slide: 0.0,
                ..bar.dim.clone()
            };
            let held = Dim {
                line,
                ..bar.dim.clone()
            };
            let slid = std::iter::once(held).chain(choices(&moved, None));
            let best = slid
                .map(|dim| (cost(&dim, &page, &new), dim))
                .reduce(|a, b| if b.0 < a.0 - 1e-9 { b } else { a });
            new.extend(best.map(|(_, dim)| dim));
        }
        if total(&new, &page, area) > total(&old, &page, area) + 3.0 {
            continue;
        }
        for (bar, dim) in bars.iter().zip(new.into_iter().skip(count)) {
            if let Some(item) = items.get_mut(bar.item) {
                *item = Item::Dim(dim);
            }
        }
    }
    nest_monotonic(items, &page, area);
}

fn side_any(dim: &Dim, area: Box2) -> Option<(usize, f64)> {
    let upright = dim.turn.cos().abs() < 1e-6;
    if dim.bare || (!upright && dim.turn.sin().abs() > 1e-6) {
        return None;
    }
    let (at, low, high) = if upright {
        (dim.line.x, area.low.x, area.high.x)
    } else {
        (dim.line.y, area.low.y, area.high.y)
    };
    let base = usize::from(upright) * 2;
    if at < low {
        Some((base, low))
    } else {
        (at > high).then_some((base + 1, high))
    }
}

fn shift_dim(dim: &Dim, upright: bool, level: f64) -> Dim {
    let delta = if upright {
        P2::new(level - dim.line.x, 0.0)
    } else {
        P2::new(0.0, level - dim.line.y)
    };
    let mut moved = dim.clone();
    moved.line = dim.line.shift(delta.x, delta.y);
    if let Some(spot) = &mut moved.spot {
        if let Some((e0, e1)) = spot.ends {
            spot.ends = Some((e0.shift(delta.x, delta.y), e1.shift(delta.x, delta.y)));
        }
        if let Some(text) = spot.text {
            spot.text = Some(text.shift(delta.x, delta.y));
        }
    }
    moved
}

pub(crate) fn nest_view_dims(items: &mut [Item], area: Box2) {
    let mut page = Page::default();
    for item in items.iter() {
        if !matches!(item, Item::Dim(_)) {
            page.add(item);
        }
    }
    page.guard_sections(items);
    nest_monotonic(items, &page, area);
}

fn nest_monotonic(items: &mut [Item], page: &Page, area: Box2) {
    for wanted in 0..4 {
        let upright = wanted >= 2;
        let out: f64 = if wanted % 2 == 0 { -1.0 } else { 1.0 };
        for _ in 0..24 {
            let mut entries: Vec<(usize, f64, f64, (f64, f64))> = items
                .iter()
                .enumerate()
                .filter_map(|(idx, item)| {
                    let Item::Dim(dim) = item else { return None };
                    let (which, edge) = side_any(dim, area)?;
                    if which != wanted {
                        return None;
                    }
                    let at = if upright { dim.line.x } else { dim.line.y };
                    let depth = (at - edge).abs();
                    let way = P2::new(dim.turn.cos(), dim.turn.sin());
                    let (p, q) = dim.ends();
                    let span = ordered(p.dot(way), q.dot(way));
                    Some((idx, edge, depth, span))
                })
                .collect();
            entries.sort_by(|a, b| a.2.total_cmp(&b.2));
            let mut swapped = false;
            'outer: for i in 0..entries.len() {
                let Some(&(ia, edge, da, ea)) = entries.get(i) else {
                    continue;
                };
                let la = ea.1 - ea.0;
                for j in (i + 1)..entries.len() {
                    let Some(&(ib, _, db, eb)) = entries.get(j) else {
                        continue;
                    };
                    if db <= da + 0.5 || !over(ea, eb) {
                        continue;
                    }
                    let lb = eb.1 - eb.0;
                    if lb + 0.5 >= la {
                        continue;
                    }
                    let (Some(Item::Dim(da_dim)), Some(Item::Dim(db_dim))) =
                        (items.get(ia).cloned(), items.get(ib).cloned())
                    else {
                        continue;
                    };
                    let level_a = out.mul_add(db, edge);
                    let level_b = out.mul_add(da, edge);
                    let moved_a = shift_dim(&da_dim, upright, level_a);
                    let moved_b = shift_dim(&db_dim, upright, level_b);
                    let plate_a = Plate::new(&moved_a.words());
                    let plate_b = Plate::new(&moved_b.words());
                    let before_cost = page.cost(&Plate::new(&da_dim.words()))
                        + page.cost(&Plate::new(&db_dim.words()));
                    let after_cost = page.cost(&plate_a) + page.cost(&plate_b);
                    let hits_other = after_cost > before_cost + 1e-3;
                    let blocks_peer = entries.iter().any(|&(ik, _, dk, ek)| {
                        ik != ia
                            && ik != ib
                            && (((dk - da).abs() < 0.5 && over(eb, ek))
                                || ((dk - db).abs() < 0.5 && over(ea, ek)))
                    });
                    if hits_other || blocks_peer {
                        continue;
                    }
                    if let Some(slot) = items.get_mut(ia) {
                        *slot = Item::Dim(moved_a);
                    }
                    if let Some(slot) = items.get_mut(ib) {
                        *slot = Item::Dim(moved_b);
                    }
                    swapped = true;
                    break 'outer;
                }
            }
            if !swapped {
                break;
            }
        }
    }
}
