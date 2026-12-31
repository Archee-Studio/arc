mod rank;
pub(crate) mod shore;

use std::collections::HashMap;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

pub(crate) use crate::layout::check::clash::map::{Kind, ObstacleMap};
pub(crate) use crate::layout::check::clash::{Page, Rule};
pub(crate) use crate::ink::flat::{Box2, Ink, P2, Path2, Stroke};
pub(crate) use crate::ink::paper::{ARROW, Anchor, Item, Lead, Sheet, Sign, TEXT, Words};
pub(crate) use crate::layout::plan::Cell;
use crate::layout::marks::Frame;
pub(crate) use crate::project::part::ring::{
    COINCIDENT_OVERLAP, Field, Form, HatchRegion, Side, Spot, Stand, Tip, Wish, inset_frame,
    ring_hatched, ring_in,
};
use crate::layout::table::block::mark::rank::{Ground, ranked, taken, walls};
use crate::layout::table::block::{BESIDE, MOST, NAMES, PART, Tag};
pub(crate) use crate::project::view::sight::Glimpse;

const MAX_RING_CACHE: usize = 256;

type TipKey = ([u64; 2], Vec<[u64; 2]>);
type WishKey = (Vec<usize>, Vec<TipKey>);
type TextKey = ([u64; 6], String);

#[derive(PartialEq, Eq)]
struct RingKey {
    wishes: Vec<WishKey>,
    area: [u64; 4],
    rules: Vec<[u64; 4]>,
    outlines: Vec<[u64; 4]>,
    texts: Vec<TextKey>,
    hatches: Vec<Vec<Vec<[u64; 2]>>>,
    dims: Vec<[u64; 4]>,
    inner: Option<[u64; 4]>,
    form: ([u64; 12], u8, bool, bool),
    hatched: bool,
    shut: [bool; 4],
}

fn seg_bits((a, b): (P2, P2)) -> [u64; 4] {
    [a.x.to_bits(), a.y.to_bits(), b.x.to_bits(), b.y.to_bits()]
}

impl RingKey {
    fn from_input(
        wishes: &[Wish],
        field: &Field<'_>,
        hatches: &[HatchRegion],
        dims: &[(P2, P2)],
        inner: Option<Box2>,
    ) -> Self {
        Self {
            wishes: wishes
                .iter()
                .map(|w| {
                    (
                        w.numbers.clone(),
                        w.tips
                            .iter()
                            .map(|t| {
                                (
                                    [t.at.x.to_bits(), t.at.y.to_bits()],
                                    t.beside
                                        .iter()
                                        .map(|p| [p.x.to_bits(), p.y.to_bits()])
                                        .collect(),
                                )
                            })
                            .collect(),
                    )
                })
                .collect(),
            area: seg_bits((field.area.low, field.area.high)),
            rules: field.rules.iter().copied().map(seg_bits).collect(),
            outlines: field
                .outlines
                .iter()
                .copied()
                .filter(|&(a, b)| a.to(b) >= COINCIDENT_OVERLAP)
                .map(seg_bits)
                .collect(),
            texts: field
                .texts
                .iter()
                .map(|p| {
                    let (nums, text) = p.bits();
                    (nums, text.to_owned())
                })
                .collect(),
            hatches: hatches.iter().map(HatchRegion::bits).collect(),
            dims: dims.iter().copied().map(seg_bits).collect(),
            inner: inner.map(|b| seg_bits((b.low, b.high))),
            form: field.form.bits(),
            hatched: field.hatched,
            shut: field.shut,
        }
    }

    fn digest(&self) -> u64 {
        let mut h = DefaultHasher::new();
        self.wishes.hash(&mut h);
        self.area.hash(&mut h);
        self.rules.hash(&mut h);
        self.outlines.hash(&mut h);
        self.texts.hash(&mut h);
        self.hatches.hash(&mut h);
        self.dims.hash(&mut h);
        self.inner.hash(&mut h);
        self.form.hash(&mut h);
        self.hatched.hash(&mut h);
        self.shut.hash(&mut h);
        h.finish()
    }
}

