use std::cmp::Ordering;

use super::{Board, NEAR};
use crate::ink::flat::{Box2, Ink, P2, Path2, Stroke};
use crate::ink::paper::{Dim, Item, TEXT, wide};
use crate::layout::check::clash::Page;
use crate::layout::check::clash::map::seg_hits_box;
use crate::layout::marks::Size;
use crate::layout::marks::lane::Side;

const ROOM: f64 = 9.0;
const TALL: f64 = 22.0;
const STEP: f64 = 1.0;
const ON: f64 = 0.3;
const BESIDE: [f64; 5] = [0.0, 0.12, -0.12, 0.25, -0.25];

fn free(page: &Page, (low, high): (P2, P2), label: &str, slide: f64) -> bool {
    let line = Box2 {
        low: P2::new(low.x + 6.0, low.y - ROOM),
        high: P2::new(high.x - 6.0, low.y + TALL),
    };
    let half = 0.5f64.mul_add(wide(label, TEXT), 1.0);
    let middle = f64::midpoint(low.x, high.x) + slide;
    let words = Box2 {
        low: P2::new(middle - half, low.y),
        high: P2::new(middle + half, low.y + TEXT + 2.0),
    };
    let hits = |ink: Ink, a: P2, b: P2| {
        let lying = (a.x - b.x).abs() > (a.y - b.y).abs();
        let heavy = match ink {
            Ink::Outline | Ink::Thin | Ink::Hatch => true,
            Ink::Hidden => lying,
            _ => false,
        };
        seg_hits_box(a, b, if heavy { line } else { words })
    };
    !page.rules.iter().any(|rule| hits(rule.ink, rule.a, rule.b))
        && !page.plates.iter().any(|text| text.bounds().meets(line))
}

impl Board<'_> {
    pub(super) fn walls(&self, sizes: &mut Vec<&Size>, strokes: &[Stroke]) -> Vec<Item> {
        let mut out = Vec::new();
        sizes.retain(|size| {
            let found = self.walled(size, strokes, &out);
            let stays = found.is_none();
            out.extend(found);
            stays
        });
        out
    }

    fn walled(&self, size: &Size, strokes: &[Stroke], known: &[Item]) -> Option<Item> {
        let Size::Span { a, b, label, value, base, .. } = size else {
            return None;
        };
        let (a, b) = (self.frame.flat(*a), self.frame.flat(*b));
        let level = (a.y - b.y).abs() < 1e-6;
        if !level || base.stated || base.centres != (true, true) || a.y - self.area.low.y < NEAR {
            return None;
        }
        let (low, high) = (a.x.min(b.x), a.x.max(b.x));
        let mut page = Page::default();
        page.strokes(strokes);
        for item in self.others {
            page.add(item);
        }
        let axis = |x: f64, y: f64| {
            let on = |p: P2| (p.x - x).abs() < ON;
            let mut all = strokes.iter().chain(self.others.iter().filter_map(|item| match item {
                Item::Stroke(stroke) => Some(stroke),
                _ => None,
            }));
            all.any(|stroke| {
                let Path2::Line(p, q) = stroke.path else {
                    return false;
                };
                let held = p.y.min(q.y) < y && y < p.y.max(q.y);
                stroke.ink == Ink::Center && on(p) && on(q) && held
            })
        };
        let known = known.iter().filter_map(|item| match item {
            Item::Dim(dim) => Some(dim.line.y),
            _ => None,
        });
        let known: Vec<f64> = known.collect();
        let steps = std::iter::successors(Some(self.area.low.y + ROOM), |at| Some(at + STEP));
        let fits = |y: f64| {
            let ends = (P2::new(low, y), P2::new(high, y));
            let held = axis(low, y) && axis(high, y);
            let slides = BESIDE.into_iter().map(|part| part * (high - low));
            let slide = slides.filter(|_| held).find(|slide| free(&page, ends, label, *slide));
            slide.map(|slide| (y, slide))
        };
        let beside = known.into_iter().find_map(fits);
        let (y, slide) = beside.or_else(|| {
            let open: Vec<(f64, f64)> = steps.take_while(|at| *at < a.y).filter_map(fits).collect();
            let middle = f64::midpoint(open.first()?.0, open.last()?.0);
            let off = |(y, slide): &(f64, f64)| (slide.abs(), (y - middle).abs());
            open.into_iter().min_by(|one, two| off(one).partial_cmp(&off(two)).unwrap_or(Ordering::Equal))
        })?;
        let (p, q) = (P2::new(low, y), P2::new(high, y));
        Some(Item::Dim(Dim {
            a: p,
            b: q,
            line: p,
            turn: 0.0,
            label: label.clone(),
            value: *value,
            bare: true,
            slide,
            spot: None,
            layer: None,
        }))
    }

    pub(super) fn edge(&self, around: Box2, way: P2) -> Option<Side> {
        let area = self.area;
        let ends = if way.x.abs() > way.y.abs() {
            [
                (Side::Before, around.low.x - area.low.x),
                (Side::Beside, area.high.x - around.high.x),
            ]
        } else {
            [
                (Side::Below, around.low.y - area.low.y),
                (Side::Above, area.high.y - around.high.y),
            ]
        };
        let near = ends.into_iter().min_by(|a, b| a.1.total_cmp(&b.1));
        near.filter(|(_, off)| *off < NEAR).map(|(side, _)| side)
    }
}
