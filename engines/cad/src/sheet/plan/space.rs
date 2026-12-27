use crate::clash::Page;
use crate::flat::{Box2, Ink, P2, Path2, Stroke};
use crate::paper::{ARROW, Dim, Item, Spot, TEXT, wide};
use crate::sheet::clear::knockout::knockout;

const TOUCHING: f64 = 100.0;
const TEXT_AIR: f64 = 0.2;

#[derive(Clone, Copy)]
struct DimRow {
    item: usize,
    way: P2,
    ends: (P2, P2),
    out: P2,
    value: f64,
}

fn dim_rows(items: &[Item]) -> Vec<DimRow> {
    items
        .iter()
        .enumerate()
        .filter_map(|(item, own)| {
            let Item::Dim(dim) = own else { return None };
            let (a, b) = dim.ends();
            let way = a.way(b);
            if way.x.abs() + way.y.abs() < 0.5 {
                return None;
            }
            let perp = way.left();
            let reach = P2::new(dim.line.x - dim.a.x, dim.line.y - dim.a.y).dot(perp);
            let out = if reach < 0.0 {
                P2::new(-perp.x, -perp.y)
            } else {
                perp
            };
            Some(DimRow {
                item,
                way,
                ends: (a, b),
                out,
                value: dim.value,
            })
        })
        .collect()
}

fn share(row: &DimRow, other: &DimRow) -> f64 {
    let local = |p: P2| p.dot(row.way) - row.ends.0.dot(row.way);
    let (a, b) = (local(other.ends.0), local(other.ends.1));
    let long = row.ends.0.to(row.ends.1);
    a.max(b).min(long) - a.min(b).max(0.0)
}

fn gap(one: &DimRow, two: &DimRow) -> f64 {
    let between = P2::new(two.ends.0.x - one.ends.0.x, two.ends.0.y - one.ends.0.y);
    between.dot(one.way.left()).abs()
}

fn ink_weight(ink: Ink) -> f64 {
    match ink {
        Ink::Outline => 10.0,
        Ink::Center => 8.0,
        _ => 6.0,
    }
}

fn cost(dim: &Dim, page: &Page) -> f64 {
    let mut own = Page::default();
    own.add(&Item::Dim(dim.clone()));
    let words: f64 = own.plates.iter().map(|plate| page.cost(plate)).sum();
    let under: f64 = own
        .plates
        .iter()
        .flat_map(|plate| {
            page.rules
                .iter()
                .filter(move |rule| plate.span(rule, 0.25).is_some())
        })
        .map(|rule| ink_weight(rule.ink))
        .sum();
    let inside: f64 = own
        .plates
        .iter()
        .flat_map(|plate| {
            own.rules
                .iter()
                .filter(move |rule| plate.span(rule, 0.25).is_some())
        })
        .map(|rule| ink_weight(rule.ink))
        .sum();
    let over: f64 = own
        .rules
        .iter()
        .flat_map(|rule| {
            page.plates
                .iter()
                .filter(move |plate| plate.span(rule, 0.25).is_some())
        })
        .map(|_| 12.0)
        .sum();
    words + under + inside + over
}

fn text_cost(dim: &Dim, page: &Page) -> f64 {
    let mut own = Page::default();
    own.add(&Item::Dim(dim.clone()));
    let air = TEXT_AIR * dim.words().height;
    let touching = own.plates.iter().any(|plate| {
        page.plates
            .iter()
            .any(|other| !other.guard && plate.meets_with(other, -air))
    });
    cost(dim, page) + if touching { TOUCHING } else { 0.0 }
}

fn text_boxes(items: &[Item], pad: f64) -> Vec<Box2> {
    let mut page = Page::default();
    for item in items {
        page.add(item);
    }
    page.plates
        .iter()
        .map(|plate| {
            let area = plate.bounds();
            Box2 {
                low: P2::new(area.low.x - pad, area.low.y - pad),
                high: P2::new(area.high.x + pad, area.high.y + pad),
            }
        })
        .collect()
}

fn cut(a: P2, b: P2, boxes: &[Box2]) -> Vec<(P2, P2)> {
    let step = P2::new(b.x - a.x, b.y - a.y);
    let mut spans = vec![(0.0f64, 1.0f64)];
    for area in boxes {
        let mut left = Vec::new();
        for (from, to) in spans {
            let (mut low, mut high) = (from, to);
            for (start, delta, floor, roof) in [
                (a.x, step.x, area.low.x, area.high.x),
                (a.y, step.y, area.low.y, area.high.y),
            ] {
                if delta.abs() < 1e-12 {
                    if start < floor || start > roof {
                        low = 1.0;
                        high = 0.0;
                    }
                } else {
                    let one = (floor - start) / delta;
                    let two = (roof - start) / delta;
                    low = low.max(one.min(two));
                    high = high.min(one.max(two));
                }
            }
            if low < high && high > 0.0 && low < 1.0 {
                if from < low {
                    left.push((from, low.min(to)));
                }
                if high < to {
                    left.push((high.max(from), to));
                }
            } else {
                left.push((from, to));
            }
        }
        spans = left;
    }
    spans
        .into_iter()
        .filter(|(from, to)| to - from > 1e-6)
        .map(|(from, to)| (a.mix(b, from), a.mix(b, to)))
        .collect()
}