#[derive(Default)]
struct RingStore {
    buckets: HashMap<u64, Vec<(RingKey, Vec<Spot>)>>,
    len: usize,
}

#[derive(Default)]
pub(crate) struct RingMemo(Mutex<RingStore>, AtomicBool);

impl RingMemo {
    pub(crate) fn plainly<T>(&self, work: impl FnOnce() -> T) -> T {
        self.1.store(true, Ordering::Relaxed);
        let made = work();
        self.1.store(false, Ordering::Relaxed);
        made
    }

    fn get_or_insert(
        &self,
        wishes: &[Wish],
        field: &Field<'_>,
        hatches: &[HatchRegion],
        dims: &[(P2, P2)],
        inner: Option<Box2>,
    ) -> Vec<Spot> {
        let plain = self.1.load(Ordering::Relaxed);
        let hatches = if plain { &[] } else { hatches };
        let key = RingKey::from_input(wishes, field, hatches, dims, inner);
        let hash = key.digest();
        if let Ok(store) = self.0.lock()
            && let Some(bucket) = store.buckets.get(&hash)
            && let Some((_, spots)) = bucket.iter().find(|(known, _)| *known == key)
        {
            return spots.clone();
        }
        let spots = match (hatches.is_empty(), dims.is_empty(), inner) {
            (true, true, Some(bound)) => ring_in(wishes, field, bound),
            _ => ring_hatched(wishes, field, hatches, dims, inner),
        };
        let spots = if spots.is_empty() {
            spots
        } else {
            let ground = Ground {
                area: field.area,
                form: field.form,
                texts: field.texts,
                rules: field.rules,
                dims,
                outlines: field.outlines,
                walls: &walls(field.outlines),
                shut: field.shut,
            };
            ranked(spots, &ground, wishes)
        };
        if let Ok(mut store) = self.0.lock()
            && store.len < MAX_RING_CACHE
        {
            let bucket = store.buckets.entry(hash).or_default();
            if !bucket.iter().any(|(known, _)| *known == key) {
                bucket.push((key, spots.clone()));
                store.len += 1;
            }
        }
        spots
    }
}

fn push_unique(picked: &mut Vec<P2>, p: P2) {
    if !picked.iter().any(|known: &P2| known.to(p) < 1e-6) {
        picked.push(p);
    }
}

fn sampled_spots(spots: &[P2]) -> Vec<P2> {
    if spots.len() <= MOST {
        return spots.to_vec();
    }
    let mut picked = Vec::with_capacity(MOST);
    for (dx, dy) in [
        (1.0, 0.0),
        (-1.0, 0.0),
        (0.0, 1.0),
        (0.0, -1.0),
        (1.0, 1.0),
        (1.0, -1.0),
        (-1.0, 1.0),
        (-1.0, -1.0),
    ] {
        if let Some(&best) = spots.iter().max_by(|a, b| {
            a.x.mul_add(dx, a.y * dy)
                .total_cmp(&b.x.mul_add(dx, b.y * dy))
        }) {
            push_unique(&mut picked, best);
        }
    }
    let step = spots
        .len()
        .div_ceil(MOST.saturating_sub(picked.len()).max(1))
        .max(1);
    for &p in spots.iter().step_by(step) {
        if picked.len() >= MOST {
            break;
        }
        push_unique(&mut picked, p);
    }
    picked
}

