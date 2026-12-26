use crate::anchor::anchor;
use crate::clash::open;
use crate::flat::{Ink, P2, Path2};
use crate::marks::{Frame, Size, Style, Written, annotate, annotate_assembly as ann_asm};
use crate::paper::{Anchor, Item, Words};
use crate::signs::{Mark, seat};
use crate::tongue::Tongue;

use super::block::{self, Reach, RingMemo, balloons_cached};
use super::{Cell, View, clear, facing, level, lines, plan, ring};

pub(super) struct Pen<'p> {
    pub(super) style: Style,
    pub(super) written: &'p Written,
    pub(super) form: ring::Form,
    pub(super) tongue: Tongue,
    pub(super) asm: bool,
    pub(super) rings: &'p RingMemo,
    pub(super) fills: Option<&'p level::FillSet<'p>>,
}

pub(super) fn drawn(
    view: &View,
    frame: &Frame,
    pen: &Pen<'_>,
    tags: &[block::Tag],
    lost: &mut Vec<String>,
) -> Cell {
    let mut items = Vec::new();
    let strokes = frame.strokes(&view.strokes);
    let mut shades = Vec::with_capacity(view.shades.len());
    for (points, gray, rgb) in &view.shades {
        let points = points
            .iter()
            .map(|p| frame.path(&Path2::Line(*p, *p)).at(0.0))
            .collect();
        items.push(Item::Shade {
            points,
            gray: *gray,
        });
        shades.push(*rgb);
    }
    let parts = strokes
        .iter()
        .zip(&view.owners)
        .filter_map(|(s, o)| Some((o.clone()?, s.path.clone())))
        .collect();
    items.extend(strokes.iter().cloned().map(Item::Stroke));
    if let Some(fills) = pen.fills {
        fills.draw(&view.name, frame, &mut items);
    }
    let mut faces = view.hatched(frame, pen.style.hatch, &mut items);
    super::symbol::collect_faces(&view.centers, frame, &mut faces);
    let centers = lines::draw(&mut view.centers.iter(), frame);
    let masks = centers
        .iter()
        .filter(|item| matches!(item, Item::Shade { .. }))
        .count();
    shades.extend(std::iter::repeat_n([1.0_f32, 1.0, 1.0], masks));
    let marks: Vec<Item> = lines::draw(&mut view.centers.iter().filter(|own| !own.trace()), frame)
        .into_iter()
        .filter(|item| !matches!(item, Item::Stroke(s) if s.ink == Ink::Center))
        .collect();
    let area = super::symbol::view_area(&strokes, &marks, &centers);
    items.extend(centers);
    let axes = view.centred(frame, &items);
    let areas = |items: &[Item]| plan::extent(items).unwrap_or(area);
    let mut inner = area;
    if let Some(sketch) = &view.sketch {
        items.extend(sketch.spread(frame, pen.style, pen.written, &items));
        inner = areas(&items);
    }
    let sizes: Vec<&Size> = view.sizes.iter().collect();
    let f = if pen.asm { ann_asm } else { annotate };
    items.extend(f(frame, (inner, pen.style.pitch), &strokes, &sizes, &items));
    let marks: Vec<&Mark> = view.marks.iter().collect();
    anchor(&mut items);
    lost.extend(seat(frame, &strokes, &mut items, &marks));
    if let Some(note) = &view.note {
        let low = areas(&items).low.y;
        items.push(Item::Words(Words {
            at: P2::new(area.low.x, low - pen.style.text - 3.0),
            text: note.clone(),
            height: pen.style.text,
            turn: 0.0,
            anchor: Anchor::Left,
            ink: Ink::Text,
        }));
    }
    let around = areas(&items);
    let labels = view
        .centers
        .iter()
        .filter_map(|center| level::label(center, frame, around));
    let wishes = block::wishes(tags, &view.tips, frame, &items);
    let desk = clear::Desk::new(items, labels.collect());
    let room = (inner, pen.style.pitch);
    let mut items = if wishes.is_empty() {
        desk.settle(room, &|_| Vec::new())
    } else {
        let put = |d: &[Item], r| balloons_cached(&wishes, pen.form, d, r, Some(pen.rings));
        desk.either(room, (&|d| put(d, Reach::Part), &|d| put(d, Reach::Sizes)))
    };
    if let Some(title) = &view.title {
        let text = pen.tongue.say(title);
        let at = P2::new(
            f64::midpoint(area.low.x, area.high.x),
            areas(&items).high.y + 4.0,
        );
        items.push(Item::Words(Words {
            at,
            text,
            height: 5.0,
            turn: 0.0,
            anchor: Anchor::Middle,
            ink: Ink::Text,
        }));
        if let Some(facing::Fold::Spun(turn)) = view.fold {
            facing::spun(turn, title, at, &mut items);
        }
    }
    anchor(&mut items);
    open(&mut items);
    clear::knockout(&mut items);
    let area = areas(&items);
    Cell {
        at: view.cell,
        fold: view.fold,
        area,
        items,
        shades,
        parts,
        axes,
        faces,
    }
}