fn break_centers(items: &mut Vec<Item>, text: f64) {
    let boxes = text_boxes(items, 0.5 * text);
    let mut kept = Vec::with_capacity(items.len());
    for item in items.drain(..) {
        let Item::Stroke(stroke) = &item else {
            kept.push(item);
            continue;
        };
        if stroke.ink != Ink::Center {
            kept.push(item);
            continue;
        }
        let mut pieces = Vec::new();
        let mut push = |(p, q): (P2, P2)| {
            pieces.push(Item::Stroke(Stroke {
                ink: Ink::Center,
                path: Path2::Line(p, q),
            }));
        };
        match &stroke.path {
            Path2::Line(a, b) => cut(*a, *b, &boxes).into_iter().for_each(&mut push),
            Path2::Poly(points) => {
                for pair in points.windows(2) {
                    let [a, b] = *pair else { continue };
                    cut(a, b, &boxes).into_iter().for_each(&mut push);
                }
            }
            _ => kept.push(item),
        }
        kept.extend(pieces);
    }
    *items = kept;
}

fn row_of(item: usize, dim: &Dim) -> DimRow {
    let (a, b) = dim.ends();
    let way = a.way(b);
    let perp = way.left();
    let reach = P2::new(dim.line.x - dim.a.x, dim.line.y - dim.a.y).dot(perp);
    let out = if reach < 0.0 {
        P2::new(-perp.x, -perp.y)
    } else {
        perp
    };
    DimRow {
        item,
        way,
        ends: (a, b),
        out,
        value: dim.value,
    }
}

fn moved_text(dim: &Dim, slide: f64, row: &DimRow, step: f64) -> Dim {
    let words = dim.words();
    let up = P2::new(words.turn.cos(), words.turn.sin()).left();
    let middle = words.at.along(up, words.height / 2.0);
    let at = middle.along(row.way, slide).along(row.out, step);
    let mut turn = dim.turn.rem_euclid(std::f64::consts::PI);
    if turn > std::f64::consts::FRAC_PI_2 + 1e-6 {
        turn -= std::f64::consts::PI;
    }
    let spot = match dim.spot.as_ref() {
        Some(spot) => Spot {
            text: Some(at),
            ..*spot.clone()
        },
        None => {
            let (p, q) = dim.ends();
            Spot {
                starts: (dim.a, dim.b),
                ends: Some((p, q)),
                text: Some(at),
                turn: Some(turn),
                out: Some(dim.outside()),
                past: 1.5,
                height: TEXT,
                arrow: ARROW,
            }
        }
    };
    Dim {
        slide: 0.0,
        spot: Some(Box::new(spot)),
        ..dim.clone()
    }
}

fn texts(dim: &Dim, row: &DimRow) -> Vec<Dim> {
    let width = wide(&dim.label, dim.words().height) + 2.0;
    let span = row.ends.0.to(row.ends.1);
    let outside = dim.outside();
    let words = dim.words();
    let up = P2::new(words.turn.cos(), words.turn.sin()).left();
    let beneath = -(words.height + 2.0) * row.out.dot(up);
    let (mut out, mut under) = (Vec::new(), Vec::new());
    for k in -8..=8 {
        let slide = f64::from(k) * width / 2.0;
        if outside || slide.abs() <= span / 2.0 + width {
            for step in [0.0, 2.0, -2.0, 4.0] {
                out.push(moved_text(dim, slide, row, step));
            }
            under.push(moved_text(dim, slide, row, beneath));
        }
    }
    out.append(&mut under);
    out
}

fn shifted(dim: &Dim, row: &DimRow, by: f64) -> Dim {
    let line = dim.line.along(row.out, by);
    let spot = dim.spot.as_ref().map(|spot| {
        let shift = |p: P2| p.along(row.out, by);
        Box::new(Spot {
            starts: spot.starts,
            ends: spot.ends.map(|(a, b)| (shift(a), shift(b))),
            text: spot.text.map(shift),
            ..*spot.clone()
        })
    });
    Dim {
        line,
        spot,
        ..dim.clone()
    }
}