fn wish(tag: &Tag, tips: &[Glimpse], frame: &Frame, lines: &[Rule]) -> Wish {
    let spots = tag.bodies.iter().filter_map(|body| tips.get(*body));
    let spots: Vec<P2> = spots.flat_map(|tip| tip.spots.iter().copied()).collect();
    let chosen = sampled_spots(&spots);
    let tips = chosen.into_iter().map(|p| {
        let at = frame.path(&Path2::Line(p, p)).at(0.0);
        let near = lines.iter().filter(|line| line.gap(at) < BESIDE);
        Tip {
            at,
            beside: near.map(|line| line.a.way(line.b)).collect(),
        }
    });
    Wish {
        numbers: tag.numbers.clone(),
        tips: tips.collect(),
    }
}

fn marked(form: Form, spot: &Spot) -> Item {
    let (ink, up, height) = match form.stand {
        Stand::Shelf => (Ink::Frame, form.rule.gap, form.height()),
        Stand::Circle => (Ink::Dim, -TEXT / 2.0, TEXT),
    };
    let under = |at: P2| match form.stand {
        Stand::Shelf => Path2::Line(at.shift(-form.half(), 0.0), at.shift(form.half(), 0.0)),
        Stand::Circle => Path2::Arc {
            center: at,
            radius: form.half(),
            from: 0.0,
            sweep: std::f64::consts::TAU,
        },
    };
    let last = spot.numbers.len().saturating_sub(1);
    let (mut parts, mut tags) = (Vec::new(), Vec::new());
    for (index, (number, name)) in spot.numbers.iter().zip(NAMES).enumerate() {
        let steps = if spot.up { index..last } else { 0..index };
        let by = steps.fold(0.0, |sum, _| sum + form.pitch());
        let at = P2::new(0.0, if spot.up { by } else { -by });
        parts.push(Item::Stroke(Stroke {
            ink,
            path: under(at),
        }));
        tags.push(crate::ink::paper::Tag {
            name,
            words: Words {
                at: at.shift(0.0, up),
                text: number.to_string(),
                height,
                turn: 0.0,
                anchor: Anchor::Middle,
                ink: Ink::Dim,
            },
        });
    }
    Item::Sign(Box::new(Sign {
        name: PART,
        at: spot.center,
        turn: 0.0,
        parts,
        tags,
        leads: vec![Lead {
            points: vec![spot.tip, form.end(spot.center, spot.tip)],
            dot: true,
            arrow: ARROW,
        }],
        code: None,
        grid: None,
        layer: None,
    }))
}

fn numbers(items: &mut [Item]) -> impl Iterator<Item = &mut String> {
    let signs = items.iter_mut().filter_map(|item| match item {
        Item::Sign(sign) if sign.name == PART => Some(sign),
        _ => None,
    });
    signs.flat_map(|sign| sign.tags.iter_mut().map(|tag| &mut tag.words.text))
}

pub(crate) struct Count {
    pub(crate) all: usize,
    pub(crate) from: usize,
    pub(crate) listed: bool,
    pub(crate) last: Vec<usize>,
}

pub(crate) fn renumber(cells: &mut [Cell], count: &Count) -> Vec<usize> {
    let mut ranks: Vec<&mut Cell> = cells.iter_mut().collect();
    ranks.sort_by_key(|cell| (cell.at.1, cell.at.0));
    let mut found: Vec<(usize, &mut String)> = ranks
        .into_iter()
        .flat_map(|cell| numbers(&mut cell.items))
        .filter_map(|text| Some((text.parse::<usize>().ok()?.checked_sub(1)?, text)))
        .collect();
    let mut order: Vec<usize> = if count.listed {
        Vec::new()
    } else {
        found.iter().map(|own| own.0).collect()
    };
    let rest: Vec<usize> = (0..count.all).filter(|old| !order.contains(old)).collect();
    order.extend(rest);
    order.retain(|old| !count.last.contains(old));
    order.extend(&count.last);
    for (old, text) in &mut found {
        if let Some(place) = order.iter().position(|own| own == old) {
            **text = (place + count.from).to_string();
        }
    }
    let spares = cells.iter_mut().flat_map(|cell| &mut cell.spare);
    for text in spares.flat_map(|own| numbers(&mut own.items)) {
        let old = text
            .parse::<usize>()
            .ok()
            .and_then(|own| own.checked_sub(1));
        if let Some(place) = order.iter().position(|own| Some(*own) == old) {
            *text = (place + count.from).to_string();
        }
    }
    order
}

