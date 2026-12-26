use std::collections::HashMap;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use super::super::plan::Cell;
use super::super::ring::{
    COINCIDENT_OVERLAP, Field, Form, HatchRegion, Spot, Stand, Tip, Wish, inset_frame,
    ring_hatched, ring_in,
};
use super::{BESIDE, MOST, NAMES, PART, Tag};
use crate::clash::map::{BoxGrid, Kind, ObstacleMap};
use crate::clash::{Page, Rule};
use crate::flat::{Box2, Ink, P2, Path2, Stroke};
use crate::marks::Frame;
use crate::paper::{ARROW, Anchor, Item, Lead, Sheet, Sign, TEXT, Words};
use crate::sight::Glimpse;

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
    form: ([u64; 11], u8, bool, bool),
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
pub(in crate::sheet) struct RingMemo(Mutex<RingStore>, AtomicBool);

impl RingMemo {
    pub(in crate::sheet) fn plainly<T>(&self, work: impl FnOnce() -> T) -> T {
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

    #[cfg(test)]
    fn len(&self) -> usize {
        self.0.lock().map_or(0, |store| store.len)
    }
}

const RIM_MARGIN_MM: f64 = 2.0;
const SLENDER_MIN_MM: f64 = 25.0;
const SLENDER_RATIO: f64 = 2.0;

fn push_unique(picked: &mut Vec<P2>, p: P2) {
    if !picked.iter().any(|known: &P2| known.to(p) < 1e-6) {
        picked.push(p);
    }
}

fn paper_pt(frame: &Frame, p: P2) -> P2 {
    frame.path(&Path2::Line(p, p)).at(0.0)
}

fn push_extremes(spots: &[P2], picked: &mut Vec<P2>) {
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
            push_unique(picked, best);
        }
    }
}

fn body_interior_spots(raw: &[P2], frame: &Frame, cap: usize) -> Vec<P2> {
    if raw.is_empty() || cap == 0 {
        return Vec::new();
    }
    if raw.len() <= 2 {
        return raw.iter().take(cap).map(|&p| paper_pt(frame, p)).collect();
    }
    let mapped: Vec<P2> = raw.iter().map(|&p| paper_pt(frame, p)).collect();
    let Some(box2) = Box2::around(mapped.iter().copied()) else {
        return mapped.into_iter().take(cap).collect();
    };
    let w = box2.high.x - box2.low.x;
    let h = box2.high.y - box2.low.y;
    let min_dim = w.min(h);
    let max_dim = w.max(h);
    let slender = min_dim <= SLENDER_MIN_MM && max_dim >= min_dim * SLENDER_RATIO;
    let rim_x = RIM_MARGIN_MM.min(w * 0.2);
    let rim_y = RIM_MARGIN_MM.min(h * 0.2);
    let mut interior: Vec<P2> = if slender && min_dim > 1e-3 {
        mapped
            .iter()
            .copied()
            .filter(|p| {
                p.x >= box2.low.x + rim_x
                    && p.x <= box2.high.x - rim_x
                    && p.y >= box2.low.y + rim_y
                    && p.y <= box2.high.y - rim_y
            })
            .collect()
    } else {
        Vec::new()
    };
    if interior.is_empty() {
        interior = mapped;
    }
    let count = u32::try_from(interior.len()).unwrap_or(1).max(1);
    let mid = P2::new(
        interior.iter().map(|p| p.x).sum::<f64>() / f64::from(count),
        interior.iter().map(|p| p.y).sum::<f64>() / f64::from(count),
    );
    let mut picked = Vec::with_capacity(cap.min(interior.len()));
    if let Some(&center) = interior
        .iter()
        .min_by(|a, b| a.to(mid).total_cmp(&b.to(mid)))
    {
        push_unique(&mut picked, center);
    }
    if !slender {
        push_extremes(&interior, &mut picked);
    }
    if interior.len() <= cap {
        for p in interior {
            if picked.len() >= cap {
                break;
            }
            push_unique(&mut picked, p);
        }
        return picked;
    }
    let step = interior
        .len()
        .div_ceil(cap.saturating_sub(picked.len()).max(1))
        .max(1);
    for &p in interior.iter().step_by(step) {
        if picked.len() >= cap {
            break;
        }
        push_unique(&mut picked, p);
    }
    picked
}

