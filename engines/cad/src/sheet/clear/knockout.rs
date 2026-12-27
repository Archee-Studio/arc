use std::f64::consts::SQRT_2;

use super::glyph::Boxed;
use crate::clash::map::BoxGrid;
use crate::flat::{Box2, Ink, P2, Path2, Stroke, sampled};
use crate::paper::{Hatch, Item, TABLE, TITLE, Words};
use crate::print::Font;

pub(crate) const HALO: f64 = 0.7;
pub(crate) const MIN_FRAGMENT: f64 = 0.4;

pub(crate) struct Knockout {
    boxes: Vec<Boxed>,
    holes: Vec<[P2; 4]>,
    grid: Option<BoxGrid>,
}

impl Knockout {
    pub(crate) fn from_items(items: &[Item]) -> Self {
        let mut boxes = Vec::new();
        let mut holes = Vec::new();
        collect_items(items, &mut boxes, &mut holes);
        let grid =
            (boxes.len() >= 16).then(|| BoxGrid::build(boxes.iter().map(Boxed::bounds).collect()));
        Self { boxes, holes, grid }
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

    fn mask_hatch(&self, hatch: &mut Hatch) {
        if self.holes.is_empty() || hatch.loops.is_empty() {
            return;
        }
        let polys: Vec<Vec<P2>> = hatch.loops.iter().map(|ring| sampled(ring, 16)).collect();
        let Some(all_box) = polys
            .iter()
            .filter_map(|poly| Box2::around(poly.iter().copied()))
            .reduce(Box2::joined)
        else {
            return;
        };
        let mut added: Vec<[P2; 4]> = Vec::new();
        for hole in &self.holes {
            let Some(h_box) = Box2::around(hole.iter().copied()) else {
                continue;
            };
            if !h_box.meets(all_box) {
                continue;
            }
            let corners_inside = hole.iter().all(|&pt| inside_hatch(pt, &polys));
            if !corners_inside {
                continue;
            }
            let hits_existing = polys.iter().any(|poly| poly_edges_hit(hole, poly));
            if hits_existing {
                continue;
            }
            let hits_added = added
                .iter()
                .any(|other| poly_edges_hit(hole, other) || inside_ring(hole[0], other));
            if hits_added {
                continue;
            }
            hatch.loops.push(hole.iter().map(|&p| (p, 0.0)).collect());
            added.push(*hole);
        }
    }
}

fn inside_ring(p: P2, ring: &[P2]) -> bool {
    let mut hit = false;
    for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x).mul_add((p.y - a.y) / (b.y - a.y), a.x) {
            hit = !hit;
        }
    }
    hit
}

fn inside_hatch(p: P2, polys: &[Vec<P2>]) -> bool {
    let mut hit = false;
    for poly in polys {
        if inside_ring(p, poly) {
            hit = !hit;
        }
    }
    hit
}

fn orient(a: P2, b: P2, c: P2) -> f64 {
    (b.x - a.x).mul_add(c.y - a.y, -((b.y - a.y) * (c.x - a.x)))
}

fn on_seg(a: P2, b: P2, p: P2) -> bool {
    p.x >= a.x.min(b.x) - 1e-9
        && p.x <= a.x.max(b.x) + 1e-9
        && p.y >= a.y.min(b.y) - 1e-9
        && p.y <= a.y.max(b.y) + 1e-9
}

fn segs_cross(a: P2, b: P2, c: P2, d: P2) -> bool {
    let o1 = orient(a, b, c);
    let o2 = orient(a, b, d);
    let o3 = orient(c, d, a);
    let o4 = orient(c, d, b);
    if (o1 > 0.0) != (o2 > 0.0) && (o3 > 0.0) != (o4 > 0.0) {
        return true;
    }
    (o1.abs() < 1e-9 && on_seg(a, b, c))
        || (o2.abs() < 1e-9 && on_seg(a, b, d))
        || (o3.abs() < 1e-9 && on_seg(c, d, a))
        || (o4.abs() < 1e-9 && on_seg(c, d, b))
}

fn poly_edges_hit(a: &[P2], b: &[P2]) -> bool {
    a.iter().zip(a.iter().cycle().skip(1)).any(|(&p, &q)| {
        b.iter()
            .zip(b.iter().cycle().skip(1))
            .any(|(&r, &s)| segs_cross(p, q, r, s))
    })
}

fn quad_from_words(words: &Words) -> [P2; 4] {
    let (at, way, half) = Font::shared()
        .ok()
        .and_then(|font| font.glyph_box(words))
        .unwrap_or_else(|| {
            let long = crate::paper::wide(&words.text, words.height);
            let way = P2::new(words.turn.cos(), words.turn.sin());
            let (low, high) = words.tall();
            let start = match words.anchor {
                crate::paper::Anchor::Left => long / 2.0,
                crate::paper::Anchor::Middle => 0.0,
                crate::paper::Anchor::Right => -long / 2.0,
            };
            let at = words
                .at
                .along(way, start)
                .along(way.left(), f64::midpoint(low, high));
            (at, way, P2::new(long / 2.0, (high - low) / 2.0))
        });
    let left = way.left();
    let hx = half.x + HALO;
    let hy = half.y + HALO;
    [
        at.along(way, -hx).along(left, -hy),
        at.along(way, hx).along(left, -hy),
        at.along(way, hx).along(left, hy),
        at.along(way, -hx).along(left, hy),
    ]
}

pub(crate) fn knockout(items: &mut Vec<Item>) {
    let field = Knockout::from_items(items);
    if field.is_empty() {
        return;
    }
    let mut out = Vec::with_capacity(items.len());
    for item in items.drain(..) {
        match item {
            Item::Stroke(Stroke {
                ink: ink @ (Ink::Hatch | Ink::Center),
                path: Path2::Line(a, b),
            }) => {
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
            }
            Item::Hatch(mut hatch) => {
                field.mask_hatch(&mut hatch);
                out.push(Item::Hatch(hatch));
            }
            other => out.push(other),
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

fn collect_words(words: &Words, out: &mut Vec<Boxed>, holes: &mut Vec<[P2; 4]>) {
    for part in words.split() {
        if part.text.chars().any(|ch| !ch.is_whitespace()) {
            out.push(text_box(&part));
            holes.push(quad_from_words(&part));
        }
    }
}

fn collect_items(items: &[Item], out: &mut Vec<Boxed>, holes: &mut Vec<[P2; 4]>) {
    for item in items {
        match item {
            Item::Words(words) => collect_words(words, out, holes),
            Item::Dim(dim) => collect_words(&dim.words(), out, holes),
            Item::Angle(angle) => collect_items(&angle.parts(), out, holes),
            Item::Radius(radius) => collect_items(&radius.parts(), out, holes),
            Item::Sign(sign) if sign.name != TITLE && sign.name != TABLE => {
                collect_items(&sign.placed(), out, holes);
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

#[cfg(test)]
#[path = "knockout.test.rs"]
mod tests;

#[cfg(test)]
#[path = "gap.test.rs"]
mod gap;