pub(crate) fn wishes(tags: &[Tag], tips: &[Glimpse], frame: &Frame, strokes: &[Item]) -> Vec<Wish> {
    let mut lines = Page::default();
    let strokes = strokes.iter().filter(|_| !tags.is_empty());
    for item in strokes.filter(|item| matches!(item, Item::Stroke(_))) {
        lines.add(item);
    }
    let each = tags.iter().map(|tag| wish(tag, tips, frame, &lines.rules));
    each.collect()
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reach {
    Part,
    Sizes,
}

pub(crate) fn balloons_cached(
    wishes: &[Wish],
    form: Form,
    drawn: &[Item],
    (reach, outside): (Reach, bool),
    memo: Option<&RingMemo>,
) -> Vec<Item> {
    if wishes.is_empty() {
        return Vec::new();
    }
    let area = drawn
        .iter()
        .filter(|item| match item {
            Item::Stroke(own) => own.ink != Ink::Center,
            Item::Dim(_) | Item::Angle(_) | Item::Radius(_) | Item::Words(_) => {
                reach == Reach::Sizes
            }
            _ => true,
        })
        .filter_map(|item| crate::layout::plan::extent(std::slice::from_ref(item)))
        .reduce(Box2::joined);
    let Some(area) = area else {
        return Vec::new();
    };
    let obstacles = ObstacleMap::from_items(drawn);
    let mut sizes = Page::default();
    let mut hatched = false;
    let mut outlines: Vec<Rule> = Vec::new();
    let mut hatches: Vec<HatchRegion> = Vec::new();
    for item in drawn {
        let before = sizes.rules.len();
        sizes.add(item);
        match item {
            Item::Hatch(hatch) => {
                hatched = true;
                if let Some(region) = HatchRegion::from_loops(&hatch.loops) {
                    hatches.push(region);
                }
            }
            Item::Stroke(stroke) if stroke.ink == Ink::Outline => {
                if let Some(added) = sizes.rules.get(before..) {
                    outlines.extend_from_slice(added);
                }
            }
            _ => {}
        }
    }
    let mut rules = Vec::new();
    let mut dims = Vec::new();
    for (kind, seg) in obstacles.segs() {
        rules.push(seg);
        if kind == Kind::Dim {
            dims.push(seg);
        }
    }
    let deep = 2.0f64.mul_add(form.half(), crate::ink::norm::ROW);
    let strips = [
        Box2 {
            low: P2::new(area.low.x, area.high.y + 1.0),
            high: area.high.shift(0.0, deep),
        },
        Box2 {
            low: P2::new(area.high.x + 1.0, area.low.y),
            high: area.high.shift(deep, 0.0),
        },
        Box2 {
            low: area.low.shift(-deep, 0.0),
            high: P2::new(area.low.x - 1.0, area.high.y),
        },
        Box2 {
            low: area.low.shift(0.0, -deep),
            high: P2::new(area.high.x, area.low.y - 1.0),
        },
    ];
    let mut shut = strips.map(|strip| obstacles.boxes_in(strip, |kind, _| kind == Kind::View));
    if shut == [true; 4] {
        shut = [false; 4];
    }
    if let [top, right, left, bottom] = &mut shut
        && outside
        && form.stand != Stand::Circle
        && !(*top && *right && *left)
    {
        *bottom = true;
        *right |= !(*top && *left) && taken(Side::Right, area, form, &dims);
        *left |= !(*top && *right) && taken(Side::Left, area, form, &dims);
    }
    let outline_segs: Vec<(P2, P2)> = outlines.iter().map(|rule| (rule.a, rule.b)).collect();
    let field = Field {
        area,
        rules: &rules,
        outlines: &outline_segs,
        texts: &sizes.plates,
        hatched,
        form,
        shut,
    };
    let spots = match memo {
        Some(m) => m.get_or_insert(wishes, &field, &hatches, &dims, None),
        None => {
            let found = ring_hatched(wishes, &field, &hatches, &dims, None);
            if found.is_empty() {
                return Vec::new();
            }
            let ground = Ground {
                area,
                form,
                texts: &sizes.plates,
                rules: &rules,
                dims: &dims,
                outlines: &outline_segs,
                walls: &walls(&outline_segs),
                shut,
            };
            ranked(found, &ground, wishes)
        }
    };
    spots.iter().map(|spot| marked(form, spot)).collect()
}

fn sign_local_box(sign: &Sign) -> Option<Box2> {
    let mut box2 = crate::layout::plan::extent(&sign.parts);
    for tag in &sign.tags {
        let span = crate::layout::plan::span(&tag.words);
        box2 = Some(box2.map_or(span, |cur| cur.joined(span)));
    }
    box2
}

fn frame_inner(sheet: &Sheet) -> Option<Box2> {
    if sheet.frame.is_empty() {
        return None;
    }
    let m = sheet.look.margins;
    let top_y = sheet.height - m.top;
    let right_x = sheet.width - m.right;
    let left_x = sheet
        .frame
        .iter()
        .filter_map(|item| match item {
            Item::Stroke(stroke) if stroke.ink == Ink::Frame => match stroke.path {
                Path2::Line(a, b)
                    if (a.y - top_y).abs() < 1e-6
                        && (b.y - top_y).abs() < 1e-6
                        && (a.x.max(b.x) - right_x).abs() < 1e-6 =>
                {
                    Some(a.x.min(b.x))
                }
                _ => None,
            },
            _ => None,
        })
        .fold(None::<f64>, |acc, x| Some(acc.map_or(x, |cur| cur.min(x))))
        .unwrap_or(m.left);
    Some(Box2 {
        low: P2::new(left_x, m.bottom),
        high: P2::new(right_x, top_y),
    })
}

pub(crate) fn clamp_sheet(sheet: &mut Sheet) {
    let Some(inner) = frame_inner(sheet) else {
        return;
    };
    let bound = inset_frame(inner);
    for item in &mut sheet.items {
        let Item::Sign(sign) = item else {
            continue;
        };
        if sign.name != PART {
            continue;
        }
        let Some(local) = sign_local_box(sign) else {
            continue;
        };
        let min_x = bound.low.x - local.low.x;
        let max_x = bound.high.x - local.high.x;
        let min_y = bound.low.y - local.low.y;
        let max_y = bound.high.y - local.high.y;
        let nx = if min_x <= max_x {
            sign.at.x.clamp(min_x, max_x)
        } else {
            f64::midpoint(min_x, max_x)
        };
        let ny = if min_y <= max_y {
            sign.at.y.clamp(min_y, max_y)
        } else {
            f64::midpoint(min_y, max_y)
        };
        let (dx, dy) = (nx - sign.at.x, ny - sign.at.y);
        if dx.abs() > 1e-9 || dy.abs() > 1e-9 {
            let circle = sign.parts.first().and_then(|part| match part {
                Item::Stroke(Stroke {
                    path:
                        Path2::Arc {
                            radius, sweep, ..
                        },
                    ..
                }) if (*sweep - std::f64::consts::TAU).abs() < 1e-3 => Some(*radius),
                _ => None,
            });
            sign.at = P2::new(nx, ny);
            for lead in &mut sign.leads {
                if let [tip, .., end] = lead.points.as_mut_slice() {
                    if let Some(radius) = circle {
                        *end = sign.at.along(sign.at.way(*tip), radius);
                    } else {
                        *end = end.shift(dx, dy);
                    }
                }
            }
        }
    }
}
