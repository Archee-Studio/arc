use std::f64::consts::SQRT_2;

pub(crate) use crate::layout::check::clash::map::BoxGrid;
use crate::project::hatch::clear::glyph::Boxed;
pub(crate) use crate::ink::flat::{Box2, Ink, P2, Path2, Stroke};
pub(crate) use crate::ink::paper::{Item, TABLE, TITLE, Words};
pub(crate) use crate::codec::print::Font;

pub(crate) const HALO: f64 = 0.7;
pub(crate) const MIN_FRAGMENT: f64 = 0.4;

pub(crate) struct Knockout {
    boxes: Vec<Boxed>,
    grid: Option<BoxGrid>,
}

impl Knockout {
    pub(crate) fn from_items(items: &[Item]) -> Self {
        let mut boxes = Vec::new();
        collect_items(items, &mut boxes);
        let grid =
            (boxes.len() >= 16).then(|| BoxGrid::build(boxes.iter().map(Boxed::bounds).collect()));
        Self { boxes, grid }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.boxes.is_empty()
    }

    pub(crate) fn clip_line(&self, a: P2, b: P2) -> Option<Vec<(P2, P2)>> {
        if self.boxes.is_empty() {
            return None;
        }
        let len = a.to(b);
        if !len.is_finite() || len <= 1e-9 {
            return None;
        }
        let pad = HALO * SQRT_2;
        let query = Box2 {
            low: P2::new(a.x.min(b.x) - pad, a.y.min(b.y) - pad),
            high: P2::new(a.x.max(b.x) + pad, a.y.max(b.y) + pad),
        };
        let mut cuts = Vec::new();
        if let Some(grid) = &self.grid {
            grid.query(query, |index| {
                if let Some(span) = self
                    .boxes
                    .get(index)
                    .and_then(|boxed| boxed.span(a, b, HALO))
                {
                    cuts.push(span);
                }
                false
            });
        } else {
            for boxed in &self.boxes {
                if let Some(span) = boxed.span(a, b, HALO) {
                    cuts.push(span);
                }
            }
        }
        if cuts.is_empty() {
            return None;
        }
        cuts.sort_by(|left, right| left.0.total_cmp(&right.0));
        let mut cursor = 0.0_f64;
        let mut pieces = Vec::new();
        for (start, end) in cuts {
            if start > cursor && (start - cursor) * len >= MIN_FRAGMENT {
                pieces.push((a.mix(b, cursor), a.mix(b, start)));
            }
            cursor = cursor.max(end);
        }
        if 1.0 > cursor && (1.0 - cursor) * len >= MIN_FRAGMENT {
            pieces.push((a.mix(b, cursor), b));
        }
        Some(pieces)
    }
}

pub(crate) fn knockout(items: &mut Vec<Item>) {
    let field = Knockout::from_items(items);
    if field.is_empty() {
        return;
    }
    let mut out = Vec::with_capacity(items.len());
    for item in items.drain(..) {
        if let Item::Stroke(Stroke {
            ink: ink @ (Ink::Hatch | Ink::Center),
            path: Path2::Line(a, b),
        }) = item
        {
            if let Some(pieces) = field.clip_line(a, b) {
                for (p, q) in pieces {
                    out.push(Item::Stroke(Stroke {
                        ink,
                        path: Path2::Line(p, q),
                    }));
                }
            } else {
                out.push(Item::Stroke(Stroke {
                    ink,
                    path: Path2::Line(a, b),
                }));
            }
        } else {
            out.push(item);
        }
    }
    *items = out;
}

pub(crate) fn text_box(words: &Words) -> Boxed {
    Font::shared()
        .ok()
        .and_then(|font| font.glyph_box(words))
        .map_or_else(
            || Boxed::from_words(words),
            |(at, way, half)| Boxed::from_obb(at, way, half),
        )
}

fn collect_words(words: &Words, out: &mut Vec<Boxed>) {
    for part in words.split() {
        if part.text.chars().any(|ch| !ch.is_whitespace()) {
            out.push(text_box(&part));
        }
    }
}

fn collect_items(items: &[Item], out: &mut Vec<Boxed>) {
    for item in items {
        match item {
            Item::Words(words) => collect_words(words, out),
            Item::Dim(dim) => collect_words(&dim.words(), out),
            Item::Angle(angle) => collect_items(&angle.parts(), out),
            Item::Radius(radius) => collect_items(&radius.parts(), out),
            Item::Sign(sign) if sign.name != TITLE && sign.name != TABLE => {
                collect_items(&sign.placed(), out);
            }
            Item::Sign(_)
            | Item::Stroke(_)
            | Item::Lead(_)
            | Item::Arrow { .. }
            | Item::Fill(_)
            | Item::Shade { .. }
            | Item::Hatch(_) => {}
        }
    }
}
