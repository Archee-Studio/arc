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

fn total(dims: &[Dim], page: &Page) -> f64 {
    let each = dims.iter().enumerate().map(|(index, dim)| {
        let rest = dims.iter().enumerate().filter(|(other, _)| *other != index);
        let rest: Vec<Dim> = rest.map(|(_, dim)| dim.clone()).collect();
        cost(dim, page, &rest)
    });
    each.sum()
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
        if total(&new, &page) > total(&old, &page) + 3.0 {
            continue;
        }
        for (bar, dim) in bars.iter().zip(new.into_iter().skip(count)) {
            if let Some(item) = items.get_mut(bar.item) {
                *item = Item::Dim(dim);
            }
        }
    }
}
