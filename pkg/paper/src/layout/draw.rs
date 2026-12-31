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
use crate::project::view::{behind, facing, level, lines};

pub(crate) struct Pen<'p> {
    pub(crate) style: Style,
    pub(crate) sheet: f64,
    pub(crate) written: &'p Written,
    pub(crate) form: ring::Form,
    pub(crate) tongue: Tongue,
    pub(crate) asm: bool,
    pub(crate) rings: &'p RingMemo,
    pub(crate) fills: Option<&'p level::FillSet<'p>>,
    pub(crate) scale_suffix: bool,
}

fn is_section_title(title: &str) -> bool {
    let Some((left, right)) = title.split_once('-') else {
        return false;
    };
    let mut chars = left.chars();
    chars.next().is_some_and(|c| c.is_ascii_uppercase()) && chars.next().is_none() && left == right
}

const TINY_HOLE: f64 = 2.0;
const TINY_FLOOR: f64 = 0.4;
const TINY_SHUT: f64 = 0.05;

const TINY_CROSS: f64 = 0.25;

fn soften_tiny_holes(strokes: &mut [crate::ink::flat::Stroke], crosses: &[P2]) {
    if crosses.is_empty() {
        return;
    }
    for stroke in strokes.iter_mut() {
        if stroke.ink != Ink::Outline {
            continue;
        }
        let curved_closed = match &stroke.path {
            Path2::Arc { sweep, .. } | Path2::Ellipse { sweep, .. } => {
                sweep.is_finite() && sweep.abs() > std::f64::consts::TAU - 1e-3
            }
            Path2::Bend(points) => {
                points.len() > 2
                    && points
                        .first()
                        .zip(points.last())
                        .is_some_and(|((a, _), (b, _))| a.to(*b) < TINY_SHUT)
            }
            Path2::Poly(points) => {
                points.len() >= 8
                    && points
                        .first()
                        .zip(points.last())
                        .is_some_and(|(a, b)| a.to(*b) < TINY_SHUT)
            }
            Path2::Line(..) => false,
        };
        if !curved_closed {
            continue;
        }
        let Some(area) = bounds(std::slice::from_ref(stroke)) else {
            continue;
        };
        let wide = area.high.x - area.low.x;
        let tall = area.high.y - area.low.y;
        let mid = P2::new(
            f64::midpoint(area.low.x, area.high.x),
            f64::midpoint(area.low.y, area.high.y),
        );
        if wide.max(tall) <= TINY_HOLE
            && wide.min(tall) >= TINY_FLOOR
            && crosses.iter().any(|c| c.to(mid) <= TINY_CROSS)
        {
            stroke.ink = Ink::Thin;
        }
    }
}

pub(crate) fn drawn(
    view: &View,
    frame: &Frame,
    pen: &Pen<'_>,
    tags: &[block::Tag],
    lost: &mut Vec<String>,
) -> Cell {
    let mut items = Vec::new();
    let (strokes, owners) = behind::behind(frame.strokes(&view.strokes), &view.owners, &view.cuts(frame));
    let (mut strokes, owners) = apart::spread(strokes, &owners);
    let crosses: Vec<P2> = view
        .centers
        .iter()
        .filter_map(|center| match center {
            lines::Center::Cross(at, _) => Some(frame.path(&Path2::Line(*at, *at)).at(0.0)),
            _ => None,
        })
        .collect();
    soften_tiny_holes(&mut strokes, &crosses);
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
    let centers = lines::draw_styled(&mut view.centers.iter(), frame, pen.scale_suffix);
    let marks: Vec<Item> = lines::draw_styled(
        &mut view.centers.iter().filter(|own| !own.trace()),
        frame,
        pen.scale_suffix,
    )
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
    let circle_balloons = pen.form.stand == ring::Stand::Circle;
    if circle_balloons {
        crate::layout::marks::nest_view_dims(&mut items, area);
    }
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
    if !circle_balloons {
        crate::layout::marks::nest_view_dims(&mut items, area);
    }
    if pen.scale_suffix {
        lines::clear_trace_labels(&mut items);
    }
    if let Some(title) = &view.title {
        let base = pen.tongue.say(title);
        let text = if pen.scale_suffix && is_section_title(title) {
            let spaced = block::ratio(view.scale.unwrap_or(pen.sheet)).replace(':', " : ");
            format!("{base} ( {spaced} )")
        } else {
            base
        };
        let at = block::heading(&items, area, &text, 5.0);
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

#[cfg(test)]
mod tests {
    use super::soften_tiny_holes;
    use crate::ink::flat::{Ink, P2, Path2, Stroke};

    fn ring(radius: f64) -> Stroke {
        let mut pts: Vec<P2> = (0..12)
            .map(|i| {
                let a = std::f64::consts::TAU * f64::from(i) / 12.0;
                P2::new(radius * a.cos(), radius * a.sin())
            })
            .collect();
        pts.push(P2::new(radius, 0.0));
        Stroke {
            ink: Ink::Outline,
            path: Path2::Poly(pts),
        }
    }

    #[test]
    fn soften_tiny_holes_only_thins_small_closed_loops_with_cross() {
        let mut strokes = vec![ring(0.75), ring(0.75), ring(2.5), ring(0.1)];
        let shifted = match strokes.get_mut(1).map(|s| &mut s.path) {
            Some(Path2::Poly(pts)) => {
                for p in pts {
                    p.x += 5.0;
                }
                true
            }
            _ => false,
        };
        assert!(shifted);
        soften_tiny_holes(&mut strokes, &[P2::new(0.0, 0.0)]);
        let inks: Vec<Ink> = strokes.iter().map(|s| s.ink).collect();
        assert_eq!(inks, vec![Ink::Thin, Ink::Outline, Ink::Outline, Ink::Outline]);
    }
}
