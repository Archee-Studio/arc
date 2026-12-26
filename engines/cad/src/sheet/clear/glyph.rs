use std::f64::consts::SQRT_2;

use crate::clash::map::BoxGrid;
use crate::flat::{Box2, Ink, P2, Path2};
use crate::norm::{GLYPH_ASC, GLYPH_DESC};
use crate::paper::{Anchor, Dim, Item, STACK, Words, wide};

const GLYPH_PAD: f64 = 0.25;
const MIN_FOR_GRID: usize = 16;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Boxed {
    at: P2,
    way: P2,
    half: P2,
    bounds: Box2,
}

impl Boxed {
    pub(crate) fn from_obb(at: P2, way: P2, half: P2) -> Self {
        let left = way.left();
        let hx = (half.x * way.x).abs() + (half.y * left.x).abs();
        let hy = (half.x * way.y).abs() + (half.y * left.y).abs();
        let bounds = Box2 {
            low: P2::new(at.x - hx, at.y - hy),
            high: P2::new(at.x + hx, at.y + hy),
        };
        Self {
            at,
            way,
            half,
            bounds,
        }
    }

    pub(crate) const fn bounds(&self) -> Box2 {
        self.bounds
    }

    pub(crate) fn from_words(words: &Words) -> Self {
        let long = wide(&words.text, words.height);
        let (low, high) = if words.text.contains(STACK) {
            let (raw_low, raw_high) = words.tall();
            (
                (GLYPH_DESC * 0.6).mul_add(-words.height, raw_low),
                ((GLYPH_ASC - 1.0) * 0.6).mul_add(words.height, raw_high),
            )
        } else {
            (-GLYPH_DESC * words.height, GLYPH_ASC * words.height)
        };
        let way = P2::new(words.turn.cos(), words.turn.sin());
        let start = match words.anchor {
            Anchor::Left => long / 2.0,
            Anchor::Middle => 0.0,
            Anchor::Right => -long / 2.0,
        };
        let at = words
            .at
            .along(way, start)
            .along(way.left(), f64::midpoint(low, high));
        let half = P2::new(long / 2.0, (high - low) / 2.0);
        Self::from_obb(at, way, half)
    }

    fn meets(&self, other: &Self, pad: f64) -> bool {
        let broad = Box2 {
            low: self.bounds.low.shift(-pad, -pad),
            high: self.bounds.high.shift(pad, pad),
        };
        if !broad.meets(other.bounds) {
            return false;
        }
        let gap = P2::new(other.at.x - self.at.x, other.at.y - self.at.y);
        let ways = [self.way, self.way.left(), other.way, other.way.left()];
        ways.iter().all(|axis| {
            let reach = |boxed: &Self| {
                (boxed.half.x + pad).mul_add(
                    boxed.way.dot(*axis).abs(),
                    (boxed.half.y + pad) * boxed.way.left().dot(*axis).abs(),
                )
            };
            gap.dot(*axis).abs() < reach(self) + reach(other)
        })
    }

    fn local(&self, p: P2) -> P2 {
        let off = P2::new(p.x - self.at.x, p.y - self.at.y);
        P2::new(off.dot(self.way), off.dot(self.way.left()))
    }

    pub(crate) fn span(&self, a: P2, b: P2, pad: f64) -> Option<(f64, f64)> {
        let reach = pad * SQRT_2;
        let seg_box = Box2 {
            low: P2::new(a.x.min(b.x) - reach, a.y.min(b.y) - reach),
            high: P2::new(a.x.max(b.x) + reach, a.y.max(b.y) + reach),
        };
        if !seg_box.meets(self.bounds) {
            return None;
        }
        let (p, q) = (self.local(a), self.local(b));
        let (mut lo, mut hi) = (0.0_f64, 1.0_f64);
        for (from, to, half) in [(p.x, q.x, self.half.x + pad), (p.y, q.y, self.half.y + pad)] {
            let delta = to - from;
            if delta.abs() < 1e-9 {
                if from.abs() >= half {
                    return None;
                }
                continue;
            }
            let (s, t) = ((-half - from) / delta, (half - from) / delta);
            lo = lo.max(s.min(t));
            hi = hi.min(s.max(t));
            if lo >= hi {
                return None;
            }
        }
        (lo < hi).then_some((lo, hi))
    }

    fn hits_seg(&self, a: P2, b: P2, pad: f64) -> bool {
        self.span(a, b, pad).is_some()
    }
}

#[derive(Default)]
pub(super) struct SignGlyphs {
    boxes: Vec<Boxed>,
    shelves: Vec<(P2, P2)>,
    box_grid: Option<BoxGrid>,
    shelf_grid: Option<BoxGrid>,
}