fn room_holds(point: P2, room: Box2) -> bool {
    point.x >= room.low.x
        && point.x <= room.high.x
        && point.y >= room.low.y
        && point.y <= room.high.y
}

fn rows_clear(rows: &[DimRow], skip: usize, moved: &DimRow, least: f64) -> bool {
    rows.iter().filter(|other| other.item != skip).all(|other| {
        moved.way.dot(other.way).abs() < 1.0 - 1e-6
            || share(moved, other) <= 0.2
            || gap(moved, other) >= least
    })
}

fn plate_hit_cost(dim: &Dim, page: &Page) -> f64 {
    let mut own = Page::default();
    own.add(&Item::Dim(dim.clone()));
    own.rules
        .iter()
        .flat_map(|rule| {
            page.plates
                .iter()
                .filter(move |plate| plate.span(rule, 0.25).is_some())
        })
        .map(|_| 12.0)
        .sum()
}

pub(crate) fn space_rows(items: &mut Vec<Item>, text: f64, room: Box2) {
    let least = 2.0 * text;
    let mut page = Page::default();
    for item in items.iter() {
        page.add(item);
    }
    let mut done: Vec<(usize, usize)> = Vec::new();
    loop {
        let rows = dim_rows(items);
        let mut worst: Option<(f64, DimRow, DimRow)> = None;
        for (index, one) in rows.iter().enumerate() {
            for two in rows.iter().skip(index + 1) {
                if one.way.dot(two.way).abs() < 1.0 - 1e-6 || share(one, two) <= 0.2 {
                    continue;
                }
                let key = (one.item.min(two.item), one.item.max(two.item));
                if done.contains(&key) {
                    continue;
                }
                let found = gap(one, two);
                if found < least && worst.is_none_or(|(known, ..)| found < known) {
                    worst = Some((found, *one, *two));
                }
            }
        }
        let Some((found, one, two)) = worst else {
            break;
        };
        let key = (one.item.min(two.item), one.item.max(two.item));
        let mut best: Option<(f64, f64, f64, usize, Dim)> = None;
        for (row, other) in [(one, two), (two, one)] {
            let Some(Item::Dim(dim)) = items.get(row.item) else {
                continue;
            };
            let base = least - found;
            for step in 0_u8..=6 {
                let extra = f64::from(step) * text;
                let by = base + extra;
                let moved = shifted(dim, &row, by);
                if !room_holds(moved.line, room) {
                    break;
                }
                let between = P2::new(moved.line.x - other.ends.0.x, moved.line.y - other.ends.0.y);
                if between.dot(row.way.left()).abs() < least {
                    continue;
                }
                if step > 0 && !rows_clear(&rows, row.item, &row_of(row.item, &moved), least) {
                    continue;
                }
                let c = cost(&moved, &page);
                let better = match best {
                    None => true,
                    Some((known, known_extra, value, ..)) => {
                        c < known - 1e-9
                            || ((c - known).abs() <= 1e-9
                                && (extra < known_extra - 1e-9
                                    || ((extra - known_extra).abs() <= 1e-9 && row.value > value)))
                    }
                };
                if better {
                    best = Some((c, extra, row.value, row.item, moved.clone()));
                }
                if step == 0 && plate_hit_cost(&moved, &page) < 1e-9 {
                    break;
                }
                if c < 1e-9 {
                    break;
                }
            }
        }
        if let Some((_, _, _, item, dim)) = best
            && let Some(slot) = items.get_mut(item)
        {
            *slot = Item::Dim(dim);
        }
        done.push(key);
    }
    for index in 0..items.len() {
        let Some(Item::Dim(dim)) = items.get(index) else {
            continue;
        };
        let mut page = Page::default();
        for (other, item) in items.iter().enumerate() {
            if other != index {
                page.add(item);
            }
        }
        let now = text_cost(dim, &page);
        if now <= 0.5 {
            continue;
        }
        let row = row_of(index, dim);
        let rows = dim_rows(items);
        let clear_row = |candidate: &Dim| {
            let moved = row_of(index, candidate);
            rows.iter()
                .filter(|other| other.item != index)
                .all(|other| {
                    moved.way.dot(other.way).abs() < 1.0 - 1e-6
                        || share(&moved, other) <= 0.2
                        || gap(&moved, other) >= least
                })
        };
        let best = texts(dim, &row)
            .into_iter()
            .filter(clear_row)
            .map(|candidate| {
                let cost = text_cost(&candidate, &page);
                (cost, candidate)
            })
            .min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((cost, candidate)) = best
            && cost < now - 1.0
            && let Some(slot) = items.get_mut(index)
        {
            *slot = Item::Dim(candidate);
        }
    }
    break_centers(items, text);
    knockout(items);
}
