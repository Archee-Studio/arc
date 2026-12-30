pub(crate) use crate::layout::check::clash::open;
pub(crate) use crate::ink::anchor::anchor;
use crate::ink::apart;
pub(crate) use crate::ink::flat::{Box2, Ink, P2, Path2, bounds};
pub(crate) use crate::ink::paper::{Anchor, Item, Words};
use crate::layout::marks::{Frame, Size, Style, Written, annotate, annotate_assembly as ann_asm};
pub(crate) use crate::layout::rules::tongue::Tongue;
use crate::layout::signs::{Mark, seat};

use crate::project::hatch::clear;
use crate::layout::plan;
use crate::layout::sheet::{Cell, View};
use crate::project::part::ring;
use crate::layout::table::block;
pub(crate) use crate::layout::table::block::{Reach, RingMemo, balloons_cached};
use crate::project::view::{facing, level, lines};

pub(crate) struct Pen<'p> {
    pub(crate) style: Style,
    pub(crate) sheet: f64,
    pub(crate) written: &'p Written,
    pub(crate) form: ring::Form,
    pub(crate) tongue: Tongue,
    pub(crate) asm: bool,
    pub(crate) rings: &'p RingMemo,
    pub(crate) fills: Option<&'p level::FillSet<'p>>,
}

pub(crate) fn drawn(
    view: &View,
    frame: &Frame,
    pen: &Pen<'_>,
    tags: &[block::Tag],
    lost: &mut Vec<String>,
) -> Cell {
    let mut items = Vec::new();
    let (strokes, owners) = apart::spread(frame.strokes(&view.strokes), &view.owners);
    let empty = Box2 {
        low: P2::default(),
        high: P2::default(),
    };
    let area = bounds(&strokes).unwrap_or(empty);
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
    let mut parts = strokes
        .iter()
        .zip(&owners)
        .filter_map(|(s, o)| Some((o.clone()?, s.path.clone())))
        .collect();
    items.extend(strokes.iter().cloned().map(Item::Stroke));
    if let Some(fills) = pen.fills {
        fills.draw(&view.name, frame, &mut items);
    }
    let faces = view.hatched(frame, (pen.sheet, pen.style.hatch.0), &mut items);
    let centers = lines::draw(&mut view.centers.iter(), frame);
    let marks: Vec<Item> = lines::draw(&mut view.centers.iter().filter(|own| !own.trace()), frame)
        .into_iter()
        .filter(|item| !matches!(item, Item::Stroke(s) if s.ink == Ink::Center))
        .collect();
    let area = plan::extent(&marks).map_or(area, |marks| area.joined(marks));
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
    let labels = level::label(&view.centers, frame, around).into_iter();
    let wishes = block::wishes(tags, &view.tips, frame, &items);
    let desk = clear::Desk::new(items, labels.collect());
    let room = (inner, pen.style.pitch);
    let mut items = if wishes.is_empty() {
        desk.settle(room, &|_| Vec::new())
    } else {
        let outside = pen.asm && !crate::layout::deal::cuts(view);
        let put = |d: &[Item], r| {
            balloons_cached(&wishes, pen.form, d, (r, outside), Some(pen.rings))
        };
        desk.either(room, (&|d| put(d, Reach::Part), &|d| put(d, Reach::Sizes)))
    };
    crate::layout::marks::nest_view_dims(&mut items, area);
    if let Some(title) = &view.title {
        let text = pen.tongue.say(title);
        let above = P2::new(
            f64::midpoint(area.low.x, area.high.x),
            areas(&items).high.y + 4.0,
        );
        let at = Some(())
            .filter(|()| pen.asm)
            .and_then(|()| block::beside(&items, area, &text, 5.0))
            .unwrap_or(above);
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
    crate::ink::merge::once(&mut items);
    clear::knockout(&mut items);
    crate::layout::marks::opened(&mut items, &mut parts);
    let area = areas(&items);
    Cell {
        name: view.name.clone(),
        at: view.cell,
        fold: view.fold,
        area,
        items,
        shades,
        parts,
        axes,
        faces,
        spare: Vec::new(),
    }
}