impl SignGlyphs {
    pub(super) fn from_items(items: &[Item]) -> Self {
        let mut boxes = Vec::new();
        let mut shelves = Vec::new();
        for item in items {
            let Item::Sign(sign) = item else {
                continue;
            };
            for part in sign.placed() {
                match part {
                    Item::Words(words) => {
                        if words.text.chars().any(char::is_alphanumeric) {
                            boxes.push(Boxed::from_words(&words));
                        }
                    }
                    Item::Stroke(stroke) if stroke.ink != Ink::Center => {
                        if let Path2::Line(a, b) = stroke.path {
                            shelves.push((a, b));
                        }
                    }
                    _ => {}
                }
            }
        }
        let box_grid = (boxes.len() >= MIN_FOR_GRID)
            .then(|| BoxGrid::build(boxes.iter().map(Boxed::bounds).collect()));
        let shelf_grid = (shelves.len() >= MIN_FOR_GRID)
            .then(|| BoxGrid::build(shelves.iter().map(|&(a, b)| Box2::segment(a, b)).collect()));
        Self {
            boxes,
            shelves,
            box_grid,
            shelf_grid,
        }
    }

    fn is_empty(&self) -> bool {
        self.boxes.is_empty() && self.shelves.is_empty()
    }

    fn hits_box_list(&self, target: &Boxed) -> u32 {
        let mut hits = 0_u32;
        if let Some(grid) = &self.box_grid {
            grid.query(target.bounds.padded(GLYPH_PAD), |idx| {
                if self
                    .boxes
                    .get(idx)
                    .is_some_and(|boxed| target.meets(boxed, GLYPH_PAD))
                {
                    hits = hits.saturating_add(1);
                }
                false
            });
        } else {
            for boxed in &self.boxes {
                if target.meets(boxed, GLYPH_PAD) {
                    hits = hits.saturating_add(1);
                }
            }
        }
        hits
    }

    fn hits_shelf_list(&self, target: &Boxed) -> u32 {
        let mut hits = 0_u32;
        if let Some(grid) = &self.shelf_grid {
            grid.query(target.bounds.padded(GLYPH_PAD * SQRT_2), |idx| {
                if let Some(&(a, b)) = self.shelves.get(idx)
                    && target.hits_seg(a, b, GLYPH_PAD)
                {
                    hits = hits.saturating_add(1);
                }
                false
            });
        } else {
            for &(a, b) in &self.shelves {
                if target.hits_seg(a, b, GLYPH_PAD) {
                    hits = hits.saturating_add(1);
                }
            }
        }
        hits
    }

    fn hits_words(&self, words: &Words) -> f64 {
        if self.is_empty() || !words.text.chars().any(char::is_alphanumeric) {
            return 0.0;
        }
        let target = Boxed::from_words(words);
        f64::from(
            self.hits_box_list(&target)
                .saturating_add(self.hits_shelf_list(&target)),
        )
    }

    fn hits_seg(&self, a: P2, b: P2) -> f64 {
        if self.boxes.is_empty() {
            return 0.0;
        }
        let mut hits = 0_u32;
        if let Some(grid) = &self.box_grid {
            grid.query(Box2::segment(a, b).padded(GLYPH_PAD * SQRT_2), |idx| {
                if self
                    .boxes
                    .get(idx)
                    .is_some_and(|boxed| boxed.hits_seg(a, b, GLYPH_PAD))
                {
                    hits = hits.saturating_add(1);
                }
                false
            });
        } else {
            for boxed in &self.boxes {
                if boxed.hits_seg(a, b, GLYPH_PAD) {
                    hits = hits.saturating_add(1);
                }
            }
        }
        f64::from(hits)
    }
}

pub(super) fn dim_glyph_struck_lines(
    words: &Words,
    lines: &[(P2, P2)],
    glyphs: &SignGlyphs,
) -> f64 {
    if glyphs.is_empty() {
        return 0.0;
    }
    let mut total = glyphs.hits_words(words);
    for &(a, b) in lines {
        total += glyphs.hits_seg(a, b);
    }
    total
}

pub(super) fn dim_glyph_struck(dim: &Dim, glyphs: &SignGlyphs) -> f64 {
    if glyphs.is_empty() {
        return 0.0;
    }
    let words = dim.words();
    let lines = dim.lines();
    dim_glyph_struck_lines(&words, &lines, glyphs)
}

pub(super) fn items_glyph_struck(items: &[Item], glyphs: &SignGlyphs) -> f64 {
    if glyphs.is_empty() {
        return 0.0;
    }
    let mut total = 0.0;
    for item in items {
        match item {
            Item::Dim(dim) => total += dim_glyph_struck(dim, glyphs),
            Item::Words(words) => total += glyphs.hits_words(words),
            Item::Angle(angle) => total += items_glyph_struck(&angle.parts(), glyphs),
            Item::Radius(radius) => total += items_glyph_struck(&radius.parts(), glyphs),
            Item::Stroke(stroke) if stroke.ink != Ink::Center => {
                if let Path2::Line(a, b) = stroke.path {
                    total += glyphs.hits_seg(a, b);
                }
            }
            _ => {}
        }
    }
    total
}

pub(super) fn drawn_glyph_struck(drawn: &[Item], signs: &[Item]) -> f64 {
    let glyphs = SignGlyphs::from_items(signs);
    items_glyph_struck(drawn, &glyphs)
}

#[cfg(test)]
#[path = "glyph.test.rs"]
mod tests;