fn wish(tag: &Tag, tips: &[Glimpse], frame: &Frame, lines: &[Rule]) -> Wish {
    let mut chosen = Vec::with_capacity(MOST);
    let bodies: Vec<&Glimpse> = tag
        .bodies
        .iter()
        .filter_map(|body| tips.get(*body))
        .filter(|tip| !tip.spots.is_empty())
        .collect();
    if !bodies.is_empty() {
        let per_body = MOST.div_ceil(bodies.len()).max(1);
        for body in bodies {
            let left = MOST.saturating_sub(chosen.len());
            if left == 0 {
                break;
            }
            for p in body_interior_spots(&body.spots, frame, per_body.min(left)) {
                push_unique(&mut chosen, p);
            }
        }
    }
    let tips = chosen.into_iter().map(|at| {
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum TipMark {
    Dot,
    Arrow,
}

fn marked(form: Form, spot: &Spot, mark: TipMark) -> Item {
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
        tags.push(crate::paper::Tag {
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
            dot: mark == TipMark::Dot,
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

pub(in crate::sheet) struct Count {
    pub(in crate::sheet) all: usize,
    pub(in crate::sheet) from: usize,
    pub(in crate::sheet) listed: bool,
    pub(in crate::sheet) last: Vec<usize>,
}

pub(in crate::sheet) fn renumber(cells: &mut [Cell], count: &Count) -> Vec<usize> {
    let mut ranks: Vec<&mut Cell> = cells.iter_mut().collect();
    ranks.sort_by_key(|cell| cell.at);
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
    order
}

pub(in crate::sheet) fn wishes(
    tags: &[Tag],
    tips: &[Glimpse],
    frame: &Frame,
    strokes: &[Item],
) -> Vec<Wish> {
    let mut lines = Page::default();
    let strokes = strokes.iter().filter(|_| !tags.is_empty());
    for item in strokes.filter(|item| matches!(item, Item::Stroke(_))) {
        lines.add(item);
    }
    let each = tags.iter().map(|tag| wish(tag, tips, frame, &lines.rules));
    each.collect()
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::sheet) enum Reach {
    Part,
    Sizes,
}

#[cfg(test)]
pub(in crate::sheet) fn balloons(
    wishes: &[Wish],
    form: Form,
    drawn: &[Item],
    reach: Reach,
) -> Vec<Item> {
    balloons_cached(wishes, form, drawn, reach, None)
}

pub(in crate::sheet) fn balloons_cached(
    wishes: &[Wish],
    form: Form,
    drawn: &[Item],
    reach: Reach,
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
        .filter_map(|item| super::super::plan::extent(std::slice::from_ref(item)))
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
    let deep = 2.0f64.mul_add(form.half(), crate::norm::ROW);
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
    let spots = memo.map_or_else(
        || ring_hatched(wishes, &field, &hatches, &dims, None),
        |m| m.get_or_insert(wishes, &field, &hatches, &dims, None),
    );
    if spots.is_empty() {
        return Vec::new();
    }
    let outline_grid = (!outlines.is_empty()).then(|| {
        BoxGrid::build(
            outlines
                .iter()
                .copied()
                .map(|rule| Box2::segment(rule.a, rule.b))
                .collect(),
        )
    });
    spots
        .iter()
        .map(|spot| {
            let tip_box = Box2 {
                low: P2::new(spot.tip.x - BESIDE, spot.tip.y - BESIDE),
                high: P2::new(spot.tip.x + BESIDE, spot.tip.y + BESIDE),
            };
            let on_edge = outline_grid.as_ref().is_some_and(|grid| {
                grid.query(tip_box, |idx| {
                    outlines
                        .get(idx)
                        .is_some_and(|rule| rule.gap(spot.tip) < BESIDE)
                })
            });
            let mark = if on_edge {
                TipMark::Arrow
            } else {
                TipMark::Dot
            };
            marked(form, spot, mark)
        })
        .collect()
}

fn sign_local_box(sign: &Sign) -> Option<Box2> {
    let mut box2 = super::super::plan::extent(&sign.parts);
    for tag in &sign.tags {
        let span = super::super::plan::span(&tag.words);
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

pub(in crate::sheet) fn clamp_sheet(sheet: &mut Sheet) {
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
            sign.at = P2::new(nx, ny);
            for lead in &mut sign.leads {
                if lead.points.len() >= 2
                    && let Some(end) = lead.points.last_mut()
                {
                    *end = end.shift(dx, dy);
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "mark.test.rs"]
mod tests;
